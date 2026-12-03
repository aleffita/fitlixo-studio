# The local release build: mirrors .github/workflows/release.yml
# deterministically — the SAME steps the CI runs, locally, so the user
# tests the SAME artifact the pipeline produces. The launcher NEVER
# compiles the Darner: this script does, using the launcher's CLI
# commands (--extract-blob, --seal-blob, --wrap-blob-layer) exactly as
# the CI does. One command, one output, bit-identical to the CI release.

param(
    [string]$CudaGpus = ""  # the optional CUDA device list (e.g. "0,1")
)

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
if (-not $root) { $root = Get-Location }
Push-Location $root

Write-Host "=== fitlixo-studio local release build ===" -ForegroundColor Cyan

# Step 0: verify
Write-Host "[0/6] Clean-room & test verification..." -ForegroundColor Yellow
& tests\Test-CleanRoom.ps1
cargo test --workspace
if ($LASTEXITCODE -ne 0) { throw "tests failed" }

# Step 1: build the launcher
Write-Host "[1/6] Building fitlixo-studio.exe (release)..." -ForegroundColor Yellow
cargo build --release -p fitlixo-studio
if ($LASTEXITCODE -ne 0) { throw "launcher build failed" }

# Step 2: verify the boot keychain
Write-Host "[2/6] Verifying boot keychain..." -ForegroundColor Yellow
& target\release\fitlixo-studio.exe --verify-keychain certs\fitlixo-master.json certs\keychain.json
if ($LASTEXITCODE -ne 0) { throw "keychain verify failed" }

# Step 3: rotate the keychain
Write-Host "[3/6] Rotating boot keychain..." -ForegroundColor Yellow
$verTag = "local-$(Get-Date -Format 'yyyyMMdd-HHmmss')"
& target\release\fitlixo-studio.exe --rotate-keychain $verTag certs\fitlixo-master.json certs\keychain.json
if ($LASTEXITCODE -ne 0) { throw "keychain rotate failed" }

# Step 4: build the patched Darner runtime (the same steps as the CI)
Write-Host "[4/6] Building the patched Darner runtime..." -ForegroundColor Yellow
$work = Join-Path $env:TEMP "fitlixo-darner-patched-build"
if (Test-Path $work) { Remove-Item -Recurse -Force $work }
& target\release\fitlixo-studio.exe --extract-blob assets\darner_source.flx $work
if ($LASTEXITCODE -ne 0) { throw "source blob extract failed" }
git -C $work init -q
Get-ChildItem patches -Filter *.patch | Sort-Object Name | ForEach-Object {
    Write-Host "  applying patch: $($_.Name)" -ForegroundColor Gray
    git -C $work apply --index $_.FullName
    if ($LASTEXITCODE -ne 0) { throw "patch apply failed: $($_.Name)" }
}
Write-Host "  building patched darner.exe..." -ForegroundColor Gray
cargo build --manifest-path (Join-Path $work "Cargo.toml") --release -p darner
if ($LASTEXITCODE -ne 0) { throw "darner build failed" }

# Step 5: seal the patched runtime artifact
Write-Host "[5/6] Sealing the patched runtime artifact..." -ForegroundColor Yellow
New-Item -Path dist -ItemType Directory -Force | Out-Null
& target\release\fitlixo-studio.exe --seal-blob (Join-Path $work "target\release\darner.exe") dist\darner-patched.flx
if ($LASTEXITCODE -ne 0) { throw "seal failed" }
& target\release\fitlixo-studio.exe --wrap-blob-layer dist\darner-patched.flx certs\fitlixo-master.json certs\keychain.json
if ($LASTEXITCODE -ne 0) { throw "wrap failed" }

# Step 6: stage the release
Write-Host "[6/6] Staging the release..." -ForegroundColor Yellow
Copy-Item target\release\fitlixo-studio.exe dist\fitlixo-studio.exe
Copy-Item scripts\fitlixo-studio.ps1 dist\fitlixo-studio.ps1
Copy-Item certs\fitlixo-root.cer dist\fitlixo-root.cer -ErrorAction SilentlyContinue
Copy-Item certs\fitlixo-master.json dist\fitlixo-master.json -ErrorAction SilentlyContinue
Copy-Item certs\keychain.json dist\keychain.json -ErrorAction SilentlyContinue

Write-Host ""
Write-Host "=== LOCAL RELEASE READY ===" -ForegroundColor Green
Write-Host "dist\fitlixo-studio.exe    — the launcher"
Write-Host "dist\darner-patched.flx    — the patched runtime (encrypted, keychain-wrapped)"
Write-Host ""
Write-Host "The launcher uses the encrypted artifact via darner_service.rs (the"
Write-Host "download & decrypt path). The wizard Step 5 deploys it to bin_dir."
Write-Host "The retro-norma O(1) boot lock activates on the next darner start."
Write-Host ""

Pop-Location
