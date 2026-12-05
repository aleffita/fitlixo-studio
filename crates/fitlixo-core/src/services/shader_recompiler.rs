use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::domain::f1_settings::F1Settings;
use crate::domain::lockfile::FitLixoLockfile;
use crate::domain::math_accel::{EngramFingerprint, LyapunovMemoryController, PrepManifest, Robdd};
use crate::ports::{FingerprintRecord, NormAccelerator};
use crate::services::ipc_telemetry::{DarnerIpcEvent, TelemetryServer};
use crate::services::retro_compile::fold_shaders;

const ENGRAM_INDEX_MAGIC: &[u8; 8] = b"FLXVLT01";

/// The Mersenne field of the launcher norma (`fold_shaders`), for the per-file
/// chunk `(h1 ^ h2) & P61` the fold consumes.
const P61_MASK: u64 = (1u64 << 61) - 1;

/// How many file samples are packed into one accelerator batch before it is
/// flushed to the co-processor.
const FINGERPRINT_BATCH_RECORDS: usize = 256;
/// The byte cap of one batch's packed payloads (under the 16 MiB work slot).
const FINGERPRINT_BATCH_BYTES: usize = 4 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaderProgressUpdate {
    pub phase: String,
    pub done: usize,
    pub total: usize,
    pub elapsed_ms: u64,
    pub vault_entries: usize,
    pub dxbc_containers_found: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaderRecompileReport {
    pub artifacts_scanned: usize,
    pub dxbc_containers_found: usize,
    pub vault_entries_added: usize,
    pub total_vault_entries: usize,
    pub vault_pack_bytes: u64,
    pub elapsed_ms: u64,
    pub boot_certified: bool,
    pub recommended_workers: u32,
    pub vault_dir: PathBuf,
    /// The P61 `fold_shaders` scalar of the vault's per-file chunks.
    pub norma_scalar: u64,
    /// The number of chunks folded into `norma_scalar`.
    pub norma_containers: u64,
    /// Whether the fold ran on the co-processor (false: the CPU `fold_shaders`).
    pub norma_accelerated: bool,
}

/// One file waiting in a fingerprint batch: its metadata and the slice of the
/// batch buffer that holds its sample. The accelerator hashes the slice; the
/// CPU fallback hashes the same slice, so both produce the same fingerprint.
struct PendingFingerprint {
    path: PathBuf,
    meta_len: u64,
    off: usize,
    len: usize,
}

/// Runs the fast clean-room Direct-DXIL / Spectral Engram Vault shader pipeline:
/// 1) Streams package files to index executable/archive headers and embedded DXBC containers
///    without stalling for 30+ minutes on legacy HLSL -> DXC -> DXIL loops.
/// 2) Appends canonical 3-prime Delayed GRH Engram records + ROBDD profile hash into
///    `<data_dir>/vault/engram_pack.bin` and `<data_dir>/vault/engram_index.bin` (sync_all).
/// 3) Configures Lazy On-Demand PSOs + Lyapunov worker threads in F1 settings.
/// 4) Certifies `~/.fitlixo/prep-manifest.json` (`O(1) Smart Boot Lock`) when runtime + package exist.
pub fn run_fast_shader_recompilation(
    lock: &mut FitLixoLockfile,
    f1: &mut F1Settings,
    avail_phys_mb: u64,
    avail_commit_mb: u64,
    accelerator: Option<&dyn NormAccelerator>,
    mut on_progress: impl FnMut(ShaderProgressUpdate),
) -> Result<ShaderRecompileReport, String> {
    let started = Instant::now();
    let mut mem = LyapunovMemoryController::new();
    mem.update(avail_phys_mb, avail_commit_mb);
    let recommended_workers = mem.recommended_pipeline_workers();
    let tex_room_pct = if avail_commit_mb < 26 * 1024 {
        "78"
    } else {
        "84"
    };

    // Tune clean-room lazy PSO & worker settings so runtime never stalls on 30-min upfront compilation.
    lock.shader_accel.lazy_pso_mode = true;
    lock.shader_accel.vault_cache_enabled = true;
    lock.shader_accel.smart_boot_lock = true;
    lock.darner.pipeline_workers = Some(recommended_workers);
    f1.set("DARNER_PIPELINE_THREADS", recommended_workers.to_string());
    f1.set("DARNER_TEXTURE_ROOM", tex_room_pct);

    let vault_dir = lock.data_dir.join("vault");
    std::fs::create_dir_all(&vault_dir).map_err(|e| e.to_string())?;
    let pack_path = vault_dir.join("engram_pack.bin");
    let index_path = vault_dir.join("engram_index.bin");

    let mut seen_keys = load_existing_engram_keys(&index_path);
    let mut candidate_files = collect_scan_candidates(lock);
    candidate_files.sort();
    candidate_files.dedup();
    let total = candidate_files.len().max(1);

    on_progress(ShaderProgressUpdate {
        phase: "Scanning shader archives & GDK containers...".to_string(),
        done: 0,
        total,
        elapsed_ms: 0,
        vault_entries: seen_keys.len(),
        dxbc_containers_found: 0,
    });

    let mut pack_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&pack_path)
        .map_err(|e| e.to_string())?;
    let mut index_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&index_path)
        .map_err(|e| e.to_string())?;
    if index_file.metadata().map(|m| m.len()).unwrap_or(0) == 0 {
        index_file
            .write_all(ENGRAM_INDEX_MAGIC)
            .map_err(|e| e.to_string())?;
    }

    let profile_hash = compute_profile_robdd_hash(lock);
    let mut dxbc_containers_found = 0usize;
    let mut vault_entries_added = 0usize;
    let mut artifacts_scanned = 0usize;

    let mut sample_buf = vec![0u8; 256 * 1024];
    // The fingerprint batch: samples packed back to back in `batch_buf`, the
    // per-sample offsets in `batch`. Flushed to the accelerator (or the CPU
    // fallback) when full. `chunks` collects the per-file P61 chunk in file
    // order, for the vault norma at the end.
    let mut batch_buf: Vec<u8> = Vec::with_capacity(FINGERPRINT_BATCH_BYTES + sample_buf.len());
    let mut batch: Vec<PendingFingerprint> = Vec::with_capacity(FINGERPRINT_BATCH_RECORDS);
    let mut chunks: Vec<u64> = Vec::new();

    for (idx, path) in candidate_files.iter().enumerate() {
        artifacts_scanned += 1;
        let meta_len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let mut sample_len = 0usize;
        if let Ok(mut f) = File::open(path) {
            sample_len = f.read(&mut sample_buf).unwrap_or(0);
        }
        dxbc_containers_found += sample_buf[..sample_len]
            .windows(4)
            .filter(|w| *w == b"DXBC")
            .count();
        let off = batch_buf.len();
        batch_buf.extend_from_slice(&sample_buf[..sample_len]);
        batch.push(PendingFingerprint {
            path: path.clone(),
            meta_len,
            off,
            len: sample_len,
        });

        if batch.len() >= FINGERPRINT_BATCH_RECORDS || batch_buf.len() >= FINGERPRINT_BATCH_BYTES {
            emit_fingerprint_batch(
                accelerator,
                &mut batch,
                &batch_buf,
                profile_hash,
                &mut seen_keys,
                &mut pack_file,
                &mut index_file,
                &mut vault_entries_added,
                &mut chunks,
            )?;
            batch_buf.clear();
        }

        if idx % 4 == 0 || idx + 1 == candidate_files.len() {
            on_progress(ShaderProgressUpdate {
                phase: "Indexing binary shader cache (Lazy Pipeline Mode)...".to_string(),
                done: idx + 1,
                total,
                elapsed_ms: started.elapsed().as_millis() as u64,
                vault_entries: seen_keys.len(),
                dxbc_containers_found,
            });
        }
    }
    emit_fingerprint_batch(
        accelerator,
        &mut batch,
        &batch_buf,
        profile_hash,
        &mut seen_keys,
        &mut pack_file,
        &mut index_file,
        &mut vault_entries_added,
        &mut chunks,
    )?;

    pack_file.sync_all().map_err(|e| e.to_string())?;
    index_file.sync_all().map_err(|e| e.to_string())?;

    // The vault norma: ONE P61 scalar committing the whole fingerprint corpus.
    // The co-processor fold is tried first; the CPU `fold_shaders` is the exact
    // fallback, so the value is the same either way.
    let accelerated_fold = accelerator.and_then(|a| a.fold_p61(&chunks));
    let norma_accelerated = accelerated_fold.is_some();
    let norma_scalar = accelerated_fold.unwrap_or_else(|| fold_shaders(&chunks));
    let norma_containers = chunks.len() as u64;
    let norma_path = vault_dir.join("engram_norma.bin");
    let mut norma_bytes = Vec::with_capacity(24);
    norma_bytes.extend_from_slice(&profile_hash.to_le_bytes());
    norma_bytes.extend_from_slice(&norma_containers.to_le_bytes());
    norma_bytes.extend_from_slice(&norma_scalar.to_le_bytes());
    let _ = std::fs::write(&norma_path, &norma_bytes);

    // Stamp O(1) Smart Boot Lock (`prep-manifest.json`) if package + runtime executables are present.
    let mut boot_certified = false;
    if let Some(pkg_dir) = &lock.package_dir
        && !lock.package_exe_name.is_empty()
    {
        let pkg_exe = pkg_dir.join(&lock.package_exe_name);
        let rt_exe = lock
            .darner
            .darner_exe_path
            .clone()
            .unwrap_or_else(|| lock.darner.darner_dir.join("darner.exe"));
        if let Some(manifest) =
            PrepManifest::certify(lock.active_runtime, &rt_exe, &pkg_exe, profile_hash)
        {
            let m_path = PrepManifest::default_path(&FitLixoLockfile::default_home_dir());
            if manifest.save(&m_path).is_ok() {
                boot_certified = true;
            }
        }
    }

    let vault_pack_bytes = std::fs::metadata(&pack_path).map(|m| m.len()).unwrap_or(0);
    let elapsed_ms = started.elapsed().as_millis() as u64;

    on_progress(ShaderProgressUpdate {
        phase: "[1/2] Package container index complete.".to_string(),
        done: total,
        total,
        elapsed_ms,
        vault_entries: seen_keys.len(),
        dxbc_containers_found,
    });

    Ok(ShaderRecompileReport {
        artifacts_scanned,
        dxbc_containers_found,
        vault_entries_added,
        total_vault_entries: seen_keys.len(),
        vault_pack_bytes,
        elapsed_ms,
        boot_certified,
        recommended_workers,
        vault_dir,
        norma_scalar,
        norma_containers,
        norma_accelerated,
    })
}

