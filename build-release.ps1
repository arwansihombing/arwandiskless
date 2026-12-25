<#
.SYNOPSIS
  Root repository launcher for Arwan Diskless one-command local release build.
  Delegates directly to arwan-diskless\build-release.ps1 so you can run
  .\build-release.ps1 from either the repository root or the arwan-diskless folder.
#>
[CmdletBinding()]
param(
    [switch]$ResetState
)

$ErrorActionPreference = "Stop"
$targetScript = Join-Path $PSScriptRoot "arwan-diskless\build-release.ps1"

if (-not (Test-Path $targetScript)) {
    Write-Host "ERROR: Skrip utama tidak ditemukan di: $targetScript" -ForegroundColor Red
    Write-Host "Pastikan Anda menjalankan skrip ini dari root repositori Arwan Diskless." -ForegroundColor Yellow
    exit 1
}

if ($ResetState) {
    & $targetScript -ResetState
} else {
    & $targetScript
}

exit $LASTEXITCODE
