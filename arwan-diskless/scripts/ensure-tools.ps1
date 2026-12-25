<#
.SYNOPSIS
  Checks and automatically installs all local Windows build prerequisites:
    - Visual Studio 2022 C++ Build Tools (MSVC linker link.exe)
    - Rust toolchain (stable + x86_64-pc-windows-msvc)
    - WiX Toolset v3 (candle.exe + light.exe)
    - Windows SDK Signing Tools (signtool.exe)
  Fully non-interactive (no Read-Host), idempotent, and PowerShell 5.1 / 7+ compatible.
  Detects reboot-required states cleanly and returns a structured result object.
#>
[CmdletBinding()]
param(
    [string]$BuildRoot = "C:\ArwanBuild",
    [string]$LogFile = "C:\ArwanBuild\build.log"
)

$ErrorActionPreference = "Stop"

function Write-ToolLog {
    param([string]$Message)
    $ts = (Get-Date).ToString("yyyy-MM-dd HH:mm:ss")
    $line = "[$ts] [ensure-tools] $Message"
    Add-Content -Path $LogFile -Value $line -Encoding UTF8
}

function Refresh-SessionPath {
    $machinePath = [Environment]::GetEnvironmentVariable("Path", "Machine")
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $combined = @($machinePath, $userPath) -join ";"
    $cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    if (Test-Path $cargoBin) {
        $combined = "$cargoBin;$combined"
    }
    $env:PATH = $combined
}

function Test-WindowsPendingReboot {
    $keys = @(
        "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending",
        "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired"
    )
    foreach ($k in $keys) {
        if (Test-Path $k) { return $true }
    }
    return $false
}

function Find-MsvcLinker {
    $pf86 = ${env:ProgramFiles(x86)}
    if ($pf86) {
        $vswhere = Join-Path $pf86 "Microsoft Visual Studio\Installer\vswhere.exe"
        if (Test-Path $vswhere) {
            $installPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
            if ($installPath -and (Test-Path $installPath)) {
                $linkExe = Get-ChildItem -Path (Join-Path $installPath "VC\Tools\MSVC") -Filter "link.exe" -Recurse -ErrorAction SilentlyContinue |
                    Where-Object { $_.FullName -like "*\Hostx64\x64\link.exe" } |
                    Select-Object -First 1
                if ($linkExe) { return $linkExe.FullName }
            }
        }
    }

    $roots = @($env:ProgramFiles, ${env:ProgramFiles(x86)}) | Where-Object { $_ -and (Test-Path $_) }
    foreach ($root in $roots) {
        $vsDir = Join-Path $root "Microsoft Visual Studio"
        if (Test-Path $vsDir) {
            $linkExe = Get-ChildItem -Path $vsDir -Filter "link.exe" -Recurse -ErrorAction SilentlyContinue |
                Where-Object { $_.FullName -like "*\Hostx64\x64\link.exe" } |
                Select-Object -First 1
            if ($linkExe) { return $linkExe.FullName }
        }
    }
    return $null
}

function Find-CargoExe {
    $cmd = Get-Command cargo.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $defaultCargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
    if (Test-Path $defaultCargo) { return $defaultCargo }
    return $null
}

function Find-WixBinDir {
    $candleCmd = Get-Command candle.exe -ErrorAction SilentlyContinue
    $lightCmd = Get-Command light.exe -ErrorAction SilentlyContinue
    if ($candleCmd -and $lightCmd) {
        return (Split-Path $candleCmd.Source -Parent)
    }

    $candidates = @()
    if ($env:WIX) {
        $candidates += (Join-Path $env:WIX "bin")
        $candidates += $env:WIX
    }

    $pf86 = ${env:ProgramFiles(x86)}
    if ($pf86) {
        $v311 = Join-Path $pf86 "WiX Toolset v3.11\bin"
        if (Test-Path $v311) { $candidates += $v311 }

        $wixDirs = Get-ChildItem -Path $pf86 -Directory -Filter "WiX Toolset v3*" -ErrorAction SilentlyContinue |
            Sort-Object Name -Descending
        foreach ($d in $wixDirs) {
            $candidates += (Join-Path $d.FullName "bin")
        }
    }

    $localPortable = Join-Path $BuildRoot "tools\wix314"
    $candidates += $localPortable

    foreach ($dir in $candidates) {
        if ($dir -and (Test-Path (Join-Path $dir "candle.exe")) -and (Test-Path (Join-Path $dir "light.exe"))) {
            return $dir
        }
    }
    return $null
}

function Find-SignToolExe {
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
                $x64Tool = Join-Path $v.FullName "x64\signtool.exe"
                if (Test-Path $x64Tool) { return $x64Tool }
            }
            $directTool = Join-Path $kitsBin "x64\signtool.exe"
            if (Test-Path $directTool) { return $directTool }
        }
    }
    return $null
}

function Invoke-DownloadFile {
    param(
        [string]$Url,
        [string]$Destination
    )
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Write-ToolLog "Downloading $Url -> $Destination"
    Invoke-WebRequest -Uri $Url -OutFile $Destination -UseBasicParsing
}

