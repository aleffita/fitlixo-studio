# Build/test/smoke/clean wrappers so every make target stays a one-liner.
param([string]$Mode = 'build')
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $repo
switch ($Mode) {
    'build' {
        $env:FITLIXO_ENV = if ($env:FITLIXO_ENV) { $env:FITLIXO_ENV } else { 'dev' }
        cargo build --release -p fitlixo-studio
        if ($LASTEXITCODE -ne 0) { Pop-Location; exit 1 }
        Write-Host '[+] launcher built (target\release\fitlixo-studio.exe)'
    }
    'test' {
        cargo test --workspace
        if ($LASTEXITCODE -ne 0) { Pop-Location; exit 1 }
    }
    'smoke' {
        Write-Host '[*] fatbin architecture verification (AOT vs PTX/JIT)...'
        $fat = Get-ChildItem -Path 'target\release\build' -Recurse -Filter 'eib_kernels.fatbin' -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if ($fat) {
            $cu = Get-Command cuobjdump -ErrorAction SilentlyContinue
            $dump = if ($cu) { $cu.Source } else { 'D:\CUDA\v12.6\bin\cuobjdump.exe' }
            & $dump --list-elf $fat.FullName
            & $dump --list-ptx $fat.FullName
            Write-Host '[+] the fatbin above must list the SASS cubins (AOT) and, when present,'
            Write-Host '    one PTX section (JIT fallback for GPUs newer than the SASS set).'
        } else {
            Write-Host '[!] no fatbin - the CUDA module was not built (co-processor disabled)'
        }
        Write-Host '[*] CUDA parity smoke tests (device-gated)...'
        cargo test -p fitlixo-studio --release -- the_cuda_ -- --test-threads=1
        if ($LASTEXITCODE -ne 0) { Pop-Location; exit 1 }
        Write-Host '[*] norma fold parity...'
        cargo test -p fitlixo-core --release -- norma fold accelerator
        if ($LASTEXITCODE -ne 0) { Pop-Location; exit 1 }
    }
    'clean' {
        foreach ($dir in 'target\build-work', 'target\runtime\build', 'dist') {
            if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
            Write-Host "[+] removed $dir"
        }
        Write-Host '[i] target\runtime\base and current are kept (make clean -Full to remove)'
    }
}
Pop-Location
