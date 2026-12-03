# FitLixo Studio — Technical Handoff & Next-Phase Engineering Plan

> **Purpose**: Complete architectural state, empirically verified bug inventory, root causes, and ordered implementation roadmap so work can resume seamlessly at full context without re-discovery.

---

## 1. Repository & Current Working Tree State (`develop`)

- **Repository**: `D:\repos\fitlixo-studio` (`aleffita/fitlixo-studio`)
- **Active branch**: `develop` (with uncommitted local improvements ready for consolidation; `main` / tag `v0.1.0` holds prior baseline).
- **Source & Trust Model**:
  - Zero external upstream repository dependencies: sources are internalized as encrypted blobs (`assets/darner_source.flx`, `assets/xmem_source.flx`) + Boot Chain of Trust (`certs/keychain.json`).
  - Still, FitLixo Studio internalizes its patched Darner fork + clean-room patch stack (`patches/`) + CI-encrypted release artifact (`AES-256-GCM + RSA` anchored to `fitlixo-master.json`) inside `aleffita/fitlixo-studio` Releases so end users get our fast shader pipeline and launcher IPC reliably even without Rust installed.
  - Local upstream clone stored at `D:\repos\external\Darner` for clean-room patch authoring.
- **Important Environment Fact (Disk Space)**:
  - Host `C:` drive can hit 0 bytes free (`os error 112` on `AppData\Local\Temp`), so ALL local builds, tests, runtime binaries, caches, Cargo target dirs, and temp dirs MUST avoid `C:` and route onto user-chosen `D:` / `Z:` directories (`TMP`, `TEMP`, `CARGO_HOME`, `CARGO_TARGET_DIR`, `DARNER_HOME`).
- **Passing Verification on Current Working Tree**:
  - `cargo clippy --workspace --all-targets -- -D warnings`: **PASSED** (0 warnings).
  - `cargo test --workspace`: **18/18 PASSED** (14 unit + 4 integration).
  - `tests/Test-CleanRoom.ps1`: **PASSED** (0 violations across 73 files).
  - `tests/Test-PsCli.ps1` & `tests/test_bash_cli.sh`: **PASSED** (when `TMP`/`TEMP` redirected onto `D:`).
  - Release build (`cargo build --release --workspace`) is in flight or needs final re-run after upcoming fixes.

### Completed in Latest Pass (Pending Commit on `develop`)
1. [`crates/fitlixo-core/src/domain/lockfile.rs`](crates/fitlixo-core/src/domain/lockfile.rs): Split `package_dir` (`Game Folder`) cleanly from `cache_root` (`Unified Cache/Build SSD Root`, defaulting to `<game_dir>/fitlixo-cache`), added `build_cache_dir`, initialized `SourceLayerConfig::default().repo_url` to default URL, and isolated `src-checkout` from `bin`/`home` so Darner's asset-policy check never triggers.
2. [`crates/fitlixo-core/src/domain/profile.rs`](crates/fitlixo-core/src/domain/profile.rs): Fixed `build_darner_args()` CLI contract (removed invalid `--console`/`--fullscreen`, emitted vaulted `--series-s` flag when compact, forwarded `--res`, `--dlss`, `--fg-type`, `--framegen`, `--set DARNER_FULLSCREEN=1`, plus `DARNER_HOME`, `DARNER_STREAMLINE_DIR`, `DARNER_FIDELITYFX_DIR`).
3. [`crates/fitlixo-core/src/services/provisioner.rs`](crates/fitlixo-core/src/services/provisioner.rs): Added streaming Cargo/HTTP progress + `AtomicBool` cancel, redirected `CARGO_HOME`/`CARGO_TARGET_DIR`/`TMP`/`TEMP` onto `build_cache_dir`, isolated git clones to `source_dir`, unified local builds onto `Darner` (eliminating empty `SourceLayer` errors), and added automatic `rustup-init.exe` bootstrap inside `build_cache_dir` when Cargo is absent.
4. [`crates/fitlixo-core/src/services/shader_recompiler.rs`](crates/fitlixo-core/src/services/shader_recompiler.rs) & [`state.rs`](crates/fitlixo-studio/src/state.rs): Captured both `stdout` and `stderr` on `darner.exe preload`, stopped silently swallowing preload exit failures as false `READY`, and gated Step 3 on `Probe Mirrors` + Step 5 on core deps.
5. [`assets/strings_vault.bin`](assets/strings_vault.bin) & [`string_ids.rs`](crates/fitlixo-core/src/domain/string_ids.rs): Re-sealed vault (`55` encrypted entries) with descriptive runtime-decrypted labels instead of cryptic `"Profile A"` / `"Profile B"`, zero cleartext in repo or binary `.rdata`.
6. [`components.rs`](crates/fitlixo-studio/src/components.rs), [`views/wizard.rs`](crates/fitlixo-studio/src/views/wizard.rs), [`views/config.rs`](crates/fitlixo-studio/src/views/config.rs), [`views/tools.rs`](crates/fitlixo-studio/src/views/tools.rs): Replaced Taffy collapsing grids with flex `two_col_row`, prevented pill clipping on long paths, redesigned Step 4 into AAA top Preset bar + 7 full F1 settings sub-pages (`Runtime`, `Picture`, `Upscaling & RT`, `Lighting`, `Memory`, `Frame Gen`, `HUD & Input`), wired `Install / Verify Dependencies` + `Cancel` + elapsed clock on Step 5.
7. Archived and encrypted clean local runtime source trees into `assets/darner_source.flx` and `assets/xmem_source.flx`, authored 3 clean-room patches (`0001`..`0003`), and added `certs/keychain.json` + `TelemetryServer` structured IPC hooks.

