$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path

$BannedPattern = "(?i)(mandy|grand\s*theft|\bgta\b|leonida|fitalabs|vice\s*city|game_scarlett_master|7952987a|scarlett-retail)"

Write-Host "[*] Running Clean-Room Audit on tracked files..." -ForegroundColor Cyan
$Tracked = git -C $RepoRoot ls-files
$Hits = @()
foreach ($Rel in $Tracked) {
    if ($Rel -eq "tests/Test-CleanRoom.ps1") { continue }
    if ($Rel -match '\.(bin|flx|png|ico|cer|exe|dll)$') { continue }
    $Full = Join-Path $RepoRoot $Rel
    if (Test-Path $Full -PathType Leaf) {
        $Matches = Select-String -Path $Full -Pattern $BannedPattern -AllMatches -ErrorAction SilentlyContinue
        if ($Matches) {
            foreach ($m in $Matches) {
                $Hits += "${Rel}:$($m.LineNumber): $($m.Line.Trim())"
            }
        }
    }
}

if ($Hits.Count -gt 0) {
    Write-Host "[-] CLEAN-ROOM VIOLATIONS FOUND:" -ForegroundColor Red
    $Hits | ForEach-Object { Write-Host "  $_" -ForegroundColor Red }
    exit 1
}

Write-Host "[+] Clean-Room Audit PASSED (0 violations across $($Tracked.Count) tracked files)" -ForegroundColor Green
