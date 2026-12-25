<#
.SYNOPSIS
  Builds the Arwan Diskless Rust workspace for x86_64-pc-windows-msvc and packages
  arwan-diskless-server.msi using WiX Toolset v3 (candle.exe + light.exe / cargo-wix).
#>
[CmdletBinding()]
param(
    [switch]$SkipTests,
    [string]$OutDir = "dist"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
Push-Location $RepoRoot

try {
    Write-Host "=== 1. Verifying Rust toolchain (x86_64-pc-windows-msvc) ===" -ForegroundColor Cyan
    rustc --version
    cargo --version

    if (-not $SkipTests) {
        Write-Host "=== 2. Running workspace unit tests ===" -ForegroundColor Cyan
        cargo test --workspace
    }

    Write-Host "=== 3. Building release binaries (service, console, image-tool) ===" -ForegroundColor Cyan
    cargo build --release --workspace --target x86_64-pc-windows-msvc

    $TargetRel = Join-Path $RepoRoot "target\x86_64-pc-windows-msvc\release"
    $StdRel = Join-Path $RepoRoot "target\release"
    New-Item -ItemType Directory -Force -Path $StdRel | Out-Null
    foreach ($bin in @("arwan-diskless-service.exe", "arwan-diskless-console.exe", "arwan-image-tool.exe")) {
        Copy-Item -Force (Join-Path $TargetRel $bin) (Join-Path $StdRel $bin)
    }

    Write-Host "=== 4. Packaging arwan-diskless-server.msi via WiX Toolset v3 ===" -ForegroundColor Cyan
    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
    $WixObj = Join-Path $OutDir "main.wixobj"
    $MsiOut = Join-Path $OutDir "arwan-diskless-server.msi"

    if (-not (Get-Command candle.exe -ErrorAction SilentlyContinue) -and $env:WIX) {
        $wixBin = Join-Path $env:WIX "bin"
        if (Test-Path $wixBin) {
            $env:PATH = "$wixBin;$env:PATH"
        }
    }

    if (Get-Command candle.exe -ErrorAction SilentlyContinue) {
        candle.exe -arch x64 -ext WixUtilExtension -out $WixObj "wix\main.wxs"
        light.exe -ext WixUtilExtension -out $MsiOut $WixObj
    } elseif (Get-Command cargo-wix -ErrorAction SilentlyContinue) {
        cargo wix --nocapture --no-build --output $MsiOut
    } else {
        throw "WiX Toolset v3 (candle.exe/light.exe) or cargo-wix is required in PATH."
    }

    Write-Host "Build succeeded: $MsiOut" -ForegroundColor Green
    Get-FileHash -Algorithm SHA256 $MsiOut | Format-Table -AutoSize
}
finally {
    Pop-Location
}
