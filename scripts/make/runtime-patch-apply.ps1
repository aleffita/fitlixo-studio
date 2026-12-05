# ONE-TIME bridge: applies the legacy patch stack onto the fitlixo branch,
# hand-merging rejects. Every step is committed, so this pain happens exactly
# once and stays solved. Afterwards, patch-gen exports the canonical diff and
# this script is never needed again (a fresh machine uses runtime-init +
# the exported patch).
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$rt = Join-Path $repo 'runtime\darner'
$patches = Join-Path $repo 'patches'
$rejects = Join-Path $repo 'target\runtime\rejects'

if (-not (Test-Path (Join-Path $rt '.git'))) { throw 'runtime subrepo missing; run: make runtime-init' }
$branch = (git -C $rt branch --show-current)
if ($branch -ne 'fitlixo') { throw "the subrepo must be on 'fitlixo' (it is on '$branch')" }

function Step($file, $args) {
    $name = Split-Path $file -Leaf
    Write-Host "[*] $name" -ForegroundColor Cyan
    if ($args) {
        git -C $rt apply -p2 --reject --whitespace=nowarn (Join-Path $patches $file)
    } else {
        git -C $rt apply --reject --whitespace=nowarn (Join-Path $patches $file)
    }
    $rej = Get-ChildItem $rt -Recurse -Filter *.rej
    if ($rej) {
        foreach ($r in $rej) {
            $dst = Join-Path $rejects "$name\$($r.FullName.Substring($rt.Length + 1))"
            New-Item -ItemType Directory -Force -Path (Split-Path $dst) | Out-Null
            Copy-Item $r.FullName $dst
        }
        Write-Host "[!] $($rej.Count) rejected hunk file(s) -> $rejects\$name (merge them, then commit)"
    }
    else {
        git -C $rt add -A
        git -C $rt -c user.name=fitlixo -c user.email=build@fitlixo.local commit -q -m "fitlixo: $name (clean)"
        Write-Host '[+] applied clean, committed'
    }
}

New-Item -ItemType Directory -Force -Path $rejects | Out-Null
Step '0007-fitlixo-texture-repack.patch' $false
Step '0008-fitlixo-fault-ring.patch' $false
Step '0009-fitlixo-indirect-draw-list.patch' $false
Step '0010-fitlixo-bvh-tetra-cages.patch' $false
Step '0011-fitlixo-scan-index-watchdog.patch' $false
Step '0012-fitlixo-native-inventory.patch' $false
Step '0013-fitlixo-stationary-crates.patch' $true
Step '0013-fitlixo-stationary-apps.patch' $true
Step '0014-fitlixo-p61-norm.patch' $true
Write-Host '[i] merge any rejects under target\runtime\rejects\, then commit each step:'
Write-Host '    git -C runtime\darner add -A; git -C runtime\darner commit -m "fitlixo: <patch>"'
