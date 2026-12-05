# The full local release, env-aware, building from the CANONICAL runtime tree.
# Layout: target\runtime\base (committed preimage), current (base + patches),
# build (per-release workspace). Dist is segregated per lane: dist\<ENV>\.
#   dev     - .local certs, channel=dev
#   staging - .local certs, channel=staging
#   prod    - CI certs only (local prod builds refuse)
param(
    [ValidateSet('dev', 'staging', 'prod')]
    [string]$Env = 'dev'
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $repo

if ($Env -eq 'prod') {
    throw 'prod builds belong to the CI release lane (tag push). Use ENV=dev or staging.'
}

$dist = Join-Path $repo "dist\$Env"
$runtime = Join-Path $repo 'target\runtime'
$work = Join-Path $runtime 'build'

Write-Host "=== fitlixo-studio local release [$Env] ===" -ForegroundColor Cyan

# 0: clean-room + tests
Write-Host '[0/6] Clean-room & tests...' -ForegroundColor Yellow
& (Join-Path $repo 'tests\Test-CleanRoom.ps1')
if ($LASTEXITCODE -ne 0) { throw 'clean-room failed' }
cargo test --workspace
if ($LASTEXITCODE -ne 0) { throw 'tests failed' }

# 1: launcher (env-gated at build time)
Write-Host '[1/6] Building fitlixo-studio.exe...' -ForegroundColor Yellow
$env:FITLIXO_ENV = $Env
cargo build --release -p fitlixo-studio
if ($LASTEXITCODE -ne 0) { throw 'launcher build failed' }
Remove-Item Env:\FITLIXO_ENV

# 2-3: keychain verify + rotate (channel stamped here)
Write-Host '[2/6] Verifying boot keychain...' -ForegroundColor Yellow
& (Join-Path $repo 'target\release\fitlixo-studio.exe') --verify-keychain certs\fitlixo-master.json certs\keychain.json
if ($LASTEXITCODE -ne 0) { throw 'keychain verify failed' }
Write-Host "[3/6] Rotating boot keychain (channel: $Env)..." -ForegroundColor Yellow
$verTag = "local-$Env-$(Get-Date -Format 'yyyyMMdd-HHmmss')"
& (Join-Path $repo 'target\release\fitlixo-studio.exe') --rotate-keychain $verTag certs\fitlixo-master.json certs\keychain.json $Env
if ($LASTEXITCODE -ne 0) { throw 'keychain rotate failed' }

# 4: patched Darner runtime — build from a git worktree of the fitlixo branch
# (the persistent dev tree; the worktree is transient and removed after)
Write-Host '[4/6] Building the patched Darner runtime...' -ForegroundColor Yellow
$rt = Join-Path $repo 'runtime\darner'
if (-not (Test-Path (Join-Path $rt '.git'))) { throw 'runtime subrepo missing; run: make runtime-init && make runtime-patch-apply && make patch-gen' }
$wt = Join-Path $runtime 'build'
git -C $rt worktree remove --force $wt 2>$null | Out-Null
git -C $rt worktree add --detach $wt fitlixo
if ($LASTEXITCODE -ne 0) { throw 'worktree add failed' }
Write-Host '  building patched darner.exe...' -ForegroundColor Gray
cargo build --manifest-path (Join-Path $wt 'Cargo.toml') --release -p darner
if ($LASTEXITCODE -ne 0) { git -C $rt worktree remove --force $wt 2>$null | Out-Null; throw 'darner build failed' }

# 5-6: seal + stage per lane
Write-Host '[5/6] Sealing the patched runtime artifact...' -ForegroundColor Yellow
New-Item -ItemType Directory -Force -Path $dist | Out-Null
& (Join-Path $repo 'target\release\fitlixo-studio.exe') --seal-blob (Join-Path $work 'target\release\darner.exe') (Join-Path $dist 'darner-patched.flx')
if ($LASTEXITCODE -ne 0) { throw 'seal failed' }
& (Join-Path $repo 'target\release\fitlixo-studio.exe') --wrap-blob-layer (Join-Path $dist 'darner-patched.flx') certs\fitlixo-master.json certs\keychain.json
if ($LASTEXITCODE -ne 0) { throw 'wrap failed' }

Write-Host '[6/6] Staging the release...' -ForegroundColor Yellow
Copy-Item target\release\fitlixo-studio.exe $dist
Copy-Item scripts\fitlixo-studio.ps1 $dist
Copy-Item certs\fitlixo-root.cer $dist -ErrorAction SilentlyContinue
Copy-Item certs\fitlixo-master.json "$dist\fitlixo-master.local.json"
Copy-Item certs\keychain.json "$dist\keychain.local.json"

Write-Host ''
Write-Host "=== LOCAL RELEASE READY [$Env] ===" -ForegroundColor Green
Write-Host "$dist\fitlixo-studio.exe    - the launcher"
Write-Host "$dist\darner-patched.flx    - the patched runtime (encrypted, channel: $Env)"
Pop-Location