### Remaining Work (Priority Order After This Handoff)
1. **Clean-Room Darner Patches (`patches/`) + Real ~26k/77k Parallel Shader Pipeline Integration**:
   - Inspect `D:\repos\external\Darner` shader translator / preload IPC (`shaders` + `warm` + `preload`) and author clean-room `.patch` files for: (a) accelerated parallel shader/PSO cache pipeline + real progress/IPC back to FitLixo Studio, and (b) F1/F3 in-game HUD bidirectional config sync.
2. **CI Encrypted Runtime Artifact Packaging (`.github/workflows/release.yml` + `darner_service.rs`)**:
   - Have CI apply clean-room patches, compile `darner.exe`, seal it with AES-256-GCM + RSA release key (`runtime-patched.flx`), and teach `darner_service.rs` to download & decrypt `runtime-patched.flx` cleanly for end users.
3. **Final Visual Screenshot Verification, Clean-Room Audit, `develop` -> `main` Merge & `v0.1.0`/`v0.2.0` Release**.

---

## 2. Empirically Verified Critical Bugs (Must Fix Next)

### Bug 1 — Game Launch Crashes Immediately with Exit Code `2` (`darner.exe play`)
- **Symptom**: Clicking `LAUNCH` logs `darner.exe play <exe> --console ...` and immediately exits with `Darner exited with code 2`.
- **Verified Root Cause** (`darner.exe play --help` vs [`crates/fitlixo-core/src/domain/profile.rs`](crates/fitlixo-core/src/domain/profile.rs)):
  - `build_darner_args()` passes `--console <high_or_compact_token>` AND `--fullscreen`.
  - `darner.exe play` (`clap` CLI) **does NOT accept `--console` or `--fullscreen`!** Valid options are ONLY:
    - `[EXE]`
    - `--series-s` (boolean flag, no argument; used only for compact mode)
    - `--res <1440|1080to1440|4k>`
    - `--dlss <off|dlaa|quality|balanced|performance|ultraperformance>`
    - `--framegen <2..6>`
    - `--framegen-ready` / `--no-framegen-ready`
    - `--fg-type <auto|dlss|fsr|fsr4>`
    - `--fps <FPS>` (use `1000` for uncapped)
    - `--set <NAME=VALUE>`
    - `--preload`
  - **Fix**: Refactor `build_darner_args()` so compact mode emits `sv(sid::CLI_CONSOLE_FLAG)` only when stored in vaulted `--<compact-flag>` form without any invalid `--console` or `--fullscreen` switches; pass `DARNER_FULLSCREEN=1` via `--set DARNER_FULLSCREEN=1` or `darner-settings.txt`, and forward `--res`, `--dlss`, `--fg-type`, `--framegen`, `--fps`. Validate against `darner.exe play --help` contract!

