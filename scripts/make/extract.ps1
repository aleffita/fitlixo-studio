# Extracts the encrypted runtime source into the CANONICAL base directory and
# commits it as the patch preimage. Layout:
#   target\runtime\base    - extracted blob, git-committed
#   target\runtime\current - base + patch stack (materialized by runtime-sync;
#                            where all runtime work happens)
#   target\runtime\build   - per-release build workspace
# This is what makes `git apply --3way` real and the patch chain deterministic.
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$runtime = Join-Path $repo 'target\runtime'
$base = Join-Path $runtime 'base'
$exe = Join-Path $repo 'target\release\fitlixo-studio.exe'

if (-not (Test-Path $exe)) { throw "launcher not built: $exe (make build first)" }
if (Test-Path $base) { Remove-Item -Recurse -Force $base }

Write-Host '[*] extracting assets\darner_source.flx -> target\runtime\base'
& $exe --extract-blob (Join-Path $repo 'assets\darner_source.flx') $base
if ($LASTEXITCODE -ne 0) { throw 'blob extract failed' }

if (-not (Test-Path (Join-Path $base '.git'))) { git -C $base init -q | Out-Null }
git -C $base add -A
git -C $base -c user.name=fitlixo -c user.email=build@fitlixo.local commit -q -m 'blob base (patch chain preimage)'
Write-Host "[+] base committed as the patch preimage: $base"