/// Fingerprint one batch of file samples and fold the new ones into the vault.
///
/// The accelerator (when present) hashes the whole batch in one device round
/// trip; its result is accepted only if it covers every record. Otherwise each
/// sample is hashed on the CPU with `EngramFingerprint::compute` — the SAME
/// function the accelerator mirrors — so the vault and the norma are identical
/// with or without a device.
#[allow(clippy::too_many_arguments)]
fn emit_fingerprint_batch(
    accelerator: Option<&dyn NormAccelerator>,
    batch: &mut Vec<PendingFingerprint>,
    batch_buf: &[u8],
    profile_hash: u64,
    seen_keys: &mut HashSet<(u64, u64)>,
    pack_file: &mut File,
    index_file: &mut File,
    vault_entries_added: &mut usize,
    chunks: &mut Vec<u64>,
) -> Result<(), String> {
    if batch.is_empty() {
        return Ok(());
    }
    let mut accelerated: Option<Vec<(u64, u64)>> = accelerator.and_then(|a| {
        let records: Vec<FingerprintRecord<'_>> = batch
            .iter()
            .map(|p| FingerprintRecord {
                domain: 1,
                meta: p.meta_len ^ profile_hash,
                payload: &batch_buf[p.off..p.off + p.len],
            })
            .collect();
        a.fingerprint_batch(&records)
    });
    if accelerated.as_ref().is_some_and(|v| v.len() != batch.len()) {
        accelerated = None;
    }
    for (i, item) in batch.iter().enumerate() {
        let (h1, h2) = match &accelerated {
            Some(pairs) => pairs[i],
            None => {
                let fp = EngramFingerprint::compute(
                    1,
                    &batch_buf[item.off..item.off + item.len],
                    item.meta_len ^ profile_hash,
                );
                (fp.h1, fp.h2)
            }
        };
        chunks.push((h1 ^ h2) & P61_MASK);
        if seen_keys.insert((h1, h2)) {
            let name_bytes = item.path.to_string_lossy().into_owned().into_bytes();
            let rec_header = [
                h1.to_le_bytes(),
                h2.to_le_bytes(),
                item.meta_len.to_le_bytes(),
                (name_bytes.len() as u64).to_le_bytes(),
            ]
            .concat();
            pack_file
                .write_all(&rec_header)
                .map_err(|e| e.to_string())?;
            pack_file
                .write_all(&name_bytes)
                .map_err(|e| e.to_string())?;
            index_file.write_all(&h1.to_le_bytes()).map_err(|e| e.to_string())?;
            index_file.write_all(&h2.to_le_bytes()).map_err(|e| e.to_string())?;
            *vault_entries_added += 1;
        }
    }
    batch.clear();
    Ok(())
}

