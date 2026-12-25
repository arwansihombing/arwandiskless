<#
.SYNOPSIS
  One-command, idempotent, non-interactive local release build + self-signed
  code signing + WiX v3 MSI packaging + Authenticode verification for Arwan Diskless.

  Output: C:\ArwanBuild\output\arwan-diskless-server.msi
  Log:    C:\ArwanBuild\build.log
  State:  C:\ArwanBuild\state.json (automatic reboot resume support)
#>
[CmdletBinding()]
param(
    [switch]$ResetState
)

$ErrorActionPreference = "Stop"

$BuildRoot = "C:\ArwanBuild"
$OutputDir = Join-Path $BuildRoot "output"
$SigningDir = Join-Path $BuildRoot "signing"
$LogFile = Join-Path $BuildRoot "build.log"
$StateFile = Join-Path $BuildRoot "state.json"
$FinalMsiPath = Join-Path $OutputDir "arwan-diskless-server.msi"

$WorkspaceRoot = $PSScriptRoot
$ScriptsDir = Join-Path $WorkspaceRoot "scripts"

function Write-BuildLog {
    param([string]$Message)
    $ts = (Get-Date).ToString("yyyy-MM-dd HH:mm:ss")
    Add-Content -Path $LogFile -Value "[$ts] [build-release] $Message" -Encoding UTF8
}

