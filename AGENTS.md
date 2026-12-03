# FitLixo Studio — Project Instructions

## Mission

The fitlixo-studio runtime launcher + configuration studio: the retro-compilation of shaders as normas, the dual-GPU heterogeneous pre-process pipeline (the primary = the game, the secondary = the entire pre-processing), the BCPack depack via CUDA, the NVENC/AV1 video decode, and the OptiX BVH — all replacing the DXC/DXIL compiler dependency. The integrated runtime is the vendored Darner with our clean-room patches (0001..0005+).

## The Vendor Pipeline (the learned discipline)

The launcher NEVER compiles the Darner exe. The compilation is the
PIPELINE's job (the CI release workflow OR the local build script that
mirrors it deterministically).

**The CI release pipeline** (`.github/workflows/release.yml`):
1. Builds the launcher (fitlixo-studio.exe)
2. Uses the launcher's CLI commands (--extract-blob, --seal-blob,
   --wrap-blob-layer) to: extract the Darner source blob, apply the
   patch stack, build the patched Darner via Cargo, seal it, and
   wrap it with the keychain
3. Packages everything into the release artifacts

**The LOCAL build script** (`scripts/build-local-release.ps1`):
Mirrors the CI release pipeline EXACTLY — the same steps, the same
CLI commands, the same output. One command produces the local release:
```powershell
.\scripts\build-local-release.ps1
```
The output: `dist/fitlixo-studio.exe` + `dist/darner-patched.flx` (the
encrypted patched runtime). The launcher uses the encrypted artifact
via `darner_service.rs` (the download & decrypt path) — the wizard
Step 5 deploys it to `bin_dir`.

**The provisioner** (`provision_source_and_patches`): the RUNTIME stage
— when the user runs Step 5, it downloads/decrypts the pre-built
artifact OR compiles from the source (the "compile locally" option).
The provisioner is the DEPLOYMENT path, not the BUILD path.

**The retro_compile.rs**: the SERVICE layer — validates the norma,
plans the GPU split, reports the DXC eliminations. It runs in the
runtime and in the provisioner, not in the launcher's build.

## Git Discipline (HARD RULES)

- **NEVER open a PR without compiling AND testing everything locally first.** The user tests the release exe BEFORE any push, any PR, any merge. The sequence is ALWAYS: build → test → the user tests → the greenlit → THEN push/PR/merge.
- **NEVER merge without the user's explicit greenlit.** The develop→main merge, the PR creation, the push — all gated on the user's approval after they confirmed the exe works.
- **The user is the quality gate.** The code compiles and tests green? Good. But the EXE must work for the USER before anything goes upstream. No exceptions.
- **Keep commits local on the working branch until the user says go.**
- The branch convention: `feat/<name>` → PR → merge on `develop` → fast-forward `main`. But the TIMING is the user's.

## Clean-Room Rules (NON-NEGOTIABLE)

- Zero cleartext sensitive strings in the repo or the binary `.rdata`.
- The encrypted blobs (`assets/*.flx`, `string_vault.bin`) are the content carriers.
- The patches (`patches/*.patch`) are the clean-room modifications to the vendored Darner.
- `tests/Test-CleanRoom.ps1` must pass with 0 violations after every edit batch.
- No third-party binaries or proprietary assets in the repo.

## Build Discipline

- ALL temp dirs, Cargo caches, and target dirs route to `D:` / user-chosen SSD (NEVER `C:` — the disk space constraint).
- `cargo build --release --workspace` before the user tests.
- `cargo clippy --workspace --all-targets -- -D warnings` before ANY commit.
- `cargo test --workspace` before ANY commit.
- `tests/Test-CleanRoom.ps1` before ANY commit.

## Architecture (Hexagonal)

- `domain/`: the pure models (the lockfile, the profile, the settings, the math accel)
- `ports.rs` & `adapters.rs`: the CommandExecutor trait
- `services/`: the services (the shader retro-compiler, the CUDA UMA, the pre-compile pipeline, the provisioner)
- `fitlixo-studio`: the GPUI desktop app + the CLI
- `patches/`: the clean-room Darner patches (0001..0005+)
- `crates/fitlixo-core/src/services/retro_compile.rs`: the shader norma (the fold of ALL container fingerprints)
- `crates/fitlixo-core/src/services/precompile_pipeline.rs`: the dual-GPU pipeline plan, the bit-identity check, the toolset status

## What the user tests (the release exe)

- `target/release/fitlixo-studio.exe` — the release build
- The wizard onboarding (the Steps 1..6) with the toolset detection
- The shader pre-compile pipeline (the norma computation, the dual-GPU plan)
- The runtime launch (`darner.exe play`) with the norma O(1) boot

## The retro-compilation pipeline (the current state)

- `retro_compile.rs`: the shader norma (the Pedersen fold of ALL container fingerprints — the Mersenne p=2^61-1 field, the exact mulmod, 26000 containers → 32 bytes)
- `precompile_pipeline.rs`: the dual-GPU plan (the primary = the game, the secondary = the entire pre-process), the bit-identity check, the toolset status
- The patches 0004 (the norma O(1) boot in Darner) + 0005 (the dual-GPU pipeline in Darner) integrate into the vendored runtime
- The NEXT: the user tests the exe → the results → the fixes → the greenlit → then PR
