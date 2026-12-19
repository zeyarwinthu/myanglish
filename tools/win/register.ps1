# Registers the Myanglish TSF DLL for development. Run from an Administrator PowerShell:
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\win\register.ps1
# See docs/windows-dev.md for the dev loop and the recovery steps.
param(
    [ValidateSet('release', 'debug')]
    [string]$BuildProfile = 'release'
)

$ErrorActionPreference = 'Stop'
$Clsid = '{DC8BBF17-9153-489E-BEB5-D41A24934781}'
$DevDir = Join-Path $env:ProgramFiles 'Myanglish\dev'
$Repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$Built = Join-Path $Repo "target\$BuildProfile\myanglish_tsf.dll"

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run this from an Administrator PowerShell.'
}
if (-not [Environment]::Is64BitProcess) {
    throw 'Run this from 64-bit PowerShell.'
}
if (-not (Test-Path $Built)) {
    throw "Not built yet: $Built. Run: cargo build --$BuildProfile -p windows-tsf"
}

New-Item -ItemType Directory -Force $DevDir | Out-Null
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$target = Join-Path $DevDir "myanglish_tsf-$stamp.dll"
Copy-Item $Built $target

$regsvr32 = Join-Path $env:SystemRoot 'System32\regsvr32.exe'
$process = Start-Process -FilePath $regsvr32 -ArgumentList '/s', "`"$target`"" -Wait -PassThru
if ($process.ExitCode -ne 0) {
    Remove-Item $target -ErrorAction SilentlyContinue
    throw "regsvr32 failed with exit code $($process.ExitCode). See $env:LOCALAPPDATA\Myanglish\logs"
}

Get-ChildItem $DevDir -Filter 'myanglish_tsf-*.dll' | Where-Object { $_.FullName -ne $target } | ForEach-Object {
    $file = $_
    try {
        Remove-Item $file.FullName -ErrorAction Stop
    } catch {
        Write-Host "Still loaded by an app, left in place: $($file.Name)"
    }
}
Write-Host "Registered $target"
Write-Host "CLSID $Clsid"
