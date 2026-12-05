# Bootstraps the toolchain the Makefile drives. Runs under Windows PowerShell
# 5.1 (always present), installs pwsh 7 when missing, then re-runs itself under
# pwsh for the toolchain report. Idempotent.
$ErrorActionPreference = 'Stop'

function Test-Pwsh7 {
    $cmd = Get-Command pwsh -ErrorAction SilentlyContinue
    if (-not $cmd) { return $null }
    $v = (& $cmd.Source -NoProfile -Command '$PSVersionTable.PSVersion.ToString()') 2>$null
    if ($v -and $v.StartsWith('7.')) { return $cmd.Source }
    return $null
}

$pwsh = Test-Pwsh7
if (-not $pwsh) {
    Write-Host '[*] pwsh 7 not found - installing (bundled dependency)...'
    $winget = Get-Command winget -ErrorAction SilentlyContinue
    $installed = $false
    if ($winget) {
        & $winget.Source install --id Microsoft.PowerShell -e --silent --accept-source-agreements --accept-package-agreements | Out-Null
        $installed = $LASTEXITCODE -eq 0
    }
    if (-not $installed) {
        # Fallback: the MSI from GitHub releases, installed silently.
        $msi = Join-Path $env:TEMP 'PowerShell-7-latest-win-x64.msi'
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        Invoke-WebRequest -Uri 'https://github.com/PowerShell/PowerShell/releases/latest/download/PowerShell-7.4.6-win-x64.msi' -OutFile $msi
        Start-Process msiexec -ArgumentList "/i `"$msi`" /qn ADD_EXPLORER_CONTEXT_MENU_OPENPOWERSHELL=0 ENABLE_PSREMOTING=0" -Wait
        Remove-Item $msi -Force -ErrorAction SilentlyContinue
    }
    $pwsh = Test-Pwsh7
    if (-not $pwsh) { throw 'pwsh 7 install failed; install Microsoft.PowerShell manually.' }
    Write-Host "[+] pwsh 7 installed: $pwsh"
}
else {
    Write-Host "[+] pwsh 7 present: $pwsh"
}

# From here on, run under pwsh 7 (the other make targets require it).
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
& $pwsh -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'doctor.ps1')
exit $LASTEXITCODE
