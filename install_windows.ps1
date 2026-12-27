<#
.SYNOPSIS
    Installs MD-Viewer for the current Windows user (no administrator rights).

.DESCRIPTION
    Copies the application into %LOCALAPPDATA%\Programs\MD-Viewer, creates a
    Start Menu shortcut and registers a per-user "Open with MD-Viewer" entry for
    .md, .markdown and .mdown files.

    The script can also be run from an unpacked release archive; in that case
    it installs the files next to the script.

.PARAMETER SourceDir
    Folder that contains MD-Viewer.exe and the optional icon / startup document.
    Defaults to the script's own folder.

.PARAMETER Uninstall
    Removes the files, shortcut and registry entries again.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\install_windows.ps1
#>
[CmdletBinding()]
param(
    [string]$SourceDir,
    [switch]$Uninstall
)

$ErrorActionPreference = 'Stop'

# `$PSScriptRoot` is not yet populated while PowerShell evaluates `param()`
# defaults (Windows PowerShell 5.1), so resolve the script folder afterwards.
if (-not $SourceDir) {
    $SourceDir = $PSScriptRoot
}
if (-not $SourceDir) {
    $SourceDir = Split-Path -Parent $MyInvocation.MyCommand.Path
}
$SourceDir = (Resolve-Path -LiteralPath $SourceDir).Path

# The environment is normally complete, but scheduled tasks and some shells
# launch PowerShell without LOCALAPPDATA/APPDATA. Use the known folders then.
$LocalAppData = if ($env:LOCALAPPDATA) {
    $env:LOCALAPPDATA
} else {
    [Environment]::GetFolderPath('LocalApplicationData')
}
$RoamingAppData = if ($env:APPDATA) {
    $env:APPDATA
} else {
    [Environment]::GetFolderPath('ApplicationData')
}
if (-not $LocalAppData -or -not $RoamingAppData) {
    throw "Cannot determine the Windows application-data folders."
}

$AppName     = 'MD-Viewer'
$ExeName     = 'MD-Viewer.exe'
$ProgId      = 'MDViewer.Markdown'
$InstallDir  = Join-Path $LocalAppData 'Programs\MD-Viewer'
$ShortcutDir = Join-Path $RoamingAppData 'Microsoft\Windows\Start Menu\Programs'
$Shortcut    = Join-Path $ShortcutDir "$AppName.lnk"
$Extensions  = @('.md', '.markdown', '.mdown')

# Notify Explorer that file associations changed, so the "Open with" list is
# refreshed without a logoff.
function Update-ShellAssociations {
    if (-not ('MdViewer.ShellNotify' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

namespace MdViewer {
    public static class ShellNotify {
        [DllImport("shell32.dll")]
        public static extern void SHChangeNotify(uint eventId, uint flags,
            IntPtr item1, IntPtr item2);

        public static void AssociationsChanged() {
            // SHCNE_ASSOCCHANGED = 0x08000000, SHCNF_IDLIST = 0
            SHChangeNotify(0x08000000, 0, IntPtr.Zero, IntPtr.Zero);
        }
    }
}
'@
    }
    [MdViewer.ShellNotify]::AssociationsChanged()
}

function Remove-Associations {
    foreach ($ext in $Extensions) {
        $key = "HKCU:\Software\Classes\$ext\OpenWithProgids"
        if (Test-Path $key) {
            Remove-ItemProperty -Path $key -Name $ProgId -ErrorAction SilentlyContinue
        }
    }
    Remove-Item -Path "HKCU:\Software\Classes\Applications\$ExeName" -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -Path "HKCU:\Software\Classes\$ProgId" -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -Path 'HKCU:\Software\MD-Viewer' -Recurse -Force -ErrorAction SilentlyContinue
    Remove-ItemProperty -Path 'HKCU:\Software\RegisteredApplications' -Name $AppName -ErrorAction SilentlyContinue
}

# Returns the first existing file from `Candidates`, resolved to a full path,
# or `$null` when none exists. Used to accept both the release-archive layout
# (`MD-Viewer.exe` next to the script) and a source checkout
# (`target\release\md_viewer.exe` + `assets\md-viewer.ico`).
function Find-FirstPath([string[]]$Candidates) {
    foreach ($candidate in $Candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate)) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }
    return $null
}

# Creates a registry key and leaves an existing one alone. `New-Item -Force`
# must not be used for that: it deletes the existing key with all its values,
# also those of other programs (for example in `RegisteredApplications`).
function Confirm-RegistryKey([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) {
        New-Item -Path $Path -Force | Out-Null
    }
}

