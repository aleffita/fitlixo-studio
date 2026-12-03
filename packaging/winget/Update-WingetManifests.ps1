param(
    [Parameter(Mandatory)]
    [string]$InstallerSha256,
    [string]$Version = "0.1.0"
)

$BaseManifests = Join-Path $PSScriptRoot "manifests\f\fitlixo\FitLixoStudio"
$ManifestDir = Join-Path $BaseManifests $Version
$FallbackDir = Join-Path $BaseManifests "0.1.0"

if (-not (Test-Path $ManifestDir) -and (Test-Path $FallbackDir)) {
    Copy-Item -Path $FallbackDir -Destination $ManifestDir -Recurse -Force
    Get-ChildItem -Path $ManifestDir -Filter *.yaml | ForEach-Object {
        $text = Get-Content $_.FullName -Raw
        $text = $text -replace "PackageVersion:\s*[^\r\n]+", "PackageVersion: $Version"
        $text = $text -replace "/releases/download/v[^/]+/fitlixo-studio\.exe", "/releases/download/v$Version/fitlixo-studio.exe"
        Set-Content -Path $_.FullName -Value $text -Encoding UTF8
    }
}

$InstallerYaml = Join-Path $ManifestDir "fitlixo.FitLixoStudio.installer.yaml"
$Content = Get-Content $InstallerYaml -Raw
$Updated = $Content -replace "InstallerSha256:\s*[A-Fa-f0-9]+", "InstallerSha256: $($InstallerSha256.ToUpperInvariant())"
Set-Content -Path $InstallerYaml -Value $Updated -Encoding UTF8
Write-Host "[+] Updated WinGet manifests ($Version) in $ManifestDir" -ForegroundColor Green
