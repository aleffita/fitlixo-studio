# Extracts every ADDED file (--- /dev/null) from the legacy patch stack and
# writes it at the real workspace path, normalizing the historical path
# prefixes (a/, b/, clean_0012_release2/, verify10/, p61-shadow/).
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$patches = Join-Path $repo 'patches'
$outRoot = Join-Path $repo 'target\runtime\extracted'
if (Test-Path $outRoot) { Remove-Item -Recurse -Force $outRoot }

function NormalizePath([string]$p) {
    foreach ($pre in @('a/', 'b/', 'clean_0012_release2/', 'verify10/', 'p61-shadow/')) {
        while ($p.StartsWith($pre)) { $p = $p.Substring($pre.Length) }
    }
    return $p
}

foreach ($pf in (Get-ChildItem $patches -Filter *.patch | Sort-Object Name)) {
    $lines = [System.IO.File]::ReadAllLines($pf.FullName)
    $i = 0
    while ($i -lt $lines.Count) {
        if ($lines[$i] -match '^diff --git (\S+) (\S+)$') {
            $dstName = $Matches[2]
            # Scan the header block for --- and +++ lines.
            $minus = $null; $plus = $null; $newFile = $false
            $j = $i + 1
            while ($j -lt $lines.Count -and $lines[$j] -notmatch '^diff --git ' -and $lines[$j] -notmatch '^@@ ') {
                if ($lines[$j] -like 'new file mode*') { $newFile = $true }
                if ($lines[$j] -like '--- *' -and -not $minus) { $minus = $lines[$j] }
                if ($lines[$j] -like '+++ *' -and -not $plus) { $plus = $lines[$j] }
                $j++
            }
            $isAdd = ($minus -match '^-{-3} /dev/null') -or ($newFile -and ($plus -match '^\+'))
            if ($isAdd) {
                $target = $null
                if ($plus) { $target = NormalizePath ($plus.Substring(4)) }
                if (-not $target -or $target -eq '/dev/null') { $target = NormalizePath $dstName }
                # Collect + lines from each hunk.
                $body = @()
                $k = $j
                while ($k -lt $lines.Count) {
                    if ($lines[$k] -match '^diff --git ') { break }
                    if ($lines[$k] -match '^@@ ') { $k++; continue }
                    if ($lines[$k] -match '^\+(.*)$') { $body += $Matches[1] }
                    $k++
                }
                $i = $k
                if ($target -and $body.Count -gt 0 -and $target -notmatch '/dev/null') {
                    $dst2 = Join-Path $outRoot ($target.Replace('/', '\'))
                    New-Item -ItemType Directory -Force -Path (Split-Path $dst2) | Out-Null
                    ($body -join "`n") + "`n" | Set-Content -LiteralPath $dst2 -NoNewline -Encoding utf8
                    Write-Host "[+] $($pf.Name): $target ($($body.Count) lines)"
                }
                continue
            }
            # Not an add: skip to the next diff.
            $k = $j
            while ($k -lt $lines.Count -and $lines[$k] -notmatch '^diff --git ') { $k++ }
            $i = $k
            continue
        }
        $i++
    }
}
Write-Host "[+] extracted adds under $outRoot"