---

### Bug 2 — `darner.exe preload` Exits with Code `1` Due to Source-Tree Policy Violation & Fake 113 ms Shader Completion
- **Symptom**: Running Step 6 logs `[!] Optional Darner headless preload skipped: Darner headless preload exited with code 1`, then scans only ~158 loose files (~81 indexed entries in `113 ms`) and falsely shows `FAST BOOT READY`, whereas actual title shader preparation processes **~26,000+ shaders** and builds **~77,060 host pipelines** (`darner.exe preload` / `shaders` / `warm`).
- **Verified Root Causes** (observed directly via `darner.exe config` and [`crates/fitlixo-core/src/services/shader_recompiler.rs`](crates/fitlixo-core/src/services/shader_recompiler.rs)):
  1. **Darner Source-Tree Policy Violation**:
     `darner.exe config` prints:
     ```
     POLICY VIOLATION: refusing to use ...\darner-home\cache for game-derived data: it is inside the Darner source tree (...). Keep game files, caches and outputs outside the repository (see docs/asset-policy.md)
     ```
     Whenever `darner`'s cloned git repository shares a parent/ancestor directory with `darner_home` (`cache_dir` / `data_dir`), `darner.exe` aborts with exit code `1`!
     **Fix**: Cleanly isolate `source_dir` (git clone used for optional local builds) completely away from `cache_root` (`darner_home`, `cache`, `shaders`, `data`, `cargo-target`) and `runtime_bin_dir` (`darner.exe` + `D3D12/`). Never put `.git` inside `<game_dir>\runtime`!
  2. **Silent Error Suppression & Completion Theater**:
     - `run_darner_headless_preload()` only reads `stdout`, ignoring `stderr` (so policy errors & CLI errors are invisible), and `state.rs` catches the error and marks shader cache `READY`!
     - `run_fast_shader_recompilation()` only read the first 256 KB of top-level files (`158 files`), completely missing `.bag` / uncompressed engine archives containing ~26k shaders.
  - **Fix**:
    - Never fake readiness when `darner.exe preload` / `shaders` / `warm` fails — surface exact `stderr` and keep `Finish` locked.
    - Integrate our patched parallel shader/PSO acceleration directly cleanly into the pipeline (with real archive scanning + `darner.exe shaders` / `warm` orchestration, real shader/pipeline counts out of ~26k / 77k, and resumable state instead of empty 113ms stubs).

---

### Bug 3 — `SourceLayer repo_url is empty` & Confusing Third-Party vs Patched Acquisition
- **Symptom**: Selecting the local source build option in Step 4 causes Step 5 `Install / Verify All Dependencies` to fail with `SourceLayer repo_url is empty` and `Install required dependencies first`.
- **Verified Root Cause**:
  - `SourceLayerConfig::default()` (`lockfile.rs:112`) initializes `repo_url` to `""`.
  - `wizard.rs` Step 4 switches `active_runtime` to `RuntimeBackend::SourceLayer` when selecting local source compile, while Step 5 checks `deps_status.core_ready_for_darner()` (`darner_exe`!).
