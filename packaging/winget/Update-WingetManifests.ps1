param(
    [Parameter(Mandatory)]
    [string]$InstallerSha256,
    [string]$Version = "0.1.0"
)

$ManifestDir = Join-Path $PSScriptRoot "manifests\f\fitlixo\FitLixoStudio\$Version"
$InstallerYaml = Join-Path $ManifestDir "fitlixo.FitLixoStudio.installer.yaml"
$Content = Get-Content $InstallerYaml -Raw
$Updated = $Content -replace "InstallerSha256:\s*[A-Fa-f0-9]+", "InstallerSha256: $($InstallerSha256.ToUpperInvariant())"
Set-Content -Path $InstallerYaml -Value $Updated -Encoding UTF8
Write-Host "[+] Updated InstallerSha256 in $InstallerYaml" -ForegroundColor Green
