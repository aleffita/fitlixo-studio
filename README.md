<div align="center">

# FITLIXO STUDIO

**GPU-Accelerated Desktop Launcher, Configuration Studio & CLI (`fitlixo`) for Direct3D 12 PC Runtime Execution**

[![CI](https://github.com/aleffita/fitlixo-studio/actions/workflows/ci.yml/badge.svg)](https://github.com/aleffita/fitlixo-studio/actions/workflows/ci.yml)
[![Release](https://github.com/aleffita/fitlixo-studio/actions/workflows/release.yml/badge.svg)](https://github.com/aleffita/fitlixo-studio/actions/workflows/release.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-ff2a85.svg)](LICENSE)
[![Signed: fitlixo PKI](https://img.shields.io/badge/Signed-fitlixo%20PKI-00e5ff.svg)](docs/SIGNING.md)

</div>

---

> **Package Requirement:** FitLixo Studio includes no third-party application binaries or proprietary runtime assets. Point the setup wizard to your own valid local package folder (`MicrosoftGame.config` + `.exe` + runtime libraries).

## Quick Install (Windows PowerShell, Release `.exe`, or WinGet)

Run the integrated repository installer in PowerShell (downloads and verifies signed release binaries against `SHA256SUMS.txt` and registers `fitlixo` / `fitlixo-gui` in `PATH`):

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://raw.githubusercontent.com/aleffita/fitlixo-studio/main/scripts/fitlixo-studio.ps1 | iex"
```

You can also download `fitlixo-studio.exe` directly from [GitHub Releases](https://github.com/aleffita/fitlixo-studio/releases/latest) or install with WinGet using the published manifest package (`fitlixo-studio-winget-manifests.zip` / `winget install fitlixo.FitLixoStudio`).

After setup, `fitlixo` is available globally in any terminal (`fitlixo`, `fitlixo-gui`, `fitlixo status`, `fitlixo play`).


## The GPU Co-Processor Pipeline (v0.9 and on)

The runtime ships with a CUDA co-processor megakernel (eib_kernels.cu, opcode-dispatched) that moves the title's pre-processing off the CPU and off the game's hot path:

- **Shader norma**: Engram fingerprints hashed on the device in batches (256 records / 4 MiB), folded into one Mersenne P61 scalar - the O(1) boot contract for the title's shader corpus.
- **The translator itself** (GFX10 -> DXIL, no DXC): parallel producer/consumer precompile, with the pure-device translation pipeline specified in the runtime's `docs/gpu-translation.md` (per-instruction decode, last-occurrence SSA scan, pointer-jumping structure, size-scan + scatter bitcode serialization).
- **BCPack BC1-BC7 decode** DirectStorage -> CUDA -> DMA straight into title memory (zero host bounce).
- **BVH work**: cage-deform bake for animated geometry (the static BLAS stays shared; the ray is transformed, not the mesh), the two-stage indirect-draw scan, and the DXR 1.1 replacement of the title's 52-program software builder.
- **One GPU is enough**: with no second device named, the co-processor rides the game's own GPU in background slices; the hot path never waits. The determinism is proven by the device-parity unit tests, not re-checked at runtime.

## Release Pipeline

- **Local**: `make release ENV=dev|staging` (or `scripts/build-local-release.ps1`) - builds launcher + runtime, seals `darner-patched.flx`, stamps the channel on the keychain manifest, stages `dist\<ENV>\`.
- **CI**: pushing a `v*` tag triggers `.github/workflows/release.yml` (Windows runner, prod lane): clean-room tests -> workspace tests -> launcher build -> keychain rotation -> blob extraction + full patch-stack application -> runtime build -> seal -> release assets.
- **Lanes**: dev/staging carry the `.local` certificate variants; prod is the CI lane and refuses local builds.

## Core Capabilities

| Feature | What It Does |
|---|---|
| **Self-Contained Encrypted Vaults** | Bundles signed runtime archives and release updates (`certs/fitlixo-master.json` -> `certs/keychain.json`) with zero reliance on external upstream repositories. |
| **Live Telemetry IPC** | Connects directly to the running runtime over local loopback IPC (`FITLIXO_TELEMETRY_ADDR`) for shader progress and live state updates without brittle text scraping. |
| **Complete Configuration Studio** | Multi-page visual configurator (`720p`, `1080p`, `1080p→1440p`, `1440p`, `4K`, graphics presets, upscalers, frame generation, lighting, memory, HUD, controls, and tuning) with hover explanations and EN / PT-BR localization. |
| **Isolated Storage & Cache Routing** | Separates your package folder from your runtime binaries, SDKs, shader caches, and telemetry logs across any local SSD volume. |
| **Smart Shader Persistence** | Indexes container metadata locally and preserves compiled shaders across runtime updates so startup remains fast without redundant 30-minute recompiles. |
| **Release Signing & Key Rotation** | Signs executables and installer scripts via fitlixo PKI with forward envelope key rotation on every release. |

## Architecture

```mermaid
flowchart LR
    GUI["fitlixo-studio (Desktop UI & Quick HUD)"] --> CORE["fitlixo-core (Domain & Services)"]
    PS["scripts/fitlixo-studio.ps1"] --> LOCK["~/.fitlixo/fitlixo.lock.json v2"]
    SH["scripts/fitlixo-studio.sh"] --> LOCK
    CORE --> LOCK
    CORE --> F1["darner-settings.txt + bindings.ini"]
    CORE --> IPC["Loopback IPC <-> Integrated Runtime"]
```

## Verification Suite

- **Unit & Algebraic Contracts**: `cargo test -p fitlixo-core --lib`
- **Integration Contracts**: `cargo test --test integration_contracts`
- **CLI E2E**: `tests/Test-PsCli.ps1` and `tests/test_bash_cli.sh`
- **Package & Integrity Audit**: `tests/Test-CleanRoom.ps1` and `winget validate`

---

## Community Support (Optional, Zero Gates)

FitLixo Studio is free, open-source, and has zero paywalls or feature gates. If it helped simplify your setup:

<p align="center">
  <a href="https://livepix.gg/aleffita">
    <img src="assets/livepix-qr.svg" alt="LivePix @aleffita" width="160" />
  </a>
  <br />
  <a href="https://livepix.gg/aleffita"><strong>https://livepix.gg/aleffita</strong></a>
</p>