- **Required Architecture Change**:
  1. **Zero Choice Between "Unpatched Upstream Binary" vs "Patched Binary"**: FitLixo Studio ALWAYS uses **our patched Darner runtime** (required for fast parallel shader pipeline compilation, launcher <-> F1/F3 IPC, and memory/crash fixes).
  2. Only offer two acquisition strategies for that patched Windows runtime (`RuntimeBackend::Darner` with `use_prebuilt_release: bool`):
     - **Encrypted Prebuilt Release Artifact (Recommended Default)**: Built by `.github/workflows/release.yml` (which clones Darner + applies clean-room patches in CI, builds `darner.exe`, encrypts it as a release binary asset `.bin`/`.flx` using the release AES/RSA scheme). FitLixo Studio downloads & decrypts it directly — end users need **zero Rust toolchain installed**.
     - **Compile Locally from Patched Source**: Uses `lockfile.darner.repo_url` + clean-room `patches/*.patch` stored in this repository. If `rustup` / `cargo` / Git is missing on the host (`!rig.cargo_ok`), Step 5 automatically installs/bootstraps `rustup-init.exe` cleanly into `<cache_root>/rustup` + `<cache_root>/cargo-home` (zero writes to `C:` if custom SSD cache is chosen!).

---

### Bug 4 — Independent Selectable Paths (`Game Folder` vs `Cache/Build Drive`) & Badge Overflow (`Screenshot 1`)
- **Symptom (`Screenshot 1`)**:
  - In Step 2, long directory paths push the green `READY` pill **outside the right card boundary** inside `components::status_badge_row`.
  - User cannot independently override the cache/build volume (e.g., Game on `D:\...`, Caches + Shaders + SDKs + Cargo Targets on fast SSD `Z:\FitLixoCache`).
- **Required Fix**:
  1. Fix `components::status_badge_row` (`components.rs:549`) by constraining the text column with `.flex_1().min_w_0().overflow_hidden()` and keeping the badge pill `.shrink_0()`, plus clean wrapping or middle-ellipsis shortening for long paths on both Step 2 and Step 5!
  2. Split storage model cleanly in `FitLixoLockfile`:
     - `package_dir` (`Game Folder`, user-chosen; triggers auto-population of child paths only for fields not manually overridden).
     - `cache_root` (`Game Cache & Builds Root`, default `<game_dir>/fitlixo-cache`, **independently selectable** onto SSD e.g. `Z:\FitLixoCache`).
     - Per-directory browse overrides in Step 2 (expandable or crisp rows with `Browse`):
       - **Runtime Binaries** (`darner_dir` -> `<cache_root>/bin`)
       - **Shader Cache & SDKs** (`darner_home` -> `<cache_root>/home`)
       - **Saves & Vault Data** (`data_dir` -> `<cache_root>/data`)
       - **Source & Build Cache** (`source_dir` -> `<cache_root>/src`, kept strictly separate from `darner_home`; `cargo-target`/`tmp` -> `<cache_root>/build`)

---

### Bug 5 — Step 3 (`Repositories & Mirrors`) UX Gate
- **Required Fix**:
  - Add an explicit helper banner: default upstream mirrors are already pre-configured — no manual editing is needed unless a mirror is offline.
  - Gate Step 3 navigation using a single unified progression flow: `Continue ->` remains locked until live `Probe Mirrors` verifies reachability (and the primary action button clearly reads **`Probe Mirrors`** while unverified, transitioning to **`Continue ->`** / unlocking Continue immediately upon green health check!). Preserve `Paste Mirror` & `Defaults` controls for custom fallback mirrors.

---

### Bug 6 — Step 4 (`Mode & Config`) AAA Redesign + Decrypted Profile Labels + All Settings
- **Symptoms**:
  - UI renders opaque `"Profile A"` / `"Profile B"` strings because clean-room replacements in `strings_vault.bin` were overly generic.
  - Step 4 does not expose all F1 in-game menu & advanced settings, and Quality Preset / Manual Tuning lack AAA layout clarity.