/// Runs `darner.exe preload <pkg_dir> --used --jobs <workers>` headlessly with piped stdout,
/// streaming parsed step counts and live heartbeat logs directly into FitLixo Studio without
/// blocking silently or wiping incremental caches across updates.
pub fn run_darner_headless_preload(
    darner_exe: &Path,
    package_dir: &Path,
    workers: u32,
    darner_home: Option<&Path>,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(ShaderProgressUpdate),
    mut on_log: impl FnMut(String),
) -> Result<(), String> {
    if !darner_exe.exists() {
        return Err(format!(
            "Darner binary not found at {}",
            darner_exe.display()
        ));
    }
    if !package_dir.exists() {
        return Err(format!(
            "Package directory not found at {}",
            package_dir.display()
        ));
    }

    let started = Instant::now();
    let jobs_str = workers.max(1).to_string();
    let pkg_str = package_dir.display().to_string();

    on_progress(ShaderProgressUpdate {
        phase: "[2/2] Starting shader translation & pipeline warmup...".to_string(),
        done: 0,
        total: 100,
        elapsed_ms: 0,
        vault_entries: 0,
        dxbc_containers_found: 0,
    });
    on_log(format!(
        "[darner] Launching preload: {} preload \"{}\" --used --jobs {} (config artifact: darner.toml [fitlixo])",
        darner_exe.display(),
        pkg_str,
        jobs_str
    ));

    let telemetry = TelemetryServer::bind().ok();

    let mut cmd = Command::new(darner_exe);
    cmd.args(["preload", &pkg_str, "--used", "--jobs", &jobs_str])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(ref srv) = telemetry {
        let addr = srv.addr_string();
        cmd.env("FITLIXO_TELEMETRY_ADDR", &addr);
        on_log(format!("[ipc] Telemetry hook bound at {addr}"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    if let Some(home) = darner_home {
        let tmp_dir = home.parent().unwrap_or(home).join("tmp");
        let _ = std::fs::create_dir_all(&tmp_dir);
        // The launcher passes ONE environment variable: the path of the config
        // artifact. Every switch travels inside `darner.toml` (config-as-data;
        // the runtime's own bridge materializes it at boot — patch 0006).
        // `DARNER_HOME` and the two SDK pointers are PATH variables, not
        // knobs: the SDK folders the provisioner placed under the home are
        // outside the runtime's own auto-search paths.
        cmd.env(
            "DARNER_CONFIG",
            crate::services::runtime_config_service::config_path(home),
        )
            .env("DARNER_HOME", home)
            .env(
                "DARNER_STREAMLINE_DIR",
                home.join("nvidia-sdk")
                    .join("Streamline")
                    .join("bin")
                    .join("x64"),
            )
            .env("DARNER_FIDELITYFX_DIR", home.join("fidelityfx"))
            .env("TMP", &tmp_dir)
            .env("TEMP", &tmp_dir);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed spawning Darner preload: {e}"))?;
    let pid = child.id();
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed capturing Darner preload stdout".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Failed capturing Darner preload stderr".to_string())?;

    let (tx_line, rx_line) = std::sync::mpsc::channel::<(bool, String)>();
    let tx_err = tx_line.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx_line.send((false, line)).is_err() {
                break;
            }
        }
    });
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if tx_err.send((true, line)).is_err() {
                break;
            }
        }
    });

    let mut tail_err = Vec::new();
    let mut current_phase = "[2/2] Indexing the shader tree...".to_string();
    let mut current_done = 0usize;
    let mut current_total = 1usize;
    let mut ipc_active = false;
    let mut last_tick = Instant::now();
    let mut last_heartbeat_log = Instant::now();

    loop {
        if cancel.load(Ordering::Relaxed) {
            kill_process_tree(pid);
            let _ = child.kill();
            let _ = child.wait();
            on_log("[!] Shader preparation cancelled by user — process terminated.".to_string());
            return Err("Shader preparation cancelled by user.".to_string());
        }

        if let Some(ref srv) = telemetry {
            while let Some(ev) = srv.try_recv() {
                ipc_active = true;
                match ev {
                    DarnerIpcEvent::PreloadScan { files, bytes } => {
                        current_phase = format!(
                            "[2/2] Scanning {} shader files ({:.0} MB)...",
                            files,
                            bytes as f64 / 1e6
                        );
                        current_done = 0;
                        current_total = files.max(1);
                        on_log(format!(
                            "[ipc] Scan started: {} files ({:.0} MB)",
                            files,
                            bytes as f64 / 1e6
                        ));
                    }
                    DarnerIpcEvent::ShaderTranslate {
                        done,
                        file_idx,
                        file_total,
                        ..
                    } => {
                        current_phase = format!(
                            "[2/2] Translating shaders ({done} compiled, file {file_idx}/{file_total})..."
                        );
                        current_done = file_idx;
                        current_total = file_total.max(1);
                    }
                    DarnerIpcEvent::ShaderTranslateDone {
                        done,
                        failed,
                        elapsed_s,
                    } => {
                        current_phase = format!(
                            "[2/2] Translated {done} shaders ({failed} skipped) in {elapsed_s:.1}s"
                        );
                        on_log(format!(
                            "[ipc] Shader translation finished: {done} compiled, {failed} skipped ({elapsed_s:.1}s)"
                        ));
                    }
                    DarnerIpcEvent::PipelineWarm {
                        round,
                        done,
                        total,
                        elapsed_s,
                    } => {
                        current_phase = format!(
                            "[2/2] Warming host pipelines (round {round}, {elapsed_s:.0}s)..."
                        );
                        current_done = done;
                        current_total = total.max(1);
                    }
                    DarnerIpcEvent::PipelineStore { done, total } => {
                        current_phase = "[2/2] Writing shared host pipeline library...".to_string();
                        current_done = done;
                        current_total = total.max(1);
                    }
                    DarnerIpcEvent::PreloadComplete { elapsed_s } => {
                        current_phase =
                            format!("Shader cache & pipeline preload complete ({elapsed_s:.1}s)");
                        current_done = current_total.max(1);
                        on_log(format!("[ipc] Preload complete in {elapsed_s:.1}s"));
                    }
                    DarnerIpcEvent::RuntimeState { stage, .. } => {
                        on_log(format!("[ipc] Runtime state: {stage}"));
                    }
                }
                on_progress(ShaderProgressUpdate {
                    phase: current_phase.clone(),
                    done: current_done,
                    total: current_total,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    vault_entries: 0,
                    dxbc_containers_found: 0,
                });
            }
        }

        match rx_line.recv_timeout(Duration::from_millis(250)) {
            Ok((is_err, line)) => {
                if is_err {
                    on_log(format!("[darner err] {line}"));
                    if tail_err.len() > 16 {
                        tail_err.remove(0);
                    }
                    tail_err.push(line);
                } else {
                    on_log(format!("[darner] {line}"));
                    if !ipc_active
                        && let Some((phase, done, total)) = parse_darner_preload_line(&line)
                    {
                        current_phase = phase;
                        current_done = done;
                        current_total = total.max(1);
                        on_progress(ShaderProgressUpdate {
                            phase: current_phase.clone(),
                            done: current_done,
                            total: current_total,
                            elapsed_ms: started.elapsed().as_millis() as u64,
                            vault_entries: 0,
                            dxbc_containers_found: 0,
                        });
                    }
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if last_tick.elapsed() >= Duration::from_secs(1) {
                    last_tick = Instant::now();
                    on_progress(ShaderProgressUpdate {
                        phase: current_phase.clone(),
                        done: current_done,
                        total: current_total,
                        elapsed_ms: started.elapsed().as_millis() as u64,
                        vault_entries: 0,
                        dxbc_containers_found: 0,
                    });
                }
                if last_heartbeat_log.elapsed() >= Duration::from_secs(5) {
                    last_heartbeat_log = Instant::now();
                    on_log(format!(
                        "[darner] Active ({}s): {} ({}/{})",
                        started.elapsed().as_secs(),
                        current_phase,
                        current_done,
                        current_total
                    ));
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for Darner preload: {e}"))?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Shader preparation cancelled by user.".to_string());
    }
    if !status.success() {
        let detail = if tail_err.is_empty() {
            String::new()
        } else {
            format!(": {}", tail_err.join(" | "))
        };
        return Err(format!(
            "Darner headless preload exited with code {}{}",
            status.code().unwrap_or(-1),
            detail
        ));
    }

    on_progress(ShaderProgressUpdate {
        phase: "Shader cache & pipeline preparation complete.".to_string(),
        done: current_total.max(1),
        total: current_total.max(1),
        elapsed_ms: started.elapsed().as_millis() as u64,
        vault_entries: 0,
        dxbc_containers_found: 0,
    });
    Ok(())
}

fn kill_process_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x08000000)
            .output();
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
    }
}

