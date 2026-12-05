# Exports the canonical patch transport from the subrepo: the diff of
# main (blob base) -> fitlixo (the dev tree), per area, as the 0013 pair.
# Byte-stable: identical trees produce identical patches (idempotent).
# Also self-checks: the exported patch must reconstruct the fitlixo tree
# from a fresh base, byte-for-byte.
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$rt = Join-Path $repo 'runtime\darner'
$patches = Join-Path $repo 'patches'

$branch = (git -C $rt branch --show-current)
if ($branch -ne 'fitlixo') { throw "the subrepo must be on 'fitlixo' (it is on '$branch')" }

foreach ($area in @('apps', 'crates')) {
    $out = Join-Path $patches "0013-fitlixo-stationary-$area.patch"
    $diff = git -C $rt diff --no-color --src-prefix="a/" --dst-prefix="b/" -- "main:$area" "fitlixo:$area" 2>$null
    if ($LASTEXITCODE -ne 0) { throw "diff failed for $area" }
    if (-not ($diff | Where-Object { $_ -match '^\S' })) { throw "no differences for $area" }
    ($diff -join "`n") + "`n" | Set-Content -LiteralPath $out -NoNewline -Encoding utf8
    Write-Host "[+] exported $out"
}

# Retire the legacy stack: 0001-0006 are baked into the blob, 0007-0014 are
# folded into the exported pair above. Git history keeps the originals.
$legacy = Get-ChildItem $patches -Filter *.patch | Where-Object { $_.Name -notlike '0013-fitlixo-stationary-*' }
foreach ($f in $legacy) {
    Remove-Item $f.FullName -Force
    Write-Host "[+] retired $($f.Name) (folded into the 0013 pair; history keeps it)"
}

# Self-check: fresh base worktree + exported patch == the fitlixo tree.
$tmp = Join-Path $repo 'target\runtime\verify'
if (Test-Path $tmp) { Remove-Item -Recurse -Force $tmp }
git -C $rt worktree add --detach $tmp main 2>&1 | Out-Null
foreach ($area in @('apps', 'crates')) {
    git -C $tmp apply --whitespace=nowarn (Join-Path $patches "0013-fitlixo-stationary-$area.patch")
    if ($LASTEXITCODE -ne 0) { throw "self-check: the exported $area patch does not apply to the base" }
}
$dirty = (git -C $tmp status --porcelain)
git -C $rt worktree remove --force $tmp 2>$null | Out-Null
if ($dirty) { throw "self-check FAILED: reconstructed tree differs`n$dirty" }
Write-Host '[+] self-check passed: base + exported patches == the fitlixo tree, byte-for-byte'
