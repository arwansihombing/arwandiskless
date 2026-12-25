<#
.SYNOPSIS
  Verifies Authenticode digital signatures on one or more EXE/MSI files using
  Get-AuthenticodeSignature. Fails immediately with a clear error if any file
  does not report Status = Valid.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string[]]$Files,

    [string]$LogFile = "C:\ArwanBuild\build.log"
)

$ErrorActionPreference = "Stop"

function Write-VerifyLog {
    param([string]$Message)
    $ts = (Get-Date).ToString("yyyy-MM-dd HH:mm:ss")
    Add-Content -Path $LogFile -Value "[$ts] [verify-signature] $Message" -Encoding UTF8
}

$results = @()

foreach ($file in $Files) {
    if (-not (Test-Path $file)) {
        throw "Verifikasi gagal: file tidak ditemukan di '$file'."
    }

    $sig = Get-AuthenticodeSignature -FilePath $file
    $signerSubject = if ($sig.SignerCertificate) { $sig.SignerCertificate.Subject } else { "(none)" }
    $timestamperSubject = if ($sig.TimeStamperCertificate) { $sig.TimeStamperCertificate.Subject } else { "(none)" }

    Write-VerifyLog "File='$file' Status='$($sig.Status)' Signer='$signerSubject' Timestamp='$timestamperSubject' Message='$($sig.StatusMessage)'"

    if ($sig.Status -ne "Valid") {
        throw "Verifikasi tanda tangan GAGAL untuk '$file' (Status: $($sig.Status) — $($sig.StatusMessage)). Pastikan sertifikat C:\ArwanBuild\signing\arwan-test.cer sudah terpasang di LocalMachine\Root lalu jalankan ulang .\build-release.ps1."
    }

    $results += [PSCustomObject]@{
        File        = $file
        Status      = $sig.Status.ToString()
        Signer      = $signerSubject
        Timestamper = $timestamperSubject
    }
}

return $results