function Test-IsAdministrator {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Save-BuildState {
    param(
        [int]$LastCompletedStep,
        [bool]$RebootRequired,
        [string]$StatusMessage
    )
    $stateObj = [ordered]@{
        lastCompletedStep = $LastCompletedStep
        rebootRequired    = $RebootRequired
        statusMessage     = $StatusMessage
        updatedAtUtc      = (Get-Date).ToUniversalTime().ToString("o")
        workspaceRoot     = $WorkspaceRoot
        outputMsi         = $FinalMsiPath
    }
    $stateObj | ConvertTo-Json -Depth 5 | Set-Content -Path $StateFile -Encoding UTF8
}

function Load-BuildState {
    if (-not (Test-Path $StateFile)) { return $null }
    try {
        return (Get-Content -Path $StateFile -Raw -Encoding UTF8 | ConvertFrom-Json)
    } catch {
        return $null
    }
}

# Ensure C:\ArwanBuild directories exist before writing logs
New-Item -ItemType Directory -Force -Path $BuildRoot, $OutputDir, $SigningDir | Out-Null

if ($ResetState -and (Test-Path $StateFile)) {
    Remove-Item -Force $StateFile
}

Write-BuildLog "============================================================"
Write-BuildLog "Starting Arwan Diskless local release build (Workspace: $WorkspaceRoot)"

if (-not (Test-IsAdministrator)) {
    $msg = "Skrip ini harus dijalankan dari PowerShell Administrator (Run as Administrator) agar instalasi tools dan pemasangan sertifikat ke LocalMachine\Root bisa berjalan otomatis."
    Write-BuildLog "ERROR: $msg"
    Write-Host ""
    Write-Host "ERROR: $msg" -ForegroundColor Red
    exit 1
}

$prevState = Load-BuildState
if ($prevState -and $prevState.rebootRequired) {
    Write-BuildLog "Resuming build after reboot (previous state: step $($prevState.lastCompletedStep))."
    Write-Host "Melanjutkan proses build setelah reboot..." -ForegroundColor Cyan
}

$currentStep = "Initialization"
Push-Location $WorkspaceRoot

try {
    # ==================================================================
    # [1/7] Checking prerequisites
    # ==================================================================
    $currentStep = "[1/7] Checking prerequisites"
    Write-Host -NoNewline "[1/7] Checking prerequisites... "
    $tools = & (Join-Path $ScriptsDir "ensure-tools.ps1") -BuildRoot $BuildRoot -LogFile $LogFile

    if ($tools.NeedsReboot) {
        Save-BuildState -LastCompletedStep 0 -RebootRequired $true -StatusMessage "Reboot required after installing Visual Studio Build Tools or Windows SDK."
        Write-Host "REBOOT REQUIRED" -ForegroundColor Yellow
        Write-Host ""
        Write-Host "Reboot diperlukan. Setelah reboot, jalankan ulang .\build-release.ps1 — skrip akan lanjut dari langkah terakhir." -ForegroundColor Yellow
        Write-Host "Log lengkap: $LogFile" -ForegroundColor DarkGray
        Write-BuildLog "Paused cleanly: reboot required before continuing."
        exit 3010
    }

    Save-BuildState -LastCompletedStep 1 -RebootRequired $false -StatusMessage "Prerequisites verified"
    Write-Host "OK" -ForegroundColor Green

    # Ensure discovered tools are active in current session PATH
    $cargoDir = Split-Path $tools.CargoExe -Parent
    if ($env:PATH -notlike "*$cargoDir*") { $env:PATH = "$cargoDir;$env:PATH" }
    if ($env:PATH -notlike "*$($tools.WixBinDir)*") { $env:PATH = "$($tools.WixBinDir);$env:PATH" }

    # ==================================================================
    # [2/7] Ensuring self-signed certificate
    # ==================================================================
    $currentStep = "[2/7] Ensuring self-signed certificate"
    Write-Host -NoNewline "[2/7] Ensuring self-signed certificate... "
    $cert = & (Join-Path $ScriptsDir "ensure-cert.ps1") `
        -SigningDir $SigningDir `
        -Subject "CN=Arwan Diskless Dev (TEST ONLY)" `
        -LogFile $LogFile

    Save-BuildState -LastCompletedStep 2 -RebootRequired $false -StatusMessage "Certificate ready ($($cert.Thumbprint))"
    Write-Host "OK ($($cert.Subject))" -ForegroundColor Green

    # ==================================================================
    # [3/7] Building Rust workspace (release)
    # ==================================================================
    $currentStep = "[3/7] Building Rust workspace (release)"
    Write-Host -NoNewline "[3/7] Building Rust workspace (release)... "
    Write-BuildLog "Running: cargo build --release --workspace --target x86_64-pc-windows-msvc"

    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $cargoOut = & $tools.CargoExe build --release --workspace --target x86_64-pc-windows-msvc 2>&1
        $cargoExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $prevEap
    }
    $cargoOut | ForEach-Object { Write-BuildLog "cargo: $_" }
    if ($cargoExit -ne 0) {
        throw "Kompilasi Rust gagal (exit code $cargoExit). Kode Rust TIDAK diubah otomatis. Lihat detail error kompilasi di $LogFile lalu laporkan errornya."
    }

    $targetReleaseDir = Join-Path $WorkspaceRoot "target\x86_64-pc-windows-msvc\release"
    $stdReleaseDir = Join-Path $WorkspaceRoot "target\release"
    New-Item -ItemType Directory -Force -Path $stdReleaseDir | Out-Null

    $exeNames = @(
        "arwan-diskless-service.exe",
        "arwan-diskless-console.exe",
        "arwan-image-tool.exe"
    )
    $stagedExes = @()
    foreach ($name in $exeNames) {
        $src = Join-Path $targetReleaseDir $name
        $dst = Join-Path $stdReleaseDir $name
        if (-not (Test-Path $src)) {
            throw "Binary hasil kompilasi tidak ditemukan: $src"
        }
        Copy-Item -Path $src -Destination $dst -Force
        $stagedExes += $dst
    }

    Save-BuildState -LastCompletedStep 3 -RebootRequired $false -StatusMessage "Rust release binaries compiled"
    Write-Host "OK" -ForegroundColor Green

    # ==================================================================
    # [4/7] Signing EXE files
    # ==================================================================
    $currentStep = "[4/7] Signing EXE files"
    Write-Host -NoNewline "[4/7] Signing EXE files... "
    $signExeRes = & (Join-Path $ScriptsDir "sign-artifacts.ps1") `
        -Files $stagedExes `
        -PfxPath $cert.PfxPath `
        -PasswordFile $cert.PasswordFile `
        -SignToolExe $tools.SignToolExe `
        -TimestampUrl "http://timestamp.digicert.com" `
        -LogFile $LogFile

    # Immediately verify signed EXEs before packaging them into MSI
    $null = & (Join-Path $ScriptsDir "verify-signature.ps1") -Files $stagedExes -LogFile $LogFile

    Save-BuildState -LastCompletedStep 4 -RebootRequired $false -StatusMessage "Signed $($signExeRes.SignedCount) EXE binaries"
    Write-Host "OK ($($signExeRes.SignedCount) files)" -ForegroundColor Green

    # ==================================================================
    # [5/7] Building MSI via WiX Toolset v3 (candle.exe + light.exe)
    # ==================================================================
    $currentStep = "[5/7] Building MSI via WiX"
    Write-Host -NoNewline "[5/7] Building MSI via WiX... "

    $distDir = Join-Path $WorkspaceRoot "dist"
    New-Item -ItemType Directory -Force -Path $distDir | Out-Null
    $wixObj = Join-Path $distDir "main.wixobj"
    $localMsi = Join-Path $distDir "arwan-diskless-server.msi"

    $candleExe = Join-Path $tools.WixBinDir "candle.exe"
    $lightExe = Join-Path $tools.WixBinDir "light.exe"

    Write-BuildLog "Running candle.exe: $candleExe -arch x64 -ext WixUtilExtension -out $wixObj wix\main.wxs"
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $candleOut = & $candleExe -arch x64 -ext WixUtilExtension -out $wixObj "wix\main.wxs" 2>&1
        $candleExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $prevEap
    }
    $candleOut | ForEach-Object { Write-BuildLog "candle: $_" }
    if ($candleExit -ne 0) {
        throw "WiX candle.exe gagal (exit code $candleExit). Periksa wix\main.wxs dan log lengkap di $LogFile."
    }

    Write-BuildLog "Running light.exe: $lightExe -ext WixUtilExtension -out $localMsi $wixObj"
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $lightOut = & $lightExe -ext WixUtilExtension -out $localMsi $wixObj 2>&1
        $lightExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $prevEap
    }
    $lightOut | ForEach-Object { Write-BuildLog "light: $_" }
    if ($lightExit -ne 0) {
        throw "WiX light.exe gagal (exit code $lightExit). Periksa log lengkap di $LogFile."
    }

    Copy-Item -Path $localMsi -Destination $FinalMsiPath -Force
    Save-BuildState -LastCompletedStep 5 -RebootRequired $false -StatusMessage "MSI packaged to $FinalMsiPath"
    Write-Host "OK" -ForegroundColor Green

    # ==================================================================
    # [6/7] Signing MSI
    # ==================================================================
    $currentStep = "[6/7] Signing MSI"
    Write-Host -NoNewline "[6/7] Signing MSI... "
    $null = & (Join-Path $ScriptsDir "sign-artifacts.ps1") `
        -Files @($FinalMsiPath) `
        -PfxPath $cert.PfxPath `
        -PasswordFile $cert.PasswordFile `
        -SignToolExe $tools.SignToolExe `
        -TimestampUrl "http://timestamp.digicert.com" `
        -LogFile $LogFile

    Save-BuildState -LastCompletedStep 6 -RebootRequired $false -StatusMessage "MSI signed"
    Write-Host "OK" -ForegroundColor Green

    # ==================================================================
    # [7/7] Verifying signature
    # ==================================================================
    $currentStep = "[7/7] Verifying signature"
    Write-Host -NoNewline "[7/7] Verifying signature... "
    $verifyRes = & (Join-Path $ScriptsDir "verify-signature.ps1") `
        -Files @($FinalMsiPath) `
        -LogFile $LogFile

    $msiSig = $verifyRes | Select-Object -First 1
    Save-BuildState -LastCompletedStep 7 -RebootRequired $false -StatusMessage "BUILD SUCCESS ($FinalMsiPath)"
    Write-Host "OK (Status: $($msiSig.Status))" -ForegroundColor Green

    $msiSizeMb = [Math]::Round(((Get-Item $FinalMsiPath).Length / 1MB), 1)
    Write-BuildLog "BUILD SUCCESS: $FinalMsiPath ($msiSizeMb MB) Signer=$($msiSig.Signer) Status=$($msiSig.Status)"

    Write-Host ""
    Write-Host "===========================================" -ForegroundColor Green
    Write-Host "BUILD SUCCESS" -ForegroundColor Green
    Write-Host "===========================================" -ForegroundColor Green
    Write-Host "MSI:    $FinalMsiPath"
    Write-Host "Size:   $msiSizeMb MB"
    Write-Host "Signer: $($msiSig.Signer)"
    Write-Host "Status: $($msiSig.Status)"
    Write-Host ""
    Write-Host "Next: Install with:"
    Write-Host "  .\arwan-diskless\install-server.ps1"
    Write-Host "===========================================" -ForegroundColor Green
    exit 0
}
catch {
    Write-Host "FAILED" -ForegroundColor Red
    $errMsg = $_.Exception.Message
    Write-BuildLog "FAILED at $currentStep : $errMsg"
    Write-Host ""
    Write-Host "===========================================" -ForegroundColor Red
    Write-Host "BUILD FAILED at $currentStep" -ForegroundColor Red
    Write-Host "===========================================" -ForegroundColor Red
    Write-Host "Reason: $errMsg" -ForegroundColor Yellow
    Write-Host "Log:    $LogFile" -ForegroundColor DarkGray
    Write-Host "===========================================" -ForegroundColor Red
    exit 1
}
finally {
    Pop-Location
}
