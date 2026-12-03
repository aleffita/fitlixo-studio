<#
.SYNOPSIS
    Generates the fitlixo 2-tier Self-Signed PKI (Root CA + Code Signing leaf)
    and exports the public Master Certificate rollout manifest into certs/.
    Private keys (.pfx + password) are stored strictly in $HOME\.fitlixo-pki\.
#>
[CmdletBinding()]
param(
    [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path,
    [string]$PkiHome  = (Join-Path $HOME ".fitlixo-pki"),
    [int]$RolloutEpoch = 1
)

$ErrorActionPreference = "Stop"

$CertsDir = Join-Path $RepoRoot "certs"
New-Item -Path $CertsDir -ItemType Directory -Force | Out-Null
New-Item -Path $PkiHome  -ItemType Directory -Force | Out-Null

Write-Host "[*] Generating fitlixo Root CA in Cert:\CurrentUser\My..." -ForegroundColor Cyan
$Now = Get-Date
$RootCert = New-SelfSignedCertificate `
    -Subject "CN=fitlixo Root CA, O=fitlixo, C=BR" `
    -KeyExportPolicy Exportable `
    -KeyUsageProperty Sign `
    -KeyUsage CertSign, CRLSign `
    -KeyAlgorithm RSA `
    -KeyLength 4096 `
    -HashAlgorithm SHA256 `
    -TextExtension @("2.5.29.19={critical}{text}ca=1&pathlength=1") `
    -NotBefore $Now.AddMinutes(-5) `
    -NotAfter $Now.AddYears(10) `
    -CertStoreLocation "Cert:\CurrentUser\My"

Write-Host "[+] Root CA Thumbprint: $($RootCert.Thumbprint)" -ForegroundColor Green

Write-Host "[*] Generating fitlixo Code Signing leaf certificate..." -ForegroundColor Cyan
$LeafCert = New-SelfSignedCertificate `
    -Subject "CN=fitlixo Code Signing, O=fitlixo, C=BR" `
    -Type CodeSigningCert `
    -Signer $RootCert `
    -KeyExportPolicy Exportable `
    -KeyAlgorithm RSA `
    -KeyLength 3072 `
    -HashAlgorithm SHA256 `
    -NotBefore $Now.AddMinutes(-5) `
    -NotAfter $Now.AddYears(3) `
    -CertStoreLocation "Cert:\CurrentUser\My"

Write-Host "[+] Leaf Signing Thumbprint: $($LeafCert.Thumbprint)" -ForegroundColor Green

$RootCerPath = Join-Path $CertsDir "fitlixo-root.cer"
Export-Certificate -Cert $RootCert -FilePath $RootCerPath -Type CERT -Force | Out-Null

$RootSha256 = (Get-FileHash -Path $RootCerPath -Algorithm SHA256).Hash.ToLowerInvariant()
$LeafBytes  = $LeafCert.RawData
$Sha256Alg  = [System.Security.Cryptography.SHA256]::Create()
$LeafSha256 = ([BitConverter]::ToString($Sha256Alg.ComputeHash($LeafBytes)) -replace '-', '').ToLowerInvariant()

$RootB64 = [Convert]::ToBase64String($RootCert.RawData, [System.Base64FormattingOptions]::InsertLineBreaks)
$RootPem = "-----BEGIN CERTIFICATE-----`n$RootB64`n-----END CERTIFICATE-----"

$MasterManifest = [ordered]@{
    schema_version       = 1
    rollout_epoch        = $RolloutEpoch
    issuer               = "fitlixo"
    root_subject         = $RootCert.Subject
    root_thumbprint_sha1 = $RootCert.Thumbprint.ToUpperInvariant()
    root_sha256          = $RootSha256
    leaf_subject         = $LeafCert.Subject
    leaf_thumbprint_sha1 = $LeafCert.Thumbprint.ToUpperInvariant()
    leaf_sha256          = $LeafSha256
    not_before           = $LeafCert.NotBefore.ToUniversalTime().ToString("o")
    not_after            = $LeafCert.NotAfter.ToUniversalTime().ToString("o")
    root_cert_pem        = $RootPem
    previous_roots       = @()
}

$MasterJsonPath = Join-Path $CertsDir "fitlixo-master.json"
$MasterManifest | ConvertTo-Json -Depth 5 | Set-Content -Path $MasterJsonPath -Encoding UTF8

$RngBytes = New-Object byte[] 24
[System.Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($RngBytes)
$PasswordPlain = [Convert]::ToBase64String($RngBytes)
$SecurePass = ConvertTo-SecureString -String $PasswordPlain -AsPlainText -Force

$PfxPath  = Join-Path $PkiHome "fitlixo-codesign.pfx"
$PassPath = Join-Path $PkiHome "fitlixo-codesign.pass"
Export-PfxCertificate -Cert $LeafCert -FilePath $PfxPath -Password $SecurePass -Force | Out-Null
Set-Content -Path $PassPath -Value $PasswordPlain -NoNewline -Encoding ASCII

Write-Host "[+] Public Root CA exported: $RootCerPath" -ForegroundColor Green
Write-Host "[+] Public Master Manifest:  $MasterJsonPath" -ForegroundColor Green
Write-Host "[+] Private PFX stored in:   $PfxPath (OUTSIDE repo)" -ForegroundColor Yellow
