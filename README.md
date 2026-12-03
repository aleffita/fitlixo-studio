<div align="center">

# FITLIXO STUDIO

**Synthwave GPUI Desktop Launcher, Auto-Updater & Cross-Platform CLI (`fitlixo`) for Xbox Series X|S PC Runtimes**

[![CI](https://github.com/aleffita/fitlixo-studio/actions/workflows/ci.yml/badge.svg)](https://github.com/aleffita/fitlixo-studio/actions/workflows/ci.yml)
[![Release](https://github.com/aleffita/fitlixo-studio/actions/workflows/release.yml/badge.svg)](https://github.com/aleffita/fitlixo-studio/actions/workflows/release.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-ff2a85.svg)](LICENSE)
[![Signed: fitlixo PKI](https://img.shields.io/badge/Signed-fitlixo%20PKI-00e5ff.svg)](docs/SIGNING.md)

</div>

---

> **Clean-Room Notice:** This repository contains **zero** game files, **zero** proprietary SDK binaries, and **zero** third-party runtime code. You must supply your own legally dumped Xbox Series X|S package (`MicrosoftGame.config` + `.exe` + sibling `.dll`s).

## Quick Install (Windows PowerShell, Direct .exe, or WinGet)

Run the integrated repository bootstrapper in PowerShell (auto-downloads & verifies the signed release artifacts + registers `fitlixo` / `fitlixo-gui` in `PATH`):

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://raw.githubusercontent.com/aleffita/fitlixo-studio/main/scripts/fitlixo-studio.ps1 | iex"
```

Or install directly from [GitHub Releases](https://github.com/aleffita/fitlixo-studio/releases/latest) (`fitlixo-studio.exe`) or WinGet (`winget install fitlixo.FitLixoStudio` / release `fitlixo-studio-winget-manifests.zip`).

After setup, `fitlixo` is available globally in any terminal (`fitlixo`, `fitlixo-gui`, `fitlixo status`, `fitlixo play`).

## Why FitLixo Studio?

| Feature | What It Does |
|---|---|
| **Zero-External-Vendor Vaults** | Encrypted self-contained source vaults (`assets/darner_source.flx`, `assets/xmem_source.flx`) + Boot Chain of Trust (`certs/keychain.json`) eliminating external upstream drift. |
| **Typed IPC Telemetry Hooks** | Direct loopback NDJSON hooks (`FITLIXO_TELEMETRY_ADDR`) for live shader translation, pipeline warming, and runtime session state — zero CLI stdout scraping. |
| **9-Page F1 Config Studio** | Visual editor for all 9 Darner F1 settings pages, 6 presets (`UltraPerformance`..`Max`), and `bindings.ini` — synced live to `darner-settings.txt`. |
| **Clean-Room `--overlay` HUD** | Lightweight, transparent always-on-top GPUI Companion HUD with live GPU/CUDA telemetry & quick toggles. |
| **Lyapunov & CUDA UVA Doctor** | Probes `nvcuda.dll` / `nvidia-smi` Compute Capability, Windows Commit headroom, DXCache 4 GB limit, and computes safe `DARNER_PIPELINE_WORKERS` + `KEEP_FREE`. |
| **O(1) Smart Boot Lock** | Certifies `prep-manifest.json` via `ROBDD` + `EngramFingerprint` so unchanged builds skip redundant 20-minute shader precompiles. |
| **fitlixo Self-Signed PKI** | Every release is Authenticode-signed and verified against `SHA256SUMS.txt` and `certs/fitlixo-master.json`. |

## Architecture

```mermaid
flowchart LR
    GUI["fitlixo-studio (GPUI 0.2.2 + --overlay)"] --> CORE["fitlixo-core (Hexagonal, #!forbid unsafe)"]
    PS["fitlixo-studio.ps1 (PowerShell)"] --> LOCK["~/.fitlixo/fitlixo.lock.json v2"]
    SH["fitlixo-studio.sh (Bash)"] --> LOCK
    CORE --> LOCK
    CORE --> F1["darner-settings.txt + bindings.ini"]
    CORE --> RT["Darner / XMem / SourceLayer"]
```

## 4-Tier Testing Pyramid

- **Tier 1 (Unit & Algebraic)**: Lyapunov stability, ROBDD algebraic laws, 3-prime Engram, O(1) `PrepManifest`, QR matrix, F1 presets (`cargo test -p fitlixo-core --lib`).
- **Tier 2 (Contract Integration)**: Real temporary bare Git repos (fetch/rebase/conflict-abort), saves backup/migration, `SHA256SUMS.txt` tamper rejection (`cargo test --test integration_contracts`).
- **Tier 3 (CLI E2E)**: PowerShell (`tests/Test-PsCli.ps1`) and Bash (`tests/test_bash_cli.sh`) in isolated `FITLIXO_HOME`.
- **Tier 4 (Binary, PKI & Clean-Room)**: `tests/Test-ReleaseE2E.ps1`, `tests/Test-CleanRoom.ps1`, and `winget validate`.

---

## Community Support (Optional, Zero Gates)

FitLixo Studio is 100% free, open-source, and has **zero** paywalls or gates. If it saved you hours of setup and troubleshooting, you can optionally support development via LivePix:

<p align="center">
  <a href="https://livepix.gg/aleffita">
    <img src="assets/livepix-qr.svg" alt="LivePix @aleffita" width="160" />
  </a>
  <br />
  <a href="https://livepix.gg/aleffita"><strong>https://livepix.gg/aleffita</strong></a>
</p>
