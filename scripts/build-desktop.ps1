param([switch]$Release)

$ErrorActionPreference = 'Stop'
$wardlightRoot = Split-Path $PSScriptRoot -Parent
Push-Location -LiteralPath $wardlightRoot
try {
    if (-not (Test-Path -LiteralPath 'node_modules')) {
        throw 'Install dependencies first: npm ci --ignore-scripts --no-audit'
    }
    $wardlightCargo = Get-Command cargo -CommandType Application -ErrorAction SilentlyContinue
    $wardlightPortableCargo = Join-Path $wardlightRoot '.tools/cargo.ps1'
    if (-not $wardlightCargo -and -not (Test-Path -LiteralPath $wardlightPortableCargo)) {
        throw 'Install stable Rust and the Tauri Windows build prerequisites, then reopen PowerShell.'
    }
    & npm.cmd run build
    if ($LASTEXITCODE -ne 0) { throw 'Frontend build failed. See the error above.' }
    $wardlightCargoArgs = @('build', '--locked', '-p', 'wardlight-desktop', '--bin', 'wardlight-desktop', '--features', 'tauri/custom-protocol')
    if ($Release) { $wardlightCargoArgs += '--release' }
    if ($wardlightCargo) { & $wardlightCargo.Source @wardlightCargoArgs }
    else { & $wardlightPortableCargo -CargoArgs $wardlightCargoArgs }
    if ($LASTEXITCODE -ne 0) { throw 'Desktop build failed. Close any running Wardlight instance and check the error above.' }
    $wardlightProfile = if ($Release) { 'release' } else { 'debug' }
    Write-Host "Build complete: target\$wardlightProfile\wardlight-desktop.exe"
} finally {
    Pop-Location
}
