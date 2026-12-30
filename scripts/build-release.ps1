<#
.SYNOPSIS
    Build the release executable for PulseClicker.

.PARAMETER CopyTo
    Optional destination file path to copy the compiled executable to.

.PARAMETER SkipTests
    Skip running `cargo test` before building the release binary.

.EXAMPLE
    .\scripts\build-release.ps1

.EXAMPLE
    .\scripts\build-release.ps1 -CopyTo "C:\Users\hutianxiang\Desktop\xiazai\连点器.exe" -SkipTests
#>
[CmdletBinding()]
param(
    [Parameter()]
    [string]$CopyTo,

    [Parameter()]
    [switch]$SkipTests
)

$ErrorActionPreference = "Stop"

$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if ((Test-Path $cargoBin) -and -not (($env:PATH -split ";") -contains $cargoBin)) {
    $env:PATH = "$cargoBin;$env:PATH"
}

$repoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $repoRoot
try {
    if (-not $SkipTests) {
        Write-Host "==> Running cargo test..." -ForegroundColor Cyan
        cargo test
        if ($LASTEXITCODE -ne 0) {
            throw "cargo test failed with exit code $LASTEXITCODE"
        }
    }

    Write-Host "==> Building release binary..." -ForegroundColor Cyan
    cargo build --release
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release failed with exit code $LASTEXITCODE"
    }

    $exePath = Join-Path $repoRoot "target\release\pulse-clicker.exe"
    if (-not (Test-Path $exePath)) {
        throw "Expected release binary not found at $exePath"
    }

    $fileInfo = Get-Item $exePath
    $sizeMb = [Math]::Round($fileInfo.Length / 1MB, 2)
    $sha256 = (Get-FileHash -Path $exePath -Algorithm SHA256).Hash.ToLowerInvariant()

    Write-Host ""
    Write-Host "Build succeeded:" -ForegroundColor Green
    Write-Host "  Path   : $($fileInfo.FullName)"
    Write-Host "  Size   : $sizeMb MB ($($fileInfo.Length) bytes)"
    Write-Host "  SHA256 : $sha256"

    if (-not [string]::IsNullOrWhiteSpace($CopyTo)) {
        $destDir = Split-Path -Parent $CopyTo
        if (-not [string]::IsNullOrWhiteSpace($destDir) -and -not (Test-Path $destDir)) {
            New-Item -ItemType Directory -Path $destDir -Force | Out-Null
        }
        Copy-Item -Path $exePath -Destination $CopyTo -Force
        Write-Host "  Copied : $CopyTo" -ForegroundColor Green
    }
}
finally {
    Pop-Location
}
