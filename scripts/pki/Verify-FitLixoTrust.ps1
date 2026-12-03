<#
.SYNOPSIS
    Verifies Authenticode signatures of artifacts against certs/fitlixo-master.json.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string[]]$Files,
    [string]$MasterManifestPath = (Join-Path (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path "certs\fitlixo-master.json")
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $MasterManifestPath)) {
    throw "Master manifest not found: $MasterManifestPath"
}

$Master = Get-Content -Path $MasterManifestPath -Raw | ConvertFrom-Json
$ExpectedLeaf = $Master.leaf_thumbprint_sha1.ToUpperInvariant()

$AllOk = $true
foreach ($File in $Files) {
    if (-not (Test-Path $File)) {
        Write-Host "[-] Missing file: $File" -ForegroundColor Red
        $AllOk = $false
        continue
    }

    $Sig = Get-AuthenticodeSignature -FilePath $File
    if ($null -eq $Sig.SignerCertificate) {
        Write-Host "[-] Unsigned: $File" -ForegroundColor Red
        $AllOk = $false
        continue
    }

    $ActualThumb = $Sig.SignerCertificate.Thumbprint.ToUpperInvariant()
    if ($ActualThumb -ne $ExpectedLeaf) {
        Write-Host "[-] Thumbprint mismatch for $File! Expected $ExpectedLeaf, got $ActualThumb" -ForegroundColor Red
        $AllOk = $false
        continue
    }

    Write-Host "[+] Verified fitlixo signer ($ActualThumb) [$($Sig.Status)]: $File" -ForegroundColor Green
}

if (-not $AllOk) {
    exit 1
}
