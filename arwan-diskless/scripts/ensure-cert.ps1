<#
.SYNOPSIS
  Idempotently ensures a local self-signed Code Signing certificate exists for Arwan Diskless:
    - PFX:      C:\ArwanBuild\signing\arwan-test.pfx
    - CER:      C:\ArwanBuild\signing\arwan-test.cer
    - Password: C:\ArwanBuild\signing\password.txt (auto-generated, never hardcoded)
  Automatically trusts the certificate in LocalMachine\Root and LocalMachine\TrustedPublisher.
  Safe to re-run repeatedly (reuses existing valid certificate and avoids duplicate store imports).
#>
[CmdletBinding()]
param(
    [string]$SigningDir = "C:\ArwanBuild\signing",
    [string]$Subject = "CN=Arwan Diskless Dev (TEST ONLY)",
    [string]$LogFile = "C:\ArwanBuild\build.log"
)

$ErrorActionPreference = "Stop"

function Write-CertLog {
    param([string]$Message)
    $ts = (Get-Date).ToString("yyyy-MM-dd HH:mm:ss")
    Add-Content -Path $LogFile -Value "[$ts] [ensure-cert] $Message" -Encoding UTF8
}

function New-RandomPassword {
    param([int]$Length = 28)
    $chars = "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%^&*"
    $bytes = New-Object byte[] $Length
    $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    try {
        $rng.GetBytes($bytes)
    } finally {
        $rng.Dispose()
    }
    $sb = New-Object System.Text.StringBuilder
    for ($i = 0; $i -lt $Length; $i++) {
        $idx = $bytes[$i] % $chars.Length
        [void]$sb.Append($chars[$idx])
    }
    return $sb.ToString()
}

function Ensure-CertInMachineStore {
    param(
        [string]$CerPath,
        [string]$Thumbprint,
        [string]$StoreLocation
    )
    $existing = Get-ChildItem -Path $StoreLocation -ErrorAction SilentlyContinue |
        Where-Object { $_.Thumbprint -eq $Thumbprint } |
        Select-Object -First 1

    if ($existing) {
        Write-CertLog "Certificate $Thumbprint already present in $StoreLocation (skipping import)."
        return
    }

    Write-CertLog "Importing certificate $Thumbprint into $StoreLocation..."
    Import-Certificate -FilePath $CerPath -CertStoreLocation $StoreLocation | Out-Null
}

New-Item -ItemType Directory -Force -Path $SigningDir | Out-Null

$pfxPath = Join-Path $SigningDir "arwan-test.pfx"
$cerPath = Join-Path $SigningDir "arwan-test.cer"
$pwdPath = Join-Path $SigningDir "password.txt"

$reused = $false
$certSubject = ""
$certThumbprint = ""

if ((Test-Path $pfxPath) -and (Test-Path $pwdPath)) {
    Write-CertLog "Existing PFX and password file detected at $SigningDir. Validating..."
    $x509 = $null
    try {
        $plainPwd = (Get-Content -Path $pwdPath -Raw -Encoding UTF8).Trim()
        $x509 = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2($pfxPath, $plainPwd)

        if ($x509.NotAfter -gt (Get-Date).AddDays(1)) {
            $certSubject = $x509.Subject
            $certThumbprint = $x509.Thumbprint
            $reused = $true
            Write-CertLog "Reusing valid self-signed certificate: $certSubject (Thumbprint: $certThumbprint, Expires: $($x509.NotAfter))"

            if (-not (Test-Path $cerPath)) {
                $cerBytes = $x509.Export([System.Security.Cryptography.X509Certificates.X509ContentType]::Cert)
                [System.IO.File]::WriteAllBytes($cerPath, $cerBytes)
                Write-CertLog "Re-exported public .cer to $cerPath"
            }
        } else {
            Write-CertLog "Existing certificate expired on $($x509.NotAfter); regenerating fresh certificate."
        }
    } catch {
        Write-CertLog "Existing PFX could not be opened ($($_.Exception.Message)); regenerating fresh certificate."
    } finally {
        if ($x509) { $x509.Dispose() }
    }
}

if (-not $reused) {
    Write-CertLog "Creating new self-signed Code Signing certificate: $Subject"
    $plainPwd = New-RandomPassword -Length 28
    $securePwd = ConvertTo-SecureString -String $plainPwd -Force -AsPlainText

    Set-Content -Path $pwdPath -Value $plainPwd -NoNewline -Encoding UTF8
    # Restrict password.txt permissions to SYSTEM and Administrators
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        & icacls.exe $pwdPath /inheritance:r /grant:r "Administrators:(F)" "SYSTEM:(F)" 2>&1 | Out-Null
    } finally {
        $ErrorActionPreference = $prevEap
    }
    Write-CertLog "Generated random PFX password and stored securely at $pwdPath"

    $created = New-SelfSignedCertificate `
        -Type CodeSigningCert `
        -Subject $Subject `
        -FriendlyName "Arwan Diskless Dev (TEST ONLY)" `
        -KeyAlgorithm RSA `
        -KeyLength 3072 `
        -HashAlgorithm SHA256 `
        -CertStoreLocation "Cert:\LocalMachine\My" `
        -NotAfter (Get-Date).AddYears(5)

    Export-PfxCertificate -Cert $created -FilePath $pfxPath -Password $securePwd -Force | Out-Null
    Export-Certificate -Cert $created -FilePath $cerPath -Force | Out-Null

    $certSubject = $created.Subject
    $certThumbprint = $created.Thumbprint
    Write-CertLog "Exported PFX ($pfxPath) and CER ($cerPath). Thumbprint: $certThumbprint"
}

# Install public .cer into Trusted Root and Trusted Publishers (idempotent)
Ensure-CertInMachineStore -CerPath $cerPath -Thumbprint $certThumbprint -StoreLocation "Cert:\LocalMachine\Root"
Ensure-CertInMachineStore -CerPath $cerPath -Thumbprint $certThumbprint -StoreLocation "Cert:\LocalMachine\TrustedPublisher"

[PSCustomObject]@{
    PfxPath      = $pfxPath
    CerPath      = $cerPath
    PasswordFile = $pwdPath
    Subject      = $certSubject
    Thumbprint   = $certThumbprint
    Reused       = $reused
}
