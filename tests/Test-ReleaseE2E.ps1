$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$Exe = Join-Path $RepoRoot "target\release\fitlixo-studio.exe"

if (-not (Test-Path $Exe)) {
    throw "Release binary not found at $Exe"
}

$Ver = & $Exe --version
if ($LASTEXITCODE -ne 0 -or $Ver -notmatch "fitlixo-studio") {
    throw "--version check failed: $Ver"
}
Write-Host "[+] Binary --version OK: $Ver" -ForegroundColor Green

& (Join-Path $RepoRoot "scripts\pki\Verify-FitLixoTrust.ps1") -Files @($Exe)
if ($LASTEXITCODE -ne 0) {
    throw "Verify-FitLixoTrust failed with exit code $LASTEXITCODE"
}
Write-Host "[+] Test-ReleaseE2E.ps1 PASSED" -ForegroundColor Green
