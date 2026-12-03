# Changelog

All notable changes to `fitlixo-studio` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-12-03

### Added
- **FitLixo Studio (`fitlixo-studio.exe`)**: Synthwave GPUI desktop launcher with Dual-Runtime hub (`Darner` + `SourceLayer`), 9-page F1 Settings & Key Bindings Studio, clean-room `--overlay` Companion HUD, native Windows Explorer picker, Rig Doctor, and optional non-gating LivePix community QR.
- **Hexagonal Core Engine (`fitlixo-core`)**: `#![forbid(unsafe_code)]`, `~/.fitlixo/fitlixo.lock.json` v2, Lyapunov Memory Controller, ROBDD canonical hashing, 3-prime Delayed-GRH Engram fingerprinting, O(1) Smart Boot Certification Lock (`prep-manifest.json`), and `fitlixo` PKI verifier.
- **Cross-Platform CLIs (`fitlixo-studio.ps1`, `fitlixo-studio.sh`)**: `irm | iex` bootstrapper, global `fitlixo` PATH shim, interactive `fitlixo>` REPL, and Explorer folder picker.
- **fitlixo Self-Signed PKI**: 2-tier Root CA + Code Signing leaf with `certs/fitlixo-root.cer` and `certs/fitlixo-master.json`.
- **Corporate CI/CD & WinGet**: 4-tier testing pyramid in GitHub Actions, signed release pipeline, and WinGet 1.6 manifests (`fitlixo.FitLixoStudio`).
