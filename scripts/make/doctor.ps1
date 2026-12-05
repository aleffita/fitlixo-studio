# Toolchain + hardware matrix: CUDA toolkits (12/13), the MSVC host toolsets
# each one accepts, the GPUs with their compute capability, and the make/pwsh
# baseline. Read-only; prints the matrix the build relies on.
$ErrorActionPreference = 'Stop'

function Get-NvccList {
    $out = @()
    if ($env:CUDA_PATH) { $out += (Join-Path $env:CUDA_PATH 'bin\nvcc.exe') }
    foreach ($base in @('D:\CUDA', 'C:\CUDA', 'C:\Program Files\NVIDIA GPU Computing Toolkit\CUDA')) {
        if (Test-Path $base) {
            Get-ChildItem $base -Directory | ForEach-Object { $out += (Join-Path $_.FullName 'bin\nvcc.exe') }
        }
    }
    $cmd = Get-Command nvcc -ErrorAction SilentlyContinue
    if ($cmd) { $out += $cmd.Source }
    $out | Select-Object -Unique
}

function Get-MsvcToolsets {
    $roots = @('C:\Program Files\Microsoft Visual Studio')
    foreach ($key in 'ProgramFiles', 'ProgramFiles(x86)') {
        if ([Environment]::GetEnvironmentVariable($key)) {
            $roots += (Join-Path ([Environment]::GetEnvironmentVariable($key)) 'Microsoft Visual Studio')
        }
    }
    $found = @()
    foreach ($root in $roots) {
        if (-not (Test-Path $root)) { continue }
        # root\<year>\<edition>\VC\Tools\MSVC\<toolset>\bin\Hostx64\x64\cl.exe
        Get-ChildItem $root -Directory | ForEach-Object {
            $year = $_.FullName
            if (-not (Test-Path $year)) { return }
            Get-ChildItem $year -Directory | ForEach-Object {
                $msvc = Join-Path $_.FullName 'VC\Tools\MSVC'
                if (-not (Test-Path $msvc)) { return }
                Get-ChildItem $msvc -Directory | ForEach-Object {
                    $cl = Join-Path $_.FullName 'bin\Hostx64\x64\cl.exe'
                    if (Test-Path $cl) { $found += [PSCustomObject]@{ Toolset = $_.Name; Cl = $cl } }
                }
            }
        }
    }
    $found | Sort-Object Toolset -Unique
}

Write-Host '=== make / pwsh ===' -ForegroundColor Cyan
$mk = Get-Command make -ErrorAction SilentlyContinue
Write-Host ("make      : {0}" -f ($(if ($mk) { $mk.Source } else { 'MISSING' })))
Write-Host ("pwsh 7    : {0}" -f ($(if (Get-Command pwsh -ErrorAction SilentlyContinue) { (Get-Command pwsh).Source } else { 'MISSING' })))

Write-Host ''
Write-Host '=== GPUs ===' -ForegroundColor Cyan
& nvidia-smi --query-gpu=index,name,compute_cap,memory.total --format=csv,noheader 2>$null

Write-Host ''
Write-Host '=== CUDA toolkits ===' -ForegroundColor Cyan
$nvccs = Get-NvccList
if (-not $nvccs) { Write-Host 'none found' }
foreach ($n in ($nvccs | Select-Object -Unique)) {
    if (-not (Test-Path $n)) { continue }
    $ver = (& $n --version 2>$null | Select-String 'release ').Line
    $archLine = (& $n --list-gpu-arch 2>$null | Out-String).Trim() -replace "`r`n", ' '
    Write-Host ("{0}`n    {1}`n    arch: {2}" -f $n, $ver.Trim(), $archLine)
}

Write-Host ''
Write-Host '=== MSVC host toolsets ===' -ForegroundColor Cyan
foreach ($t in (Get-MsvcToolsets)) { Write-Host ("{0}  ({1})" -f $t.Toolset, $t.Cl) }

Write-Host ''
Write-Host '=== compatibility notes ===' -ForegroundColor Cyan
Write-Host '- CUDA 13.x drops sm_61: the 1050 Ti needs the CUDA 12.x + MSVC 14.29 lane.'
Write-Host '- CUDA 12.x rejects MSVC 14.51+: nvcc runs through vcvarsall -vcvars_ver=14.29.'
Write-Host '- The launcher fatbin ships sm_61 + sm_75 SASS and compute_75 PTX (JIT for'
Write-Host '  anything newer, e.g. Blackwell), so one artifact covers 1050 Ti..5090.'