function Install-App {
    $sourceExe = Find-FirstPath @(
        (Join-Path $SourceDir $ExeName),
        (Join-Path $SourceDir 'target\release\md_viewer.exe'),
        (Join-Path $SourceDir '..\target\release\md_viewer.exe')
    )
    if (-not $sourceExe) {
        throw "No MD-Viewer.exe or target\release\md_viewer.exe found in '$SourceDir'. Build it with 'cargo build --release' and retry, or run .\build_windows.ps1 -Install."
    }
    if (Get-Process -Name 'MD-Viewer' -ErrorAction SilentlyContinue) {
        throw "MD-Viewer is running. Close it before installing or updating."
    }

    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Copy-Item -LiteralPath $sourceExe -Destination (Join-Path $InstallDir $ExeName) -Force

    $iconSource = Find-FirstPath @(
        (Join-Path $SourceDir 'md-viewer.ico'),
        (Join-Path $SourceDir 'assets\md-viewer.ico'),
        (Join-Path $SourceDir '..\assets\md-viewer.ico')
    )
    $icon = Join-Path $InstallDir 'md-viewer.ico'
    if ($iconSource) {
        Copy-Item -LiteralPath $iconSource -Destination $icon -Force
    }

    foreach ($file in @('start-up.md', 'README.md', 'LICENSE')) {
        $from = Join-Path $SourceDir $file
        if (Test-Path $from) {
            Copy-Item -LiteralPath $from -Destination (Join-Path $InstallDir $file) -Force
        }
    }

    $exe = Join-Path $InstallDir $ExeName
    $iconRef = if (Test-Path $icon) { "$icon,0" } else { "$exe,0" }

    # Start Menu shortcut.
    New-Item -ItemType Directory -Force -Path $ShortcutDir | Out-Null
    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut($Shortcut)
    $link.TargetPath = $exe
    $link.WorkingDirectory = $InstallDir
    $link.IconLocation = $iconRef
    $link.Description = 'Markdown viewer and editor with live preview and PDF export'
    $link.Save()

    Remove-Associations

    # ProgId: the document type Explorer opens.
    $progKey = "HKCU:\Software\Classes\$ProgId"
    Confirm-RegistryKey $progKey
    Set-ItemProperty -Path $progKey -Name '(default)' -Value 'Markdown Document'
    Confirm-RegistryKey "$progKey\DefaultIcon"
    Set-ItemProperty -Path "$progKey\DefaultIcon" -Name '(default)' -Value $iconRef
    Confirm-RegistryKey "$progKey\shell\open\command"
    Set-ItemProperty -Path "$progKey\shell\open\command" -Name '(default)' -Value "`"$exe`" `"%1`""

    # Offer MD-Viewer in Explorer's "Open with" menu (never force the default;
    # Windows lets the user choose under Settings > Apps > Default apps).
    foreach ($ext in $Extensions) {
        $openWith = "HKCU:\Software\Classes\$ext\OpenWithProgids"
        Confirm-RegistryKey $openWith
        New-ItemProperty -Path $openWith -Name $ProgId -Value '' -PropertyType String -Force | Out-Null
    }

    # Registered application with capabilities, so MD-Viewer also appears in
    # Settings > Default apps and can be picked for the Markdown extensions.
    $capabilities = "HKCU:\Software\MD-Viewer\Capabilities"
    Confirm-RegistryKey $capabilities
    New-ItemProperty -Path $capabilities -Name 'ApplicationName' -Value $AppName -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $capabilities -Name 'ApplicationDescription' -Value 'Native Markdown editor and viewer with live preview and PDF export.' -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $capabilities -Name 'ApplicationIcon' -Value $iconRef -PropertyType String -Force | Out-Null
    Confirm-RegistryKey "$capabilities\FileAssociations"
    foreach ($ext in $Extensions) {
        New-ItemProperty -Path "$capabilities\FileAssociations" -Name $ext -Value $ProgId -PropertyType String -Force | Out-Null
    }
    Confirm-RegistryKey 'HKCU:\Software\RegisteredApplications'
    New-ItemProperty -Path 'HKCU:\Software\RegisteredApplications' -Name $AppName -Value 'Software\MD-Viewer\Capabilities' -PropertyType String -Force | Out-Null

    # Explorer's "Open with > Choose another app" also lists this key.
    $appKey = "HKCU:\Software\Classes\Applications\$ExeName"
    Confirm-RegistryKey "$appKey\shell\open\command"
    Set-ItemProperty -Path "$appKey\shell\open\command" -Name '(default)' -Value "`"$exe`" `"%1`""
    Confirm-RegistryKey "$appKey\DefaultIcon"
    Set-ItemProperty -Path "$appKey\DefaultIcon" -Name '(default)' -Value $iconRef
    New-ItemProperty -Path $appKey -Name 'FriendlyAppName' -Value $AppName -PropertyType String -Force | Out-Null
    Confirm-RegistryKey "$appKey\SupportedTypes"
    foreach ($ext in $Extensions) {
        New-ItemProperty -Path "$appKey\SupportedTypes" -Name $ext -Value '' -PropertyType String -Force | Out-Null
    }

    Update-ShellAssociations

    Write-Host ''
    Write-Host "Installed $AppName to $InstallDir"
    Write-Host "Start Menu shortcut: $Shortcut"
    Write-Host ''
    Write-Host 'Open a .md file with MD-Viewer via Explorer: right-click > Open with >'
    Write-Host 'Choose another app > MD-Viewer (or pick it under Settings > Default apps).'
    Write-Host "Or start it directly: `"$exe`""
}

function Uninstall-App {
    Remove-Item -LiteralPath $Shortcut -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $InstallDir -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Associations
    Update-ShellAssociations
    Write-Host "Uninstalled $AppName from $InstallDir"
}

if ($Uninstall) {
    Uninstall-App
} else {
    Install-App
}
