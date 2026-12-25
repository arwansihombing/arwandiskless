<#
.SYNOPSIS
  Signs one or more EXE/MSI files using Windows SDK signtool.exe with SHA-256
  file digest and DigiCert RFC 3161 SHA-256 timestamping.
  Reads the PFX password from C:\ArwanBuild\signing\password.txt (never hardcoded or logged).
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string[]]$Files,

    [string]$PfxPath = "C:\ArwanBuild\signing\arwan-test.pfx",
    [string]$PasswordFile = "C:\ArwanBuild\signing\password.txt",
    [string]$SignToolExe = "",
    [string]$TimestampUrl = "http://timestamp.digicert.com",
    [string]$Description = "Arwan Diskless Server",
    [string]$LogFile = "C:\ArwanBuild\build.log"
)

$ErrorActionPreference = "Stop"

function Write-SignLog {
    param([string]$Message)
    $ts = (Get-Date).ToString("yyyy-MM-dd HH:mm:ss")
    Add-Content -Path $LogFile -Value "[$ts] [sign-artifacts] $Message" -Encoding UTF8
}

function Resolve-SignTool {
    param([string]$ExplicitPath)
    if ($ExplicitPath -and (Test-Path $ExplicitPath)) { return $ExplicitPath }
    $cmd = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }

    $pf86 = ${env:ProgramFiles(x86)}
    if ($pf86) {
        $kitsBin = Join-Path $pf86 "Windows Kits\10\bin"
        if (Test-Path $kitsBin) {
            $verDirs = Get-ChildItem -Path $kitsBin -Directory -ErrorAction SilentlyContinue |
                Where-Object { $_.Name -match '^\d+\.\d+\.\d+\.\d+$' } |
                Sort-Object Name -Descending
            foreach ($v in $verDirs) {
                $candidate = Join-Path $v.FullName "x64\signtool.exe"
                if (Test-Path $candidate) { return $candidate }
            }
        }
    }
    return $null
}

$tool = Resolve-SignTool -ExplicitPath $SignToolExe
if (-not $tool) {
    throw "signtool.exe tidak ditemukan. Jalankan .\scripts\ensure-tools.ps1 atau pastikan Windows SDK Signing Tools terpasang."
}

if (-not (Test-Path $PfxPath)) {
    throw "File sertifikat PFX tidak ditemukan di $PfxPath. Jalankan .\scripts\ensure-cert.ps1 terlebih dahulu."
}

if (-not (Test-Path $PasswordFile)) {
    throw "File password PFX tidak ditemukan di $PasswordFile. Jalankan .\scripts\ensure-cert.ps1 terlebih dahulu."
}

$pfxPassword = (Get-Content -Path $PasswordFile -Raw -Encoding UTF8).Trim()
if ([string]::IsNullOrWhiteSpace($pfxPassword)) {
    throw "File password $PasswordFile kosong. Hapus folder C:\ArwanBuild\signing dan jalankan ulang .\build-release.ps1."
}

foreach ($file in $Files) {
    if (-not (Test-Path $file)) {
        throw "File target untuk signing tidak ditemukan: $file"
    }

    $signed = $false
    $lastOutput = ""

    for ($attempt = 1; $attempt -le 3; $attempt++) {
        Write-SignLog "Signing '$file' (attempt $attempt/3) with RFC 3161 timestamp $TimestampUrl..."
        $prevEap = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        try {
            $output = & $tool sign `
                /f $PfxPath `
                /p $pfxPassword `
                /fd sha256 `
                /tr $TimestampUrl `
                /td sha256 `
                /d $Description `
                $file 2>&1
            $signExit = $LASTEXITCODE
        } finally {
            $ErrorActionPreference = $prevEap
        }

        $sanitized = ($output | ForEach-Object { $_.ToString().Replace($pfxPassword, "***") }) -join "`n"
        $lastOutput = $sanitized
        Write-SignLog "signtool output (exit $signExit): $sanitized"

        if ($signExit -eq 0) {
            $signed = $true
            break
        }

        if ($attempt -lt 3) {
            Start-Sleep -Seconds 3
        }
    }

    if (-not $signed) {
        throw "Gagal menandatangani '$file' setelah 3 percobaan. Pastikan koneksi internet aktif ke $TimestampUrl dan PFX valid. Output terakhir: $lastOutput"
    }
}

[PSCustomObject]@{
    SignedCount  = $Files.Count
    TimestampUrl = $TimestampUrl
}