pub fn parse_darner_preload_line(line: &str) -> Option<(String, usize, usize)> {
    let parse_pair = |segment: &str| -> Option<(usize, usize)> {
        let (left, right) = segment.split_once(" of ")?;
        let done: usize = left.trim().parse().ok()?;
        let total_str: String = right.chars().take_while(char::is_ascii_digit).collect();
        let total: usize = total_str.parse().ok()?;
        Some((done, total))
    };

    if let Some((_, rest)) = line.split_once("shaders in the cache, file ")
        && let Some((done, total)) = parse_pair(rest)
    {
        return Some((
            "[2/2] Translating shader corpus...".to_string(),
            done,
            total,
        ));
    }
    // The metadata walk's announce: the tree is indexed before anything is
    // translated, and the total it found is the real one.
    if let Some(rest) = line.strip_prefix("scanning ")
        && let Some((count, _)) = rest.split_once(" shader files")
        && let Ok(total) = count.trim().parse::<usize>()
        && total > 0
    {
        return Some((
            "[2/2] Indexing the shader tree...".to_string(),
            0,
            total,
        ));
    }
    if line.contains(" in the library")
        && let Some((done, total)) = parse_pair(line)
    {
        return Some(("[2/2] Storing pipeline library...".to_string(), done, total));
    }
    if line
        .split_once(" of ")
        .is_some_and(|(a, _)| a.trim().bytes().all(|b| b.is_ascii_digit()))
        && let Some((done, total)) = parse_pair(line)
    {
        return Some(("[2/2] Compiling host pipelines...".to_string(), done, total));
    }
    None
}

