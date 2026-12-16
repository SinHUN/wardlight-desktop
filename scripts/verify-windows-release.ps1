param([string]$Executable = (Join-Path $PSScriptRoot '../target/release/wardlight-desktop.exe'))

$ErrorActionPreference = 'Stop'
$wardlightReader = [System.IO.BinaryReader]::new([System.IO.File]::OpenRead($Executable))
try {
    if ($wardlightReader.ReadUInt16() -ne 0x5A4D) { throw 'Missing Windows executable header.' }
    $wardlightReader.BaseStream.Position = 0x3C
    $wardlightPeOffset = $wardlightReader.ReadUInt32()
    $wardlightReader.BaseStream.Position = $wardlightPeOffset
    if ($wardlightReader.ReadUInt32() -ne 0x00004550) { throw 'Missing PE signature.' }
    if ($wardlightReader.ReadUInt16() -ne 0x8664) { throw 'Expected a Windows x64 executable.' }
    $wardlightOptionalHeader = $wardlightPeOffset + 24
    $wardlightReader.BaseStream.Position = $wardlightOptionalHeader
    if ($wardlightReader.ReadUInt16() -ne 0x20B) { throw 'Expected a PE32+ executable.' }
    $wardlightReader.BaseStream.Position = $wardlightOptionalHeader + 68
    if ($wardlightReader.ReadUInt16() -ne 2) { throw 'Release must use the Windows GUI subsystem, without a debug console.' }
    # PE32+ resource data directory: icons and the native common-controls manifest.
    $wardlightReader.BaseStream.Position = $wardlightOptionalHeader + 128
    $wardlightResourceRva = $wardlightReader.ReadUInt32()
    $wardlightResourceSize = $wardlightReader.ReadUInt32()
    if ($wardlightResourceRva -eq 0 -or $wardlightResourceSize -eq 0) { throw 'Missing embedded Windows resources.' }
} finally {
    $wardlightReader.Dispose()
}

# Load resources as data without starting the app. Tauri's Windows context loads
# its icon from this EXE; a library test harness does not contain that resource.
if (-not ('Wardlight.ReleaseResources' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
namespace Wardlight {
    public static class ReleaseResources {
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        public static extern IntPtr LoadLibraryEx(string path, IntPtr file, uint flags);
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        public static extern IntPtr FindResource(IntPtr module, IntPtr name, IntPtr type);
        [DllImport("kernel32.dll")]
        public static extern bool FreeLibrary(IntPtr module);
    }
}
'@
}
$wardlightModule = [Wardlight.ReleaseResources]::LoadLibraryEx((Resolve-Path -LiteralPath $Executable).Path, [IntPtr]::Zero, 0x22)
if ($wardlightModule -eq [IntPtr]::Zero) { throw 'Could not read executable resources.' }
try {
    # Tauri's WINDOWS_APP_ICON_RESOURCE_ID (32512), RT_GROUP_ICON (14).
    if ([Wardlight.ReleaseResources]::FindResource($wardlightModule, [IntPtr]32512, [IntPtr]14) -eq [IntPtr]::Zero) {
        throw 'Missing embedded application icon.'
    }
    # CREATEPROCESS_MANIFEST_RESOURCE_ID (1), RT_MANIFEST (24).
    if ([Wardlight.ReleaseResources]::FindResource($wardlightModule, [IntPtr]1, [IntPtr]24) -eq [IntPtr]::Zero) {
        throw 'Missing embedded application manifest.'
    }
    Write-Host 'Verified Windows x64 GUI executable with embedded application icon and manifest.'
} finally {
    [void][Wardlight.ReleaseResources]::FreeLibrary($wardlightModule)
}
