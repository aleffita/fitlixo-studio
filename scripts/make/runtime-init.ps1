# Initializes the runtime SUBREPO: a persistent git repo at runtime\darner
# whose `main` branch = the pristine vendored blob content, and whose
# `fitlixo` branch = base + the FitLixo patch stack (the dev tree, checked out).
#
# Idempotent: if the repo exists and the recorded blob hash matches the current
# assets\darner_source.flx, this is a no-op. If the blob changed, it rebases
# the fitlixo branch onto the new base (conflicts are resolved ONCE, in git,
# and stay resolved).
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$rt = Join-Path $repo 'runtime\darner'
$blob = Join-Path $repo 'assets\darner_source.flx'
$exe = Join-Path $repo 'target\release\fitlixo-studio.exe'

if (-not (Test-Path $exe)) { throw "launcher not built: $exe (make build first)" }

$blobHash = (Get-FileHash $blob -Algorithm SHA256).Hash.ToLowerInvariant()

if (Test-Path (Join-Path $rt '.git')) {
    $recorded = (git -C $rt log main --format=%s -1) -replace '^blob base ', ''
    if ($recorded -eq $blobHash) {
        Write-Host "[+] runtime subrepo in sync with the blob ($blobHash)"
        $branch = (git -C $rt branch --show-current)
        if ($branch -ne 'fitlixo') { git -C $rt checkout fitlixo 2>$null | Out-Null }
        exit 0
    }
    Write-Host "[!] the vendored blob changed ($recorded -> $blobHash); rebasing fitlixo..."
    git -C $rt checkout main 2>$null | Out-Null
    $tmp = Join-Path $env:TEMP "darner-base-$(Get-Date -Format 'HHmmss')"
    & $exe --extract-blob $blob $tmp
    if ($LASTEXITCODE -ne 0) { throw 'blob extract failed' }
    git -C $rt rm -r --cached . 2>$null | Out-Null
    Copy-Item "$tmp\*" $rt -Recurse -Force
    Remove-Item -Recurse -Force $tmp
    git -C $rt add -A
    git -C $rt -c user.name=fitlixo -c user.email=build@fitlixo.local commit -q -m "blob base $blobHash"
    git -C $rt rebase main fitlixo
    if ($LASTEXITCODE -ne 0) { throw 'rebase conflicts: resolve them in runtime\darner, then git rebase --continue, then re-run make runtime-sync' }
    Write-Host '[+] fitlixo rebased onto the new base'
    exit 0
}

# First init: extract, commit the pristine base, create the fitlixo branch.
New-Item -ItemType Directory -Force -Path $rt | Out-Null
$tmp = Join-Path $env:TEMP "darner-base-$(Get-Date -Format 'HHmmss')"
& $exe --extract-blob $blob $tmp
if ($LASTEXITCODE -ne 0) { throw 'blob extract failed' }
git -C $rt init -q 2>$null
Copy-Item "$tmp\*" $rt -Recurse -Force
Remove-Item -Recurse -Force $tmp
git -C $rt add -A
git -C $rt -c user.name=fitlixo -c user.email=build@fitlixo.local commit -q -m "blob base $blobHash"
if ($LASTEXITCODE -ne 0) { throw 'base commit failed' }
git -C $rt checkout -q -b fitlixo
Write-Host "[+] runtime subrepo initialized: $rt (main = blob base $blobHash, fitlixo = the dev tree)"
Write-Host '    next: make runtime-patch-apply (one-time bridge from the old patch stack)'
