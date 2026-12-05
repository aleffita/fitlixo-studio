//! Build the launcher's fixed EIB CUDA module.
//!
//! Preference order (all optional; a missing/broken toolchain never fails the
//! build, it disables the co-processor):
//!
//! 1. **AOT fatbin**, `sm_61` + `sm_75` cubins: runs on both the GTX 1050 Ti
//!    (`sm_61`) and the RTX 2060 (`sm_75`) with no PTX and no driver JIT. This
//!    needs the CUDA 12.x toolkit and its supported MSVC host compiler (14.29 on
//!    this rig); newer toolkits dropped `sm_61`.
//! 2. **AOT fatbin**, `sm_75` only (CUDA 13.x).
//! 3. **PTX** `compute_61` / `compute_75` (the driver JITs at module load).
//!
//! Both `eib_kernels.fatbin` and `eib_kernels.ptx` are always written (maybe
//! empty) so the `include_bytes!` in `coproc_cuda.rs` resolves; the loader
//! prefers the fatbin.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    // The release lane, gated at BUILD time: `make release ENV=dev|staging`
    // sets FITLIXO_ENV and the code gates with #[cfg(fitlixo_env_dev)] etc.
    // No env-var soup at runtime — the artifact knows its lane, and the
    // keychain manifest carries the same channel for the runtime side.
    let env = std::env::var("FITLIXO_ENV").unwrap_or_else(|_| "dev".to_string());
    let lane = match env.trim().to_ascii_lowercase().as_str() {
        "staging" => "staging",
        "prod" => "prod",
        _ => "dev",
    };
    for lane in ["dev", "staging", "prod"] {
        println!("cargo:rustc-check-cfg=cfg(fitlixo_env_{lane})");
        if lane == env {
            println!("cargo:rustc-cfg=fitlixo_env_{lane}");
        }
    }
    println!("cargo:rerun-if-env-changed=FITLIXO_ENV");

    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let source = manifest.join("cuda").join("eib_kernels.cu");
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo output dir"));
    let fatbin = out_dir.join("eib_kernels.fatbin");
    let ptx = out_dir.join("eib_kernels.ptx");

    println!("cargo:rerun-if-changed={}", source.display());
    println!("cargo:rerun-if-env-changed=PATH");
    println!("cargo:rerun-if-env-changed=CUDA_PATH");
    println!("cargo:rerun-if-env-changed=EIB_NVCC");

    // include_bytes! needs both files present; start them empty (disabled).
    let _ = std::fs::write(&fatbin, b"");
    let _ = std::fs::write(&ptx, b"");

    let nvccs = nvcc_candidates();
    let ccbins = msvc_ccbins();

    // 1/2: AOT fatbins.
    let fatbin_shapes: [&[&str]; 2] = [
        &[
            "--fatbin",
            "-O3",
            "--std=c++14",
            "-gencode=arch=compute_61,code=sm_61",
            "-gencode=arch=compute_75,code=sm_75",
            "-gencode=arch=compute_75,code=compute_75",
        ],
        &[
            "--fatbin",
            "-O3",
            "--std=c++14",
            "-gencode=arch=compute_75,code=sm_75",
            "-gencode=arch=compute_75,code=compute_75",
        ],
    ];
    for shape in fatbin_shapes {
        for nvcc in &nvccs {
            let mut ccbin_opts: Vec<Option<&Path>> = vec![None];
            ccbin_opts.extend(ccbins.iter().map(|p| Some(p.as_path())));
        for ccbin in ccbin_opts {
            if run_nvcc(nvcc, ccbin, shape, &source, &fatbin) {
                println!("cargo:warning=EIB CUDA module built as AOT fatbin ({nvcc:?})");
                return;
            }
        }
        }
    }

    // 3: PTX fallback (driver JIT).
    for arch in ["compute_61", "compute_75"] {
        let args = ["--ptx", "-O3", "--std=c++14", "-arch", arch];
        for nvcc in &nvccs {
            let mut ccbin_opts: Vec<Option<&Path>> = vec![None];
            ccbin_opts.extend(ccbins.iter().map(|p| Some(p.as_path())));
            for ccbin in ccbin_opts {
                if run_nvcc(nvcc, ccbin, &args, &source, &ptx) {
                    println!("cargo:warning=EIB CUDA module built as PTX ({arch}); the driver JITs it");
                    return;
                }
            }
        }
    }

    println!("cargo:warning=nvcc could not build the EIB module; the launcher co-processor stays disabled");
}

