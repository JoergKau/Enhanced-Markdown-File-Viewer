<#
.SYNOPSIS
    Builds and packages MD-Viewer for Windows.

.DESCRIPTION
    Builds the release binary (target\release\md_viewer.exe) and can install
    the app for the current user or create a distributable zip archive under
    dist\.

.PARAMETER Install
    Build, then install into %LOCALAPPDATA%\Programs\MD-Viewer (Start Menu
    shortcut and per-user "Open with MD-Viewer" registration).

.PARAMETER Package
    Build and create dist\md-viewer-<version>-windows-<arch>.zip plus a
    .sha256 checksum file.

.PARAMETER Uninstall
    Remove the per-user installation (no build is performed).

.PARAMETER Help
    Show this help.

.EXAMPLE
    .\build_windows.ps1
    .\build_windows.ps1 -Install
    .\build_windows.ps1 -Package
    .\build_windows.ps1 -Uninstall

.NOTES
    PowerShell may block local scripts; run
    "powershell -ExecutionPolicy Bypass -File .\build_windows.ps1 -Install".
#>
[CmdletBinding()]
param(
    [switch]$Install,
    [switch]$Package,
    [switch]$Uninstall,
    [switch]$Help
)

$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot

$AppName   = 'MD-Viewer'
$CrateName = 'md_viewer'
$ExeName   = 'MD-Viewer.exe'

if ($Help) {
    @'
Builds and packages MD-Viewer for Windows.

Usage:
  .\build_windows.ps1                 Build target\release\md_viewer.exe
  .\build_windows.ps1 -Install        Build and install for the current user
  .\build_windows.ps1 -Package        Build and create dist\md-viewer-<version>-windows-<arch>.zip
  .\build_windows.ps1 -Uninstall      Remove the per-user installation
  .\build_windows.ps1 -Help           Show this help

If PowerShell blocks local scripts, run:
  powershell -ExecutionPolicy Bypass -File .\build_windows.ps1 -Install
'@ | Write-Host
    exit 0
}

if ($Uninstall) {
    & (Join-Path $PSScriptRoot 'install_windows.ps1') -Uninstall
    exit 0
}

# Single source of truth for the version.
$versionLine = Select-String -Path 'Cargo.toml' -Pattern '^version\s*=\s*"([^"]+)"' |
    Select-Object -First 1
if (-not $versionLine) {
    throw "Cannot read the package version from Cargo.toml"
}
$Version = $versionLine.Matches[0].Groups[1].Value

# Host architecture from rustc ("x86_64-pc-windows-msvc" -> x64).
$hostTriple = (& rustc -vV | Select-String '^host:').ToString()
$hostTriple = $hostTriple.Substring($hostTriple.IndexOf(':') + 1).Trim()
$Arch = switch -Wildcard ($hostTriple) {
    'x86_64-*'  { 'x64' }
    'aarch64-*' { 'arm64' }
    'i686-*'    { 'x86' }
    default     { 'unknown' }
}

Write-Host "==> Building release binary ($AppName $Version, $Arch)..."
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    # A rustup default install lives in %USERPROFILE%\.cargo\bin.
    $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
    if (Test-Path $cargo) {
        $env:PATH = "$(Split-Path $cargo);$env:PATH"
    } else {
        throw "cargo not found. Install Rust from https://rustup.rs and reopen the terminal."
    }
}
& cargo build --release
if ($LASTEXITCODE -ne 0) {
    throw "cargo build failed with exit code $LASTEXITCODE"
}

$Binary = Join-Path $PSScriptRoot "target\release\$CrateName.exe"
if (-not (Test-Path $Binary)) {
    throw "Expected binary not found: $Binary"
}

# Files that ship next to the executable (and end up in the install folder).
$Payload = @(
    @{ Source = $Binary;                       Name = $ExeName },
    @{ Source = 'assets\md-viewer.ico';        Name = 'md-viewer.ico' },
    @{ Source = 'start-up.md';                 Name = 'start-up.md' },
    @{ Source = 'README.md';                   Name = 'README.md' },
    @{ Source = 'LICENSE';                     Name = 'LICENSE' }
)

function New-StagingDir {
    $stage = Join-Path ([System.IO.Path]::GetTempPath()) ("md-viewer-pkg-" + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $stage | Out-Null
    foreach ($entry in $Payload) {
        if (Test-Path $entry.Source) {
            Copy-Item -LiteralPath $entry.Source -Destination (Join-Path $stage $entry.Name) -Force
        }
    }
    return $stage
}

if ($Install) {
    $stage = New-StagingDir
    try {
        & (Join-Path $PSScriptRoot 'install_windows.ps1') -SourceDir $stage
    } finally {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($Package) {
    $dist = Join-Path $PSScriptRoot 'dist'
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    $name = "md-viewer-$Version-windows-$Arch.zip"
    $zip = Join-Path $dist $name
    Remove-Item -LiteralPath $zip -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath "$zip.sha256" -Force -ErrorAction SilentlyContinue

    $stage = New-StagingDir
    try {
        $root = Join-Path $stage "md-viewer-$Version"
        New-Item -ItemType Directory -Force -Path $root | Out-Null
        Get-ChildItem -LiteralPath $stage -File | ForEach-Object {
            Copy-Item -LiteralPath $_.FullName -Destination $root -Force
        }
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'install_windows.ps1') -Destination $root -Force

        Compress-Archive -Path $root -DestinationPath $zip -CompressionLevel Optimal

        $hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
        # Same layout as sha256sum so `sha256sum -c` works in Git Bash/WSL.
        Set-Content -LiteralPath "$zip.sha256" -Value ("$hash  $name") -Encoding ASCII

        Write-Host ''
        Write-Host "Package: $zip"
        Write-Host "SHA-256: $hash"
    } finally {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if (-not $Install -and -not $Package) {
    Write-Host ''
    Write-Host "Done: $Binary"
    Write-Host 'Install for the current user with:'
    Write-Host '  .\build_windows.ps1 -Install'
    Write-Host 'Create a distributable archive with:'
    Write-Host '  .\build_windows.ps1 -Package'
}