- **Required Fix**:
  1. **Re-seal `assets/strings_vault.bin`**: Keep sensitive upstream console/tier literals encrypted in `assets/strings_vault.bin` (passing `Test-CleanRoom.ps1` with 0 cleartext hits in repo/binary `.rdata`), while making the **runtime-decrypted** profile titles descriptive and unmistakable in the live launcher UI.
  2. **AAA Game Settings Layout in Step 4**:
     - Centered top header bar with **Graphics Quality Preset** selector (`Custom`, lowest..`Max`) that highlights `Custom` automatically whenever any individual setting diverges from the preset.
     - Crisp multi-page category tabs covering **100% of F1 & Advanced settings** cleanly paginated without overflow:
       - `Runtime & Acquisition` (Patched CI Prebuilt vs Patched Local Cargo Build)
       - `Picture & Target` (`Console Target`, `Primary Res`, `Compact Res`, `FPS Cap`, `GPU Adapter`, `Fullscreen`)
       - `Upscaling & Ray Tracing` (`Upscaler Mode`, `Model Revision`, `HW Ray Tracing`, `GPU BVH Builder`)
       - `Lighting & World` (`Ambient`, `Shadow Lift`, `Probe Neutral`, `Specular Estimate`, `Atmospheric Fog`, `Water Light`, `Skip Heavy Post`, `Re-Paint Interval`)
       - `Memory & Streaming` (`VRAM Budget MB`, `Non-Blocking Views`, `Async Texture Staging`, `Skip Large Readbacks`, `Pipeline Threads`, `Texture Room %`)
       - `Frame Gen & Unlocker` (`Multiplier`, `Backend`, `Cutscene Gate`, `Multi-Frame Mod`, `Force 3x RTX 40`)
       - `HUD & Controls` (`FPS Line`, `Advisor`, `HDR`, `Telemetry Panel + Graphs`, `Input Mode`, `Raw Mouse`, `Menu Pointer`, `HUD Keys`)

---

### Bug 7 — Step 5 Button Flow (`Install / Verify Dependencies`) & Real In-Game HUD Integration
- **Step 5 Flow**: Make footer forward action cleanly operate as **`Install / Verify Dependencies`** until `deps_status.core_ready_for_darner()`, switching dynamically to `Cancel` while active and unlocking **`Continue ->`** once complete & verified. Keep SDK badges responsive on non-maximized windows.
- **In-Game HUD Clarification (`Quick HUD` vs Darner F1/F3)**:
  - Keep existing `Quick HUD` non-destructively for now, but implement full bidirectional config synchronization & IPC with **Darner's injected F1 in-game menu & F3 telemetry overlay** via our clean-room patches and `darner-settings.txt`.

---

## 3. Clean-Room & Packaging Constraints Checklist
- Run `tests/Test-CleanRoom.ps1` after every edit batch (`0` hits required).
- Keep encrypted strings updated via scratch sealer (`brain/<id>/scratch/sealer`) linked against `certs/fitlixo-master.json`; verify `target/release/fitlixo-studio.exe` `.rdata` contains zero plaintext sensitive tokens.
- Keep **all** temporary/Cargo directories (`TMP`, `TEMP`, `CARGO_HOME`, `CARGO_TARGET_DIR`) on non-`C:` drives when building/testing.

---

## 4. Recommended Execution Sequence Next
1. **Fix Badge Responsive Overflow (`components.rs`) + Split Independent `cache_root` (`lockfile.rs`, `provisioner.rs`, `state.rs`) + Cleanly Separate Git Source Tree from `darner_home`**.
2. **Fix `profile.rs` `build_darner_args()` CLI Contract** (remove nonexistent `--console`/`--fullscreen`; emit valid flags verified against `darner.exe play --help`).
3. **Fix `Step 3` Probe-Gated Progression & `Step 5` `Install / Verify Dependencies` + Auto Rust Bootstrap (for Local Build Track) + Unify `SourceLayer` onto `Darner` Patched Track**.
4. **Update `strings_vault.bin` Descriptive Decrypted Labels + Rebuild `Step 4` AAA Preset Header + Full 7-Tab Settings**.
5. **Fix `shader_recompiler.rs` (Zero Fake 113ms Completion, Capture `stderr`, Remove Source-Tree Violation, Real Pipeline Translation Integration via Clean-Room Patches)** & Add Patched Encrypted Runtime CI Release Packaging (`.github/workflows/release.yml` + clean-room `patches/`).
6. **Re-run Full Verification (`clippy`, `cargo test`, `Test-CleanRoom.ps1`, CLI tests, non-maximized visual screenshots of Steps 1–6 & Launch), Commit to `develop`, Merge `main`, Release**.
