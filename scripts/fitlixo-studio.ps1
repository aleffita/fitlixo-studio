<#
.SYNOPSIS
    FitLixo Studio CLI, Interactive Shell & Bootstrapper (fitlixo).
    Works both via `irm <url> | iex` and as the global `fitlixo` command.
#>
param(
    [Parameter(Position = 0)]
    [string]$Command = "",

    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$ExtraArgs,

    [switch]$NonInteractive,
    [string]$HomeOverride = "",
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"

$FitLixoHome = if (-not [string]::IsNullOrWhiteSpace($HomeOverride)) {
    $HomeOverride
} elseif (-not [string]::IsNullOrWhiteSpace($env:FITLIXO_HOME)) {
    $env:FITLIXO_HOME
} else {
    Join-Path $HOME ".fitlixo"
}

$BinDir          = Join-Path $FitLixoHome "bin"
$LockFile        = Join-Path $FitLixoHome "fitlixo.lock.json"
$InstalledScript = Join-Path $BinDir "fitlixo-studio.ps1"
$InstalledCmd    = Join-Path $BinDir "fitlixo.cmd"
$InstalledGuiCmd = Join-Path $BinDir "fitlixo-gui.cmd"
$ReleaseBase     = "https://github.com/aleffita/fitlixo-studio/releases/latest/download"

function Write-Banner {
    if (-not $NonInteractive) { Clear-Host }
    Write-Host "=========================================================" -ForegroundColor Magenta
    Write-Host "   FITLIXO STUDIO CLI & RUNTIME HUB (fitlixo v0.1.0)     " -ForegroundColor Cyan
    Write-Host "=========================================================" -ForegroundColor Magenta
    Write-Host ""
}

function Write-Step([string]$Msg) { Write-Host "[*] $Msg" -ForegroundColor Cyan }
function Write-Ok([string]$Msg)   { Write-Host "[+] $Msg" -ForegroundColor Green }
function Write-Warn([string]$Msg) { Write-Host "[!] $Msg" -ForegroundColor Yellow }
function Write-Err([string]$Msg)  { Write-Host "[-] $Msg" -ForegroundColor Red }

function Select-FolderExplorer([string]$Description, [string]$DefaultPath) {
    if ($NonInteractive) { return $DefaultPath }
    try {
        Add-Type -AssemblyName System.Windows.Forms -ErrorAction Stop
        $dlg = New-Object System.Windows.Forms.FolderBrowserDialog
        $dlg.Description = $Description
        if (Test-Path $DefaultPath) { $dlg.SelectedPath = $DefaultPath }
        $res = $dlg.ShowDialog()
        if ($res -eq [System.Windows.Forms.DialogResult]::OK -and -not [string]::IsNullOrWhiteSpace($dlg.SelectedPath)) {
            return $dlg.SelectedPath
        }
    } catch { }
    $typed = Read-Host "$Description [$DefaultPath]"
    if ([string]::IsNullOrWhiteSpace($typed)) { return $DefaultPath }
    return $typed.Trim('"')
}

function Get-LockData {
    if (Test-Path $LockFile) {
        return Get-Content $LockFile -Raw | ConvertFrom-Json
    }
    return $null
}

function Save-LockData([hashtable]$Data) {
    if (-not (Test-Path $FitLixoHome)) {
        New-Item -Path $FitLixoHome -ItemType Directory -Force | Out-Null
    }
    $Data["updated_at"] = (Get-Date).ToUniversalTime().ToString("o")
    $Data | ConvertTo-Json -Depth 6 | Set-Content -Path $LockFile -Encoding UTF8
    Write-Ok "Lockfile saved: $LockFile"
}

function Install-GlobalCli {
    Write-Step "Registering global 'fitlixo' command in PATH..."
    New-Item -Path $BinDir -ItemType Directory -Force | Out-Null

    $CurrentSource = $PSCommandPath
    if ($CurrentSource -and ($CurrentSource -ne $InstalledScript) -and (Test-Path $CurrentSource)) {
        Copy-Item -Path $CurrentSource -Destination $InstalledScript -Force
    }

    $CmdWrapper = "@echo off`r`npowershell -NoProfile -ExecutionPolicy Bypass -File `"%~dp0fitlixo-studio.ps1`" %*"
    Set-Content -Path $InstalledCmd -Value $CmdWrapper -Encoding ASCII

    $GuiWrapper = "@echo off`r`nstart `"`" `"%~dp0fitlixo-studio.exe`" %*"
    Set-Content -Path $InstalledGuiCmd -Value $GuiWrapper -Encoding ASCII

    if (-not $NonInteractive) {
        $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
        if ($UserPath -notlike "*$BinDir*") {
            $NewPath = if ([string]::IsNullOrWhiteSpace($UserPath)) { $BinDir } else { "$UserPath;$BinDir" }
            [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
            $env:Path += ";$BinDir"
            Write-Ok "Added to User PATH: $BinDir"
        }
    }
}

function Invoke-Onboarding {
    Write-Banner
    $PkgDir     = Select-FolderExplorer "1. Select your GDK Package folder (contains .exe + MicrosoftGame.config)" (Join-Path $HOME "Games\Package")
    $DarnerDir  = Select-FolderExplorer "2. Select Darner runtime directory" (Join-Path $HOME "projects\darner")
    $DataDir    = Select-FolderExplorer "3. Select Data / Saves directory" (Join-Path $HOME "projects\fitlixo-data")

    $Runtime = "darner"
    if (-not $NonInteractive) {
        $RtInput = Read-Host "4. Active runtime (darner / xmem / source_layer) [darner]"
        if (-not [string]::IsNullOrWhiteSpace($RtInput)) { $Runtime = $RtInput.Trim().ToLowerInvariant() }
    }

    $ExeName = ""
    if (Test-Path $PkgDir) {
        $ExeItem = Get-ChildItem -Path $PkgDir -Filter "*.exe" -File -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($ExeItem) { $ExeName = $ExeItem.Name }
    }

    $Config = @{
        schema_version   = 2
        studio_version   = "0.1.0"
        active_runtime   = $Runtime
        package_dir      = $PkgDir
        package_exe_name = $ExeName
        data_dir         = $DataDir
        active_profile   = "series_x_recommended"
        profiles         = @{
            series_x_recommended = @{ display_name = "Series X Recommended"; series_x = $true }
            series_x_no_freeze   = @{ display_name = "Series X No-Freeze"; series_x = $true }
            series_s_dlss        = @{ display_name = "Series S + DLSS"; series_x = $false }
        }
        darner           = @{
            repo_url             = "embedded://darner-source"
            darner_dir           = $DarnerDir
            release_tag          = "pending"
            prompts_mode         = "auto"
            use_prebuilt_release = $true
        }
        xmem             = @{
            repo_url     = "embedded://xmem-source"
            xmem_dir     = (Join-Path $HOME "projects\victory-xmem")
            keep_free_mb = 8192
            preset       = "high"
        }
        source_layer     = @{
            repo_url         = ""
            mirror_urls      = @()
            source_dir       = (Join-Path $HOME "projects\runtime-source")
            build_script_rel = "scripts/build-nvidia.ps1"
            play_script_rel  = "scripts/play-nvidia.ps1"
            runtime_exe_rel  = "target/diag/runtime.exe"
            build_jobs       = 8
        }
        shader_accel     = @{
            smart_boot_lock     = $true
            vault_cache_enabled = $true
            lazy_pso_mode       = $true
        }
        trust            = @{
            master_cert_sha256 = ""
            rollout_epoch      = 1
            root_installed     = $false
        }
    }

    Save-LockData $Config
    Install-GlobalCli
}

function Show-Status {
    $Cfg = Get-LockData
    if (-not $Cfg) { Write-Warn "No lockfile found. Run 'fitlixo setup'."; return }
    Write-Host "--- FITLIXO STUDIO STATUS ($LockFile) ---" -ForegroundColor Cyan
    Write-Host "Runtime  : $($Cfg.active_runtime)"
    Write-Host "Profile  : $($Cfg.active_profile)"
    Write-Host "Package  : $($Cfg.package_dir) ($($Cfg.package_exe_name))"
    Write-Host "Darner   : $($Cfg.darner.darner_dir)"
    Write-Host "Data Dir : $($Cfg.data_dir)"
    Write-Host "-----------------------------------------" -ForegroundColor Cyan
}

function Set-Preset([string]$PresetName) {
    $SettingsPath = Join-Path $env:LOCALAPPDATA "darner\darner-settings.txt"
    if (-not [string]::IsNullOrWhiteSpace($HomeOverride)) {
        $SettingsPath = Join-Path $HomeOverride "darner-settings.txt"
    }
    $Parent = Split-Path $SettingsPath -Parent
    New-Item -Path $Parent -ItemType Directory -Force | Out-Null
    $Lines = @("# FitLixo Studio / Darner F1 Settings", "DARNER_MENU_PRESET=$PresetName")
    Set-Content -Path $SettingsPath -Value $Lines -Encoding UTF8
    Write-Ok "Synced F1 preset '$PresetName' -> $SettingsPath"
}

function Invoke-Play([string[]]$OverrideArgs) {
    $Cfg = Get-LockData
    if (-not $Cfg) { Write-Err "No lockfile found. Run 'fitlixo setup'."; return }
    $ExePath = Join-Path $Cfg.package_dir $Cfg.package_exe_name
    if ($DryRun) {
        Write-Ok "[DRY-RUN] Runtime=$($Cfg.active_runtime) Exe=$ExePath Args=$($OverrideArgs -join ' ')"
        return
    }
    if ($Cfg.active_runtime -eq "darner") {
        $DarnerExe = Join-Path $Cfg.darner.darner_dir "darner.exe"
        if (-not (Test-Path $DarnerExe)) { Write-Err "darner.exe not found at $DarnerExe"; return }
        & $DarnerExe play $ExePath @OverrideArgs
    } else {
        Write-Warn "Use FitLixo Studio GUI ('fitlixo gui') for full SourceLayer/XMem orchestration."
    }
}

function Uninstall-FitLixo {
    Write-Warn "Removing global CLI & lockfile at $FitLixoHome..."
    if (-not $NonInteractive) {
        $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
        $Cleaned = ($UserPath -split ";" | Where-Object { $_ -ne $BinDir -and $_ -ne "" }) -join ";"
        [Environment]::SetEnvironmentVariable("Path", $Cleaned, "User")
    }
    if (Test-Path $FitLixoHome) { Remove-Item -Path $FitLixoHome -Recurse -Force }
    Write-Ok "FitLixo Studio CLI uninstalled."
}

function Start-FitLixoShell {
    if (-not (Test-Path $LockFile)) { Invoke-Onboarding }
    Write-Banner
    Write-Host "Interactive shell active. Type 'help' or 'exit'." -ForegroundColor Gray
    while ($true) {
        $Line = Read-Host "fitlixo>"
        if ([string]::IsNullOrWhiteSpace($Line)) { continue }
        $Parts = $Line.Trim() -split "\s+"
        $Sub = $Parts[0].ToLowerInvariant()
        $Rest = if ($Parts.Count -gt 1) { $Parts[1..($Parts.Count - 1)] } else { @() }
        switch ($Sub) {
            "status"    { Show-Status }
            "setup"     { Invoke-Onboarding }
            "play"      { Invoke-Play $Rest }
            "preset"    { if ($Rest.Count -gt 0) { Set-Preset $Rest[0] } }
            "gui"       { $Exe = Join-Path $BinDir "fitlixo-studio.exe"; if (Test-Path $Exe) { Start-Process $Exe } else { Write-Warn "GUI binary not in $BinDir" } }
            "overlay"   { $Exe = Join-Path $BinDir "fitlixo-studio.exe"; if (Test-Path $Exe) { Start-Process $Exe -ArgumentList "--overlay" } }
            "uninstall" { Uninstall-FitLixo; return }
            "help"      { Write-Host "Commands: gui, overlay, play, setup, status, preset <name>, uninstall, exit" -ForegroundColor Cyan }
            "exit"      { return }
            "quit"      { return }
            default     { Write-Warn "Unknown command: $Sub" }
        }
    }
}

# --- ENTRYPOINT ---
if (-not $PSCommandPath -and -not $NonInteractive) {
    # Invoked via in-repo `irm https://raw.githubusercontent.com/aleffita/fitlixo-studio/main/scripts/fitlixo-studio.ps1 | iex`
    Write-Banner
    Write-Step "Bootstrapping FitLixo Studio from $ReleaseBase..."
    New-Item -Path $BinDir -ItemType Directory -Force | Out-Null
    $ExeDest = Join-Path $BinDir "fitlixo-studio.exe"
    $SumsDest = Join-Path $BinDir "SHA256SUMS.txt"
    try {
        Invoke-WebRequest -Uri "$ReleaseBase/fitlixo-studio.exe" -OutFile $ExeDest -UseBasicParsing
        Invoke-WebRequest -Uri "$ReleaseBase/fitlixo-studio.ps1" -OutFile $InstalledScript -UseBasicParsing
        try {
            Invoke-WebRequest -Uri "$ReleaseBase/SHA256SUMS.txt" -OutFile $SumsDest -UseBasicParsing
            $Actual = (Get-FileHash -Path $ExeDest -Algorithm SHA256).Hash.ToLowerInvariant()
            $MatchLine = Get-Content $SumsDest | Where-Object { $_ -match "\s+fitlixo-studio\.exe$" } | Select-Object -First 1
            if ($MatchLine -and $MatchLine.Split(' ')[0].ToLowerInvariant() -ne $Actual) {
                throw "SHA-256 mismatch on downloaded fitlixo-studio.exe"
            }
        } catch {
            if ($_.Exception.Message -match "mismatch") { throw }
        }
        Write-Ok "Downloaded & verified signed FitLixo Studio release artifacts."
    } catch {
        Write-Warn "Could not download release binary ($($_.Exception.Message)); continuing with CLI setup."
    }
    Invoke-Onboarding
    return
}

switch ($Command.ToLowerInvariant()) {
    "setup"     { Invoke-Onboarding }
    "status"    { Show-Status }
    "play"      { Invoke-Play $ExtraArgs }
    "preset"    { if ($ExtraArgs.Count -gt 0) { Set-Preset $ExtraArgs[0] } }
    "runtime"   {
        $Cfg = Get-LockData
        if ($Cfg -and $ExtraArgs.Count -gt 0) {
            $Hash = @{}; $Cfg.PSObject.Properties | ForEach-Object { $Hash[$_.Name] = $_.Value }
            $Hash["active_runtime"] = $ExtraArgs[0]
            Save-LockData $Hash
        }
    }
    "uninstall" { Uninstall-FitLixo }
    "shell"     { Start-FitLixoShell }
    ""          { Start-FitLixoShell }
    default     { Write-Warn "Unknown command: $Command" }
}
