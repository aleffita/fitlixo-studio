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

$Ps1 = Join-Path $RepoRoot "scripts\fitlixo-studio.ps1"
& (Join-Path $RepoRoot "scripts\pki\Verify-FitLixoTrust.ps1") -Files @($Exe, $Ps1)
Write-Host "[+] Test-ReleaseE2E.ps1 PASSED" -ForegroundColor Green
