# FitLixo Studio Architecture

FitLixo Studio follows **Hexagonal Architecture (Ports & Adapters)** with `#![forbid(unsafe_code)]` in `fitlixo-core`:
- `domain/`: Pure models (`FitLixoLockfile`, `LaunchProfile`, `F1Settings`, `KeyBindings`, `LyapunovMemoryController`, `Robdd`, `PrepManifest`, `qr`).
- `ports.rs` & `adapters.rs`: `CommandExecutor` trait and `OsCommandExecutor` implementation.
- `services/`: `package_validator`, `cuda_uma`, `git_service`, `darner_service`, `rig_doctor`, `saves_manager`, `updater_service`.
- `fitlixo-studio`: GPUI 0.2.2 Synthwave desktop app + `--overlay` Companion HUD.