/// Try one `nvcc` invocation. When `ccbin` names an MSVC toolset dir, the
/// command runs through a generated `.cmd` that first calls `vcvarsall.bat`
/// for that toolset, because CUDA 12.x rejects the newest installed MSVC and
/// `-ccbin` alone does not fix the `INCLUDE` path. Returns whether it produced
/// a non-empty output.
fn run_nvcc(nvcc: &Path, ccbin: Option<&Path>, args: &[&str], source: &Path, output: &Path) -> bool {
    let result = if let Some((vcvars, ver)) = ccbin.and_then(vcvars_for) {
        static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let script = std::env::temp_dir().join(format!("eib-nvcc-{}-{n}.cmd", std::process::id()));
        let mut body = String::from("@echo off\r\n");
        body.push_str(&format!(
            "call \"{}\" x64 -vcvars_ver={ver} >nul\r\n",
            vcvars.display()
        ));
        body.push('"');
        body.push_str(&nvcc.display().to_string());
        body.push('"');
        for a in args {
            body.push(' ');
            body.push_str(a);
        }
        body.push_str(" \"");
        body.push_str(&source.display().to_string());
        body.push_str("\" -o \"");
        body.push_str(&output.display().to_string());
        body.push_str("\"\r\n");
        if std::fs::write(&script, body).is_err() {
            return false;
        }
        let out = Command::new("cmd")
            .args(["/d", "/s", "/c"])
            .arg(&script)
            .output()
            .ok();
        let _ = std::fs::remove_file(&script);
        out
    } else {
        let mut cmd = Command::new(nvcc);
        cmd.args(args);
        if let Some(ccbin) = ccbin {
            cmd.arg("-ccbin").arg(ccbin);
        }
        cmd.arg(source).arg("-o").arg(output);
        cmd.output().ok()
    };
    match result {
        Some(result) if result.status.success() => {
            std::fs::metadata(output).map(|m| m.len() > 0).unwrap_or(false)
        }
        Some(result) => {
            let err = String::from_utf8_lossy(&result.stderr);
            let first = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
            println!("cargo:warning=nvcc {} stderr: {first}", nvcc.display());
            false
        }
        None => false,
    }
}

/// `(<vs>/VC/Auxiliary/Build/vcvarsall.bat, "<major>.<minor>")` for a toolset
/// dir `<vs>/VC/Tools/MSVC/<ver>/bin/Hostx64/x64`.
fn vcvars_for(ccbin: &Path) -> Option<(PathBuf, String)> {
    let ver = ccbin
        .parent()?
        .parent()?
        .parent()?
        .file_name()?
        .to_str()?
        .to_string();
    let mut parts = ver.split('.');
    let short = format!("{}.{}", parts.next()?, parts.next()?);
    let vc = ccbin
        .parent()?
        .parent()?
        .parent()?
        .parent()?
        .parent()?
        .parent()?;
    let vcvars = vc.join("Auxiliary").join("Build").join("vcvarsall.bat");
    vcvars.exists().then_some((vcvars, short))
}

/// The `nvcc` executables to try, most-preferred first. `EIB_NVCC` wins, then
/// `CUDA_PATH`, then the common install roots (newest version first), then PATH.
fn nvcc_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = std::env::var_os("EIB_NVCC") {
        out.push(PathBuf::from(p));
    }
    if let Some(p) = std::env::var_os("CUDA_PATH") {
        out.push(PathBuf::from(p).join("bin").join("nvcc.exe"));
    }
    for base in [
        "D:\\CUDA",
        "C:\\CUDA",
        "C:\\Program Files\\NVIDIA GPU Computing Toolkit\\CUDA",
    ] {
        let Ok(entries) = std::fs::read_dir(base) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        versions.sort();
        versions.reverse();
        for version in versions {
            out.push(version.join("bin").join("nvcc.exe"));
        }
    }
    out.push(PathBuf::from("nvcc"));
    out
}

/// The MSVC host-compiler directories to try, oldest toolset first: CUDA 12.x
/// accepts 14.29 but rejects 14.51+, and newer toolkits accept any. A directory
/// is the one holding `cl.exe` (for `nvcc -ccbin`).
fn msvc_ccbins() -> Vec<PathBuf> {
    let mut found: Vec<(u32, PathBuf)> = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();
    for key in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(p) = std::env::var_os(key) {
            roots.push(PathBuf::from(p).join("Microsoft Visual Studio"));
        }
    }
    roots.push(PathBuf::from("C:\\Program Files\\Microsoft Visual Studio"));
    roots.push(PathBuf::from("D:\\Program Files\\Microsoft Visual Studio"));
    for root in roots {
        let Ok(years) = std::fs::read_dir(&root) else {
            continue;
        };
        for year in years.flatten() {
            let Ok(editions) = std::fs::read_dir(year.path()) else {
                continue;
            };
            for edition in editions.flatten() {
                let Ok(toolsets) = std::fs::read_dir(
                    edition.path().join("VC").join("Tools").join("MSVC"),
                ) else {
                    continue;
                };
                for toolset in toolsets.flatten() {
                    let cl_dir = toolset.path().join("bin").join("Hostx64").join("x64");
                    if !cl_dir.join("cl.exe").exists() {
                        continue;
                    }
                    // The leading version (e.g. 14.29.30133 -> 1429) orders toolsets.
                    let rank = toolset
                        .file_name()
                        .to_str()
                        .and_then(|n| {
                            let mut parts = n.split('.');
                            let major = parts.next()?.parse::<u32>().ok()?;
                            let minor = parts.next()?.parse::<u32>().ok()?;
                            Some(major * 100 + minor)
                        })
                        .unwrap_or(0);
                    found.push((rank, cl_dir));
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found.into_iter().map(|(_, p)| p).collect()
}