$toolsDir = Join-Path $BuildRoot "tools"
$tempDir = Join-Path $BuildRoot "tmp"
New-Item -ItemType Directory -Force -Path $BuildRoot, $toolsDir, $tempDir | Out-Null

Refresh-SessionPath

$needsReboot = $false
$installedSomething = $false
$hasWinget = $null -ne (Get-Command winget.exe -ErrorAction SilentlyContinue)
$hasChoco = $null -ne (Get-Command choco.exe -ErrorAction SilentlyContinue)

# ------------------------------------------------------------------
# 1. Visual Studio C++ Build Tools (required for x86_64-pc-windows-msvc)
# ------------------------------------------------------------------
$msvcPath = Find-MsvcLinker
if ($msvcPath) {
    Write-ToolLog "MSVC C++ Build Tools already installed: $msvcPath"
} else {
    Write-ToolLog "MSVC C++ Build Tools not found. Installing silently..."
    $installedSomething = $true
    $vsInstallerExit = -1

    if ($hasWinget) {
        Write-ToolLog "Installing Microsoft.VisualStudio.2022.BuildTools via winget..."
        $vsArgStr = 'install --id Microsoft.VisualStudio.2022.BuildTools --exact --silent --accept-package-agreements --accept-source-agreements --override "--quiet --wait --norestart --nocache --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"'
        $proc = Start-Process -FilePath "winget.exe" -ArgumentList $vsArgStr -Wait -PassThru -NoNewWindow
        $vsInstallerExit = $proc.ExitCode
        Write-ToolLog "winget Visual Studio Build Tools exit code: $vsInstallerExit"
    }

    Refresh-SessionPath
    $msvcPath = Find-MsvcLinker

    if (-not $msvcPath -and $vsInstallerExit -ne 3010 -and $vsInstallerExit -ne 1641) {
        $vsExe = Join-Path $tempDir "vs_buildtools.exe"
        Invoke-DownloadFile -Url "https://aka.ms/vs/17/release/vs_buildtools.exe" -Destination $vsExe
        $proc = Start-Process -FilePath $vsExe -ArgumentList "--quiet --wait --norestart --nocache --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended" -Wait -PassThru -NoNewWindow
        $vsInstallerExit = $proc.ExitCode
        Write-ToolLog "vs_buildtools.exe exit code: $vsInstallerExit"
    }

    if ($vsInstallerExit -eq 3010 -or $vsInstallerExit -eq 1641) {
        Write-ToolLog "Visual Studio C++ Build Tools requested system reboot (exit $vsInstallerExit)."
        $needsReboot = $true
    }

    Refresh-SessionPath
    $msvcPath = Find-MsvcLinker
    if (-not $msvcPath -and -not $needsReboot) {
        if (Test-WindowsPendingReboot) {
            $needsReboot = $true
        } else {
            throw "Gagal memasang Visual Studio C++ Build Tools (link.exe tidak ditemukan). Lihat detail di $LogFile atau pasang 'Desktop development with C++' / Visual Studio 2022 Build Tools secara manual."
        }
    }
}

# ------------------------------------------------------------------
# 2. Rust Toolchain (stable + x86_64-pc-windows-msvc)
# ------------------------------------------------------------------
$cargoExe = Find-CargoExe
if ($cargoExe) {
    Write-ToolLog "Rust Cargo already installed: $cargoExe"
} else {
    Write-ToolLog "Rust toolchain not found. Installing rustup silently..."
    $installedSomething = $true
    $rustupInit = Join-Path $tempDir "rustup-init.exe"
    Invoke-DownloadFile -Url "https://win.rustup.rs/x86_64" -Destination $rustupInit
    $proc = Start-Process -FilePath $rustupInit -ArgumentList "-y --default-toolchain stable --default-host x86_64-pc-windows-msvc --profile default" -Wait -PassThru -NoNewWindow
    Write-ToolLog "rustup-init.exe exit code: $($proc.ExitCode)"
    if ($proc.ExitCode -ne 0) {
        throw "Gagal memasang Rust toolchain (exit code $($proc.ExitCode)). Periksa koneksi internet dan lihat $LogFile."
    }
    Refresh-SessionPath
    $cargoExe = Find-CargoExe
    if (-not $cargoExe) {
        throw "Rust sudah di-install namun cargo.exe belum ditemukan di PATH. Coba reboot lalu jalankan ulang .\build-release.ps1."
    }
}

$cargoBinDir = Split-Path $cargoExe -Parent
if ($env:PATH -notlike "*$cargoBinDir*") {
    $env:PATH = "$cargoBinDir;$env:PATH"
}

$rustupExe = Join-Path $cargoBinDir "rustup.exe"
if (Test-Path $rustupExe) {
    Write-ToolLog "Ensuring Rust target x86_64-pc-windows-msvc..."
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $targetOut = & $rustupExe target add x86_64-pc-windows-msvc 2>&1
        $rustupExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $prevEap
    }
    $targetOut | ForEach-Object { Write-ToolLog "rustup: $_" }
    if ($rustupExit -ne 0) {
        throw "Gagal menambahkan target Rust x86_64-pc-windows-msvc. Lihat $LogFile."
    }
}