fn load_existing_engram_keys(index_path: &Path) -> HashSet<(u64, u64)> {
    let mut keys = HashSet::new();
    let Ok(bytes) = std::fs::read(index_path) else {
        return keys;
    };
    if bytes.len() < 8 || &bytes[..8] != ENGRAM_INDEX_MAGIC {
        return keys;
    }
    let (chunks, _) = bytes[8..].as_chunks::<16>();
    for chunk in chunks {
        let h1 = u64::from_le_bytes(chunk[..8].try_into().unwrap_or([0; 8]));
        let h2 = u64::from_le_bytes(chunk[8..16].try_into().unwrap_or([0; 8]));
        keys.insert((h1, h2));
    }
    keys
}

fn collect_scan_candidates(lock: &FitLixoLockfile) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let max_files = 256usize;
    if let Some(pkg_dir) = &lock.package_dir {
        collect_shallow(pkg_dir, 2, max_files, &mut files);
    }
    if lock.darner.darner_dir.exists() {
        collect_shallow(&lock.darner.darner_dir, 2, max_files, &mut files);
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let nv_cache = PathBuf::from(local).join("NVIDIA").join("DXCache");
        if nv_cache.exists() {
            collect_shallow(&nv_cache, 1, max_files, &mut files);
        }
    }
    files
}

