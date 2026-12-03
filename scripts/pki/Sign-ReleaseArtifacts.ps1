<#
.SYNOPSIS
    Signs release artifacts (EXE, PS1) with the fitlixo Code Signing certificate.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string[]]$Files,
    [string]$PfxPath = (Join-Path $HOME ".fitlixo-pki\fitlixo-codesign.pfx"),
    [string]$PasswordFile = (Join-Path $HOME ".fitlixo-pki\fitlixo-codesign.pass"),
    [string]$Password = $env:FITLIXO_SIGN_CERT_PASSWORD,
    [string]$TimestampUrl = "http://timestamp.digicert.com"
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $PfxPath)) {
    throw "Signing PFX not found at: $PfxPath"
}

if ([string]::IsNullOrWhiteSpace($Password)) {
    if (Test-Path $PasswordFile) {
        $Password = (Get-Content -Path $PasswordFile -Raw).Trim()
    } else {
        throw "No signing password provided via -Password, env:FITLIXO_SIGN_CERT_PASSWORD, or $PasswordFile"
    }
}

$SignTool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin" -Recurse -Filter "signtool.exe" -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -match "\\x64\\signtool\.exe$" } |
    Sort-Object FullName -Descending |
    Select-Object -First 1 -ExpandProperty FullName

if (-not $SignTool) {
    throw "signtool.exe (x64) not found in Windows Kits 10."
}

$Cert = [System.Security.Cryptography.X509Certificates.X509Certificate2]::new(
    $PfxPath,
    $Password,
    [System.Security.Cryptography.X509Certificates.X509KeyStorageFlags]::Exportable -bor [System.Security.Cryptography.X509Certificates.X509KeyStorageFlags]::UserKeySet
)

foreach ($File in $Files) {
    if (-not (Test-Path $File)) {
        throw "Artifact not found: $File"
    }
    $Ext = [System.IO.Path]::GetExtension($File).ToLowerInvariant()
    Write-Host "[*] Signing $File..." -ForegroundColor Cyan

    if ($Ext -eq ".ps1") {
        $Sig = Set-AuthenticodeSignature -FilePath $File -Certificate $Cert -HashAlgorithm SHA256 -TimestampServer $TimestampUrl
        if ($Sig.Status -eq "UnknownError") {
            $Sig = Set-AuthenticodeSignature -FilePath $File -Certificate $Cert -HashAlgorithm SHA256
        }
        Write-Host "[+] Signed PS1 ($($Sig.Status)): $File" -ForegroundColor Green
    } else {
        & $SignTool sign /fd SHA256 /f $PfxPath /p $Password /tr $TimestampUrl /td SHA256 $File
        if ($LASTEXITCODE -ne 0) {
            Write-Warning "Timestamped signing failed, retrying without timestamp..."
            & $SignTool sign /fd SHA256 /f $PfxPath /p $Password $File
            if ($LASTEXITCODE -ne 0) {
                throw "signtool.exe failed for $File with exit code $LASTEXITCODE"
            }
        }
        Write-Host "[+] Signed PE: $File" -ForegroundColor Green
    }
}