# ------------------------------------------------------------------
# 3. WiX Toolset v3 (candle.exe + light.exe)
# ------------------------------------------------------------------
$wixBinDir = Find-WixBinDir
if ($wixBinDir) {
    Write-ToolLog "WiX Toolset v3 already installed: $wixBinDir"
} else {
    Write-ToolLog "WiX Toolset v3 not found. Installing WiX v3.14.1 binaries..."
    $installedSomething = $true

    if ($hasChoco) {
        Write-ToolLog "Attempting WiX v3.14.1 installation via Chocolatey..."
        $prevEap = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        try {
            $chocoOut = & choco.exe install wixtoolset --version 3.14.1 --no-progress -y 2>&1
        } finally {
            $ErrorActionPreference = $prevEap
        }
        $chocoOut | ForEach-Object { Write-ToolLog "choco-wix: $_" }
        Refresh-SessionPath
        $wixBinDir = Find-WixBinDir
    }

    if (-not $wixBinDir) {
        # Direct official WiX v3.14.1 binaries archive (works cleanly on Windows 11 without requiring .NET 3.5)
        $wixZip = Join-Path $tempDir "wix314-binaries.zip"
        $wixDest = Join-Path $toolsDir "wix314"
        Invoke-DownloadFile -Url "https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip" -Destination $wixZip
        New-Item -ItemType Directory -Force -Path $wixDest | Out-Null
        Expand-Archive -Path $wixZip -DestinationPath $wixDest -Force
        Write-ToolLog "Extracted official WiX v3.14.1 binaries to $wixDest"
        $wixBinDir = Find-WixBinDir
    }

    if (-not $wixBinDir) {
        throw "Gagal memasang WiX Toolset v3 (candle.exe / light.exe tidak ditemukan). Periksa koneksi ke github.com dan lihat $LogFile."
    }
}

if ($env:PATH -notlike "*$wixBinDir*") {
    $env:PATH = "$wixBinDir;$env:PATH"
}

# ------------------------------------------------------------------
# 4. Windows SDK Signing Tools (signtool.exe)
# ------------------------------------------------------------------
$signToolExe = Find-SignToolExe
if ($signToolExe) {
    Write-ToolLog "Windows SDK signtool.exe already installed: $signToolExe"
} else {
    Write-ToolLog "Windows SDK signtool.exe not found. Installing Windows SDK silently..."
    $installedSomething = $true
    $sdkExit = -1

    if ($hasWinget) {
        Write-ToolLog "Installing Microsoft.WindowsSDK.10.0.22621 via winget..."
        $sdkArgStr = "install --id Microsoft.WindowsSDK.10.0.22621 --exact --silent --accept-package-agreements --accept-source-agreements"
        $proc = Start-Process -FilePath "winget.exe" -ArgumentList $sdkArgStr -Wait -PassThru -NoNewWindow
        $sdkExit = $proc.ExitCode
        Write-ToolLog "winget Windows SDK exit code: $sdkExit"
    }

    Refresh-SessionPath
    $signToolExe = Find-SignToolExe

    if (-not $signToolExe -and $sdkExit -ne 3010 -and $sdkExit -ne 1641) {
        $sdkSetup = Join-Path $tempDir "winsdksetup.exe"
        Invoke-DownloadFile -Url "https://go.microsoft.com/fwlink/?linkid=2237387" -Destination $sdkSetup
        $proc = Start-Process -FilePath $sdkSetup -ArgumentList "/features OptionId.SigningTools /quiet /norestart" -Wait -PassThru -NoNewWindow
        $sdkExit = $proc.ExitCode
        Write-ToolLog "winsdksetup.exe exit code: $sdkExit"
    }

    if ($sdkExit -eq 3010 -or $sdkExit -eq 1641) {
        Write-ToolLog "Windows SDK installer requested system reboot (exit $sdkExit)."
        $needsReboot = $true
    }

    Refresh-SessionPath
    $signToolExe = Find-SignToolExe
    if (-not $signToolExe -and -not $needsReboot) {
        if (Test-WindowsPendingReboot) {
            $needsReboot = $true
        } else {
            throw "Gagal memasang Windows SDK (signtool.exe tidak ditemukan). Pasang 'Windows 10/11 SDK - Signing Tools' lalu jalankan ulang .\build-release.ps1. Detail di $LogFile."
        }
    }
}

if ($installedSomething -and (-not $needsReboot) -and (Test-WindowsPendingReboot) -and ((-not $msvcPath) -or (-not $signToolExe))) {
    $needsReboot = $true
}

[PSCustomObject]@{
    NeedsReboot  = $needsReboot
    MsvcLinker   = $msvcPath
    CargoExe     = $cargoExe
    WixBinDir    = $wixBinDir
    SignToolExe  = $signToolExe
}