fn collect_shallow(dir: &Path, depth: usize, cap: usize, out: &mut Vec<PathBuf>) {
    if out.len() >= cap {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= cap {
            break;
        }
        let p = entry.path();
        if p.is_file() {
            let interested = p.extension().and_then(|e| e.to_str()).is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "exe" | "dll" | "cso" | "dxil" | "rpf" | "bin" | "nvph" | "config"
                )
            });
            if interested {
                out.push(p);
            }
        } else if p.is_dir() && depth > 0 {
            collect_shallow(&p, depth - 1, cap, out);
        }
    }
}

pub fn compute_profile_robdd_hash(lock: &FitLixoLockfile) -> u64 {
    let p = lock.active_profile_cfg();
    let mut bdd = Robdd::new();
    let mut root = bdd.var(if p.high_profile { 1 } else { 0 });
    if p.fullscreen {
        let v = bdd.var(2);
        root = bdd.and(root, v);
    }
    bdd.canonical_hash(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_shader_recompiler_populates_persistent_engram_vault() {
        let dir = std::env::temp_dir().join(format!("fitlixo-shader-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pkg = dir.join("pkg");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(pkg.join("app.exe"), b"MZdummyDXBCshaderPayload").unwrap();
        std::fs::write(pkg.join("MicrosoftGame.config"), b"<Game/>").unwrap();
        std::fs::write(pkg.join("test.cso"), b"DXBC\x01\x02\x03\x04").unwrap();

        let mut lock = FitLixoLockfile::new_default();
        lock.package_dir = Some(pkg.clone());
        lock.package_exe_name = "app.exe".to_string();
        lock.data_dir = dir.join("data");
        let mut f1 = F1Settings::default();

        let first =
            run_fast_shader_recompilation(&mut lock, &mut f1, 8192, 32768, None, |_| {}).unwrap();
        assert!(first.artifacts_scanned >= 3);
        assert!(first.dxbc_containers_found >= 2);
        assert!(first.vault_entries_added >= 3);
        assert!(first.vault_dir.join("engram_pack.bin").exists());
        assert!(first.vault_dir.join("engram_index.bin").exists());
        assert!(first.vault_dir.join("engram_norma.bin").exists());
        assert_eq!(first.norma_containers, first.artifacts_scanned as u64);
        assert!(!first.norma_accelerated);

        // Second pass on identical corpus hits existing vault index with 0 redundant inserts.
        let second =
            run_fast_shader_recompilation(&mut lock, &mut f1, 8192, 32768, None, |_| {}).unwrap();
        assert_eq!(second.vault_entries_added, 0);
        assert_eq!(second.total_vault_entries, first.total_vault_entries);
        assert_eq!(second.norma_scalar, first.norma_scalar);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A CPU-mirroring accelerator: it returns exactly what the core would
    /// compute on its own. The report must therefore match the `None` path
    /// field-for-field, proving the accelerator path preserves the vault and
    /// the norma.
    struct CpuMirrorAccelerator;

    impl NormAccelerator for CpuMirrorAccelerator {
        fn fingerprint_batch(
            &self,
            records: &[FingerprintRecord<'_>],
        ) -> Option<Vec<(u64, u64)>> {
            Some(
                records
                    .iter()
                    .map(|r| {
                        let fp = EngramFingerprint::compute(r.domain, r.payload, r.meta);
                        (fp.h1, fp.h2)
                    })
                    .collect(),
            )
        }

        fn fold_p61(&self, chunks: &[u64]) -> Option<u64> {
            Some(fold_shaders(chunks))
        }
    }

    #[test]
    fn the_accelerated_path_matches_the_cpu_fallback() {
        let dir =
            std::env::temp_dir().join(format!("fitlixo-shader-accel-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pkg = dir.join("pkg");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(pkg.join("app.exe"), b"MZdummyDXBCshaderPayload").unwrap();
        std::fs::write(pkg.join("test.cso"), b"DXBC\x01\x02\x03\x04").unwrap();

        let mut cpu_lock = FitLixoLockfile::new_default();
        cpu_lock.package_dir = Some(pkg.clone());
        cpu_lock.package_exe_name = "app.exe".to_string();
        cpu_lock.data_dir = dir.join("cpu-data");
        let mut cpu_f1 = F1Settings::default();
        let cpu =
            run_fast_shader_recompilation(&mut cpu_lock, &mut cpu_f1, 8192, 32768, None, |_| {})
                .unwrap();

        let mut gpu_lock = FitLixoLockfile::new_default();
        gpu_lock.package_dir = Some(pkg.clone());
        gpu_lock.package_exe_name = "app.exe".to_string();
        gpu_lock.data_dir = dir.join("gpu-data");
        let mut gpu_f1 = F1Settings::default();
        let accelerator = CpuMirrorAccelerator;
        let gpu = run_fast_shader_recompilation(
            &mut gpu_lock,
            &mut gpu_f1,
            8192,
            32768,
            Some(&accelerator),
            |_| {},
        )
        .unwrap();

        assert!(gpu.norma_accelerated);
        assert_eq!(gpu.norma_scalar, cpu.norma_scalar);
        assert_eq!(gpu.norma_containers, cpu.norma_containers);
        assert_eq!(gpu.total_vault_entries, cpu.total_vault_entries);
        assert_eq!(gpu.vault_entries_added, cpu.vault_entries_added);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An accelerator that refuses every call: the scan must fall back to the
    /// CPU and still produce the same report as the no-accelerator path.
    struct RefusingAccelerator;

    impl NormAccelerator for RefusingAccelerator {
        fn fingerprint_batch(
            &self,
            _records: &[FingerprintRecord<'_>],
        ) -> Option<Vec<(u64, u64)>> {
            None
        }
        fn fold_p61(&self, _chunks: &[u64]) -> Option<u64> {
            None
        }
    }

    #[test]
    fn a_refusing_accelerator_falls_back_cleanly() {
        let dir =
            std::env::temp_dir().join(format!("fitlixo-shader-refuse-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pkg = dir.join("pkg");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(pkg.join("app.exe"), b"MZdummyDXBCshaderPayload").unwrap();

        let mut lock = FitLixoLockfile::new_default();
        lock.package_dir = Some(pkg.clone());
        lock.package_exe_name = "app.exe".to_string();
        lock.data_dir = dir.join("data");
        let mut f1 = F1Settings::default();
        let accelerator = RefusingAccelerator;
        let report = run_fast_shader_recompilation(
            &mut lock,
            &mut f1,
            8192,
            32768,
            Some(&accelerator),
            |_| {},
        )
        .unwrap();
        assert!(!report.norma_accelerated);
        assert!(report.vault_entries_added >= 1);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
