# FitLixo Studio — Project Instructions

## Mission

The fitlixo-studio runtime launcher + configuration studio: the retro-compilation of shaders as normas, the dual-GPU heterogeneous pre-process pipeline (the primary = the game, the secondary = the entire pre-processing), the BCPack depack via CUDA, the NVENC/AV1 video decode, and the OptiX BVH — all replacing the DXC/DXIL compiler dependency. The integrated runtime is the vendored Darner with our clean-room patches (0001..0005+).

## The Vendor Pipeline (the learned discipline)

The launcher NEVER compiles the Darner exe. The BUILD SYSTEM produces
the patched Darner exe deterministically — locally OR in CI. The
launcher at runtime uses ONE of two sources, gated by the
`build-marker.json`:

- **The dev-privileged local build** (`scripts/build-local-release.ps1`):
  writes `dist/build-marker.json`. The wizard Step 3 SHOWS the Local/
  Remote selector. The provisioner uses the local `dist/darner-patched.flx`
  with the `.local` cert variants when the user selects Local.

- **The CI/CD pipeline build** (no marker): the selector DOES NOT
  appear. The Remote release is the only option — the launcher
  downloads from GitHub Releases.

**The build system produces BOTH the launcher exe AND the patched
Darner artifact.** They ship together. The compilation is AOT (the
build system stage), never JIT (the launcher runtime).

**The build script** (`scripts/build-local-release.ps1`): mirrors the
CI release pipeline deterministically — the same steps, the same CLI
commands, the same output. One command produces the local release.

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

## Release Pipeline (the full flow)

1. **Work stays local until the user greenlights** (the hard rule above).
2. **Local release** for manual testing: make release ENV=dev (or
   scripts/build-local-release.ps1) - builds the launcher, builds the
   runtime, seals dist\dev\darner-patched.flx, stamps the lane on the
   keychain manifest. The user tests the EXE from dist\<ENV>\ before
   anything is pushed.
3. **The runtime subrepo**: untime/darner is a git subrepo (branch
   itlixo = the dev tree; main = the blob base). Every session MUST
   commit the subrepo tree before building a release - the blob-seal reads
   untime/darner/target/release/darner.exe.
4. **CI prod release**: pushing a * tag runs .github/workflows/release.yml
   (Windows runner, FITLIXO_ENV=prod): clean-room + workspace tests ->
   launcher build -> keychain rotation -> blob extraction + full
   patch-stack application -> runtime build -> seal -> GitHub release.
   The patch stack (patches/*.patch, pinned by count in
   EMBEDDED_PATCHES) must be regenerated (make patch-gen) whenever the
   runtime tree moved, or the CI runtime artifact drifts silently - never
   tag without it.
5. **Lanes**: dev/staging carry the .local cert variants; the prod lane
   refuses local builds. The lane is data on the artifact
   (KeyChainManifest.channel), stamped by --rotate-keychain.
6. **Manual pre-releases** for external testers may attach the locally
   built dist\<ENV>\ artifacts as a pre-release, with the note that the
   CI prod lane catches up at the next tag.
