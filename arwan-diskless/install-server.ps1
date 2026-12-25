<#
.SYNOPSIS
  Silently installs C:\ArwanBuild\output\arwan-diskless-server.msi and verifies
  that ArwanDisklessService is Running with Automatic startup.
  Must be run separately by the administrator after .\build-release.ps1 finishes.
#>
[CmdletBinding()]
param(
    [string]$MsiPath = "C:\ArwanBuild\output\arwan-diskless-server.msi",
    [string]$InstallLog = "C:\ArwanBuild\install.log"
)

$ErrorActionPreference = "Stop"

function Test-IsAdministrator {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

if (-not (Test-IsAdministrator)) {
    Write-Host "ERROR: Jalankan .\install-server.ps1 dari PowerShell Administrator (Run as Administrator)." -ForegroundColor Red
    exit 1
}

if (-not (Test-Path $MsiPath)) {
    Write-Host "ERROR: File MSI tidak ditemukan di: $MsiPath" -ForegroundColor Red
    Write-Host "Jalankan .\build-release.ps1 terlebih dahulu untuk membuat MSI." -ForegroundColor Yellow
    exit 1
}

$logDir = Split-Path $InstallLog -Parent
if ($logDir) {
    New-Item -ItemType Directory -Force -Path $logDir | Out-Null
}

Write-Host "[1/3] Memeriksa tanda tangan MSI..." -ForegroundColor Cyan
$sig = Get-AuthenticodeSignature -FilePath $MsiPath
Write-Host "      Status: $($sig.Status) | Signer: $(if ($sig.SignerCertificate) { $sig.SignerCertificate.Subject } else { '(unsigned)' })"

Write-Host "[2/3] Meng-install Arwan Diskless Server secara silent (msiexec /qn /norestart)..." -ForegroundColor Cyan
$msiArgs = "/i `"$MsiPath`" /qn /norestart /l*v `"$InstallLog`""
$proc = Start-Process -FilePath "msiexec.exe" -ArgumentList $msiArgs -Wait -PassThru

if ($proc.ExitCode -ne 0 -and $proc.ExitCode -ne 3010) {
    Write-Host ""
    Write-Host "ERROR: Instalasi MSI gagal (msiexec exit code: $($proc.ExitCode))." -ForegroundColor Red
    Write-Host "Periksa detail instalasi di: $InstallLog" -ForegroundColor Yellow
    exit $proc.ExitCode
}

Write-Host "[3/3] Memverifikasi Windows Service 'ArwanDisklessService'..." -ForegroundColor Cyan
$serviceName = "ArwanDisklessService"
$svc = $null
for ($i = 0; $i -lt 15; $i++) {
    $svc = Get-Service -Name $serviceName -ErrorAction SilentlyContinue
    if ($svc -and $svc.Status -eq "Running") { break }
    Start-Sleep -Seconds 1
}

if (-not $svc) {
    Write-Host "ERROR: Service '$serviceName' tidak terdaftar setelah instalasi MSI. Periksa log: $InstallLog" -ForegroundColor Red
    exit 1
}

if ($svc.Status -ne "Running") {
    Write-Host "ERROR: Service '$serviceName' terpasang tetapi statusnya '$($svc.Status)' (bukan Running). Periksa Event Viewer atau $InstallLog." -ForegroundColor Red
    exit 1
}

$cimSvc = Get-CimInstance -ClassName Win32_Service -Filter "Name='$serviceName'"
$startMode = if ($cimSvc) { $cimSvc.StartMode } else { "Unknown" }
if ($startMode -ne "Auto") {
    Write-Host "ERROR: StartMode service '$serviceName' adalah '$startMode' (seharusnya Auto / Automatic)." -ForegroundColor Red
    exit 1
}

$installBinDir = "C:\Program Files\ArwanDiskless\bin"
$consoleExe = Join-Path $installBinDir "arwan-diskless-console.exe"
$configToml = "C:\ProgramData\ArwanDiskless\config.toml"

Write-Host ""
Write-Host "===========================================" -ForegroundColor Green
Write-Host "INSTALL SUCCESS" -ForegroundColor Green
Write-Host "===========================================" -ForegroundColor Green
Write-Host "Service:    $serviceName"
Write-Host "Status:     $($svc.Status)"
Write-Host "StartType:  Automatic ($startMode)"
Write-Host "InstallDir: $installBinDir"
Write-Host "Config:     $configToml"
Write-Host "InstallLog: $InstallLog"
Write-Host ""
Write-Host "Cara membuka Console Management:"
Write-Host "  1. Start Menu -> Arwan Diskless -> Arwan Diskless Console"
Write-Host "  2. Atau jalankan: `"$consoleExe`""
Write-Host "===========================================" -ForegroundColor Green

if ($proc.ExitCode -eq 3010) {
    Write-Host "Catatan: Windows menandai reboot opsional (exit 3010), namun service sudah aktif berjalan." -ForegroundColor Yellow
}

exit 0
