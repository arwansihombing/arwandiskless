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
        if ($LASTEXITCODE -ne 0) { throw "cargo test failed with exit code $LASTEXITCODE" }
    }

    Write-Host "=== 3. Building release binaries (service, console, image-tool) ===" -ForegroundColor Cyan
    cargo build --release --workspace --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }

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

    if (-not (Get-Command candle.exe -ErrorAction SilentlyContinue)) {
        $candidateBins = @()
        if ($env:WIX) {
            $candidateBins += (Join-Path $env:WIX "bin")
        }
        $pf86 = ${env:ProgramFiles(x86)}
        if ($pf86) {
            $foundWix = Get-ChildItem -Path $pf86 -Directory -Filter "WiX Toolset v3*" -ErrorAction SilentlyContinue |
                Sort-Object Name -Descending
            foreach ($dir in $foundWix) {
                $candidateBins += (Join-Path $dir.FullName "bin")
            }
        }
        foreach ($binDir in $candidateBins) {
            if (Test-Path (Join-Path $binDir "candle.exe")) {
                $env:PATH = "$binDir;$env:PATH"
                break
            }
        }
    }

    if (Get-Command candle.exe -ErrorAction SilentlyContinue) {
        candle.exe -arch x64 -ext WixUtilExtension -out $WixObj "wix\main.wxs"
        if ($LASTEXITCODE -ne 0) { throw "candle.exe failed with exit code $LASTEXITCODE" }
        light.exe -ext WixUtilExtension -out $MsiOut $WixObj
        if ($LASTEXITCODE -ne 0) { throw "light.exe failed with exit code $LASTEXITCODE" }
    } elseif (Get-Command cargo-wix -ErrorAction SilentlyContinue) {
        cargo wix --nocapture --no-build --output $MsiOut
        if ($LASTEXITCODE -ne 0) { throw "cargo-wix failed with exit code $LASTEXITCODE" }
    } else {
        throw "WiX Toolset v3 (candle.exe/light.exe) or cargo-wix is required in PATH."
    }

    Write-Host "Build succeeded: $MsiOut" -ForegroundColor Green
    Get-FileHash -Algorithm SHA256 $MsiOut | Format-Table -AutoSize
}
finally {
    Pop-Location
}
