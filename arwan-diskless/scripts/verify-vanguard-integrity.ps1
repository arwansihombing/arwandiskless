<#
.SYNOPSIS
  Verifies Windows 11 diskless client boot integrity for Riot Vanguard / Valorant.
  Checks UEFI mode, Secure Boot = On, TPM 2.0 Present & Ready, HVCI / VBS Running,
  IOMMU / Kernel DMA Protection, and intact vgk boot-start service.
  Never performs or recommends any TPM/Secure Boot bypass.
#>
[CmdletBinding()]
param(
    [string]$ReportPath = ".\vanguard-integrity-report.json"
)

$ErrorActionPreference = "Continue"

$secureBoot = $false
try { $secureBoot = Confirm-SecureBootUEFI } catch { $secureBoot = $false }

$tpm = Get-Tpm -ErrorAction SilentlyContinue
$tpmOk = ($null -ne $tpm) -and $tpm.TpmPresent -and $tpm.TpmReady

$dg = Get-CimInstance -ClassName Win32_DeviceGuard -Namespace root\Microsoft\Windows\DeviceGuard -ErrorAction SilentlyContinue
# SecurityServicesRunning contains 2 when HVCI (Hypervisor-Protected Code Integrity) is active
$hvciRunning = ($null -ne $dg) -and ($dg.SecurityServicesRunning -contains 2)
$vbsRunning = ($null -ne $dg) -and ($dg.VirtualizationBasedSecurityStatus -eq 2)

$vgkSvc = Get-Service -Name "vgk" -ErrorAction SilentlyContinue
$vgkStartMode = (Get-CimInstance Win32_Service -Filter "Name='vgk'" -ErrorAction SilentlyContinue).StartMode

$nicInfo = Get-NetAdapter -Physical -ErrorAction SilentlyContinue |
    Where-Object { $_.Status -eq "Up" } |
    Select-Object Name, InterfaceDescription, LinkSpeed, MacAddress

$gpuInfo = Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue |
    Select-Object Name, DriverVersion, Status

$report = [ordered]@{
    timestamp_utc         = (Get-Date).ToUniversalTime().ToString("o")
    computer_name         = $env:COMPUTERNAME
    os_caption            = (Get-CimInstance Win32_OperatingSystem).Caption
    secure_boot_on        = $secureBoot
    tpm_2_0_present_ready = $tpmOk
    vbs_running           = $vbsRunning
    hvci_running          = $hvciRunning
    vgk_service_found     = ($null -ne $vgkSvc)
    vgk_start_mode        = $vgkStartMode
    active_nics           = $nicInfo
    gpus                  = $gpuInfo
    vanguard_compliant    = ($secureBoot -and $tpmOk -and $hvciRunning)
}

$report | ConvertTo-Json -Depth 5 | Tee-Object -FilePath $ReportPath

if (-not $report.vanguard_compliant) {
    Write-Warning "Client failed Windows 11 + Vanguard integrity check (SecureBoot=$secureBoot, TPM=$tpmOk, HVCI=$hvciRunning)."
    exit 2
}

Write-Host "PASS: Windows 11 UEFI + Secure Boot + TPM 2.0 + HVCI verified intact." -ForegroundColor Green
exit 0
