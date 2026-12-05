# Merges ONE file across ALL patches that touch it, in lexical order.
# Usage: merge-file.ps1 <fragment> <worktree>
param([string]$Fragment, [string]$Worktree)
$ErrorActionPreference = 'Stop'
$patches = 'D:\repos\fitlixo-studio\patches'
foreach ($pf in (Get-ChildItem $patches -Filter *.patch | Sort-Object Name)) {
    $lines = [System.IO.File]::ReadAllLines($pf.FullName)
    $found = $false
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match '^diff --git (\S+) (\S+)$') {
            $srcPath = $Matches[1]; $dstPath = $Matches[2]
            if ($srcPath -like "*$Fragment*" -and $dstPath -like "*$Fragment*") {
                $found = $true
                $end = $lines.Count
                for ($j = $i + 1; $j -lt $lines.Count; $j++) {
                    if ($lines[$j] -match '^diff --git ') { $end = $j; break }
                }
                # Extract the section with a/ b/ prefixes for strip testing.
                $section = $lines[$i..($end - 1)]
                $applied = $false
                foreach ($strip in @('-p1', '-p2')) {
                    $mini = Join-Path $env:TEMP 'merge-file.patch'
                    $section | Set-Content -LiteralPath $mini -Encoding utf8
                    git -C $Worktree apply --ignore-whitespace $strip $mini 2>&1 | Out-Null
                    if ($LASTEXITCODE -eq 0) {
                        Write-Host "[+] $($pf.Name) ${Fragment} ($strip) clean"
                        $applied = $true
                        break
                    }
                    # Reject-apply: keep what matches.
                    git -C $Worktree apply --reject --ignore-whitespace $strip $mini 2>&1 | Out-Null
                    $rej = Get-ChildItem $Worktree -Recurse -Filter *.rej
                    if ($rej) {
                        Write-Host "[!] $($pf.Name) ${Fragment} ($strip): $($rej.Count) reject file(s) - merge manually"
                        $applied = $true
                    }
                    break
                }
                if (-not $applied) { Write-Host "[X] $($pf.Name) ${Fragment}: FAILED both strips" }
            }
        }
    }
    if ($found) { Remove-Item (Join-Path $Worktree '*.rej') -Force -ErrorAction SilentlyContinue }
}
