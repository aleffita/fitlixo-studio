# Extracts ONE file's diff section from a patch into a mini-patch and applies it.
param([string]$Patch, [string]$Fragment, [string]$Worktree, [string]$Strip = '-p1')
$ErrorActionPreference = 'Stop'
$lines = [System.IO.File]::ReadAllLines($Patch)
$start = -1; $end = $lines.Count
for ($i = 0; $i -lt $lines.Count; $i++) {
    if ($lines[$i] -match '^diff --git (\S+) (\S+)$') {
        $srcPath = $Matches[1]; $dstPath = $Matches[2]
        if ($srcPath -like "*$Fragment*" -and $dstPath -like "*$Fragment*") {
            $start = $i
            for ($j = $i + 1; $j -lt $lines.Count; $j++) {
                if ($lines[$j] -match '^diff --git ') { $end = $j; break }
            }
            break
        }
    }
}
if ($start -lt 0) { throw "fragment '$Fragment' not found in $Patch" }
$mini = Join-Path $env:TEMP 'file-diff.patch'
$lines[$start..($end - 1)] | Set-Content -LiteralPath $mini -Encoding utf8
git -C $Worktree apply --reject --ignore-whitespace $Strip $mini 2>&1 | Out-String | Write-Host
Write-Host "exit=$LASTEXITCODE"
exit $LASTEXITCODE
