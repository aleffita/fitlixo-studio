# Contributing to FitLixo Studio

## GitFlow Branching Model
- `main`: Production-ready releases only. Tagged as `vX.Y.Z`.
- `develop`: Integration branch for upcoming releases.
- `feature/<name>`: New features branched from `develop`.

## Commit Convention
We follow [Conventional Commits](https://www.conventionalcommits.org/): `feat:`, `fix:`, `docs:`, `ci:`, `chore:`, `test:`.

## Local Verification (4-Tier Pyramid)
```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pwsh -NoProfile -ExecutionPolicy Bypass -File tests/Test-PsCli.ps1
bash tests/test_bash_cli.sh
pwsh -NoProfile -ExecutionPolicy Bypass -File tests/Test-CleanRoom.ps1
```
