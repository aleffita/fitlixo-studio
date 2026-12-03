$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$ScriptPath = Join-Path $RepoRoot "scripts\fitlixo-studio.ps1"

# 1. PowerShell AST syntax check
$Errors = $null
$null = [System.Management.Automation.Language.Parser]::ParseFile($ScriptPath, [ref]$null, [ref]$Errors)
if ($Errors.Count -gt 0) {
    throw "PowerShell syntax errors in ${ScriptPath}: $($Errors | Out-String)"
}
Write-Host "[+] PowerShell AST parse OK" -ForegroundColor Green

# 2. Isolated FITLIXO_HOME integration test
$TempHome = Join-Path ([System.IO.Path]::GetTempPath()) "fitlixo-ps-test-$PID"
if (Test-Path $TempHome) { Remove-Item -Path $TempHome -Recurse -Force }

try {
    & $ScriptPath -Command setup -NonInteractive -HomeOverride $TempHome
    $Lock = Join-Path $TempHome "fitlixo.lock.json"
    if (-not (Test-Path $Lock)) { throw "Lockfile not created" }
    $Json = Get-Content $Lock -Raw | ConvertFrom-Json
    if ($Json.schema_version -ne 2) { throw "Unexpected schema_version: $($Json.schema_version)" }

    & $ScriptPath -Command status -NonInteractive -HomeOverride $TempHome | Out-Null
    & $ScriptPath -Command runtime -ExtraArgs @("xmem") -NonInteractive -HomeOverride $TempHome
    $Json2 = Get-Content $Lock -Raw | ConvertFrom-Json
    if ($Json2.active_runtime -ne "xmem") { throw "Runtime switch failed" }

    & $ScriptPath -Command preset -ExtraArgs @("high") -NonInteractive -HomeOverride $TempHome
    if (-not (Test-Path (Join-Path $TempHome "darner-settings.txt"))) { throw "Preset sync failed" }

    & $ScriptPath -Command play -DryRun -NonInteractive -HomeOverride $TempHome | Out-Null
    & $ScriptPath -Command uninstall -NonInteractive -HomeOverride $TempHome
    if (Test-Path $TempHome) { throw "Uninstall did not clean up $TempHome" }

    Write-Host "[+] Test-PsCli.ps1 PASSED" -ForegroundColor Green
} finally {
    if (Test-Path $TempHome) { Remove-Item -Path $TempHome -Recurse -Force -ErrorAction SilentlyContinue }
}
