# 4-Tier FAANG Testing Pyramid

| Tier | Scope | Location |
|---|---|---|
| Tier 1 | Unit & Algebraic Invariants (Lyapunov, ROBDD, Engram, QR, F1) | `crates/fitlixo-core/src/**` |
| Tier 2 | Contract & Adapter Integration (Bare Git, Saves, SHA256SUMS) | `crates/fitlixo-core/tests/integration_contracts.rs` |
| Tier 3 | Cross-Platform CLI E2E (PowerShell + Bash in isolated `FITLIXO_HOME`) | `tests/Test-PsCli.ps1`, `tests/test_bash_cli.sh` |
| Tier 4 | Binary, PKI, Clean-Room & WinGet Gate | `tests/Test-ReleaseE2E.ps1`, `tests/Test-CleanRoom.ps1` |
