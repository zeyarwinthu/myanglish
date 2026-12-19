# Unregisters the Myanglish TSF DLL. Run from an Administrator PowerShell:
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\win\unregister.ps1
# -Force removes the registry keys directly when the DLL is missing or regsvr32 fails.
param(
    [switch]$Force
)

$ErrorActionPreference = 'Stop'
$Clsid = '{DC8BBF17-9153-489E-BEB5-D41A24934781}'
$DevDir = Join-Path $env:ProgramFiles 'Myanglish\dev'
$ClassKey = "HKLM:\SOFTWARE\Classes\CLSID\$Clsid"
$TipKey = "HKLM:\SOFTWARE\Microsoft\CTF\TIP\$Clsid"

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run this from an Administrator PowerShell.'
}
if (-not [Environment]::Is64BitProcess) {
    throw 'Run this from 64-bit PowerShell.'
}

$dll = $null
if (Test-Path "$ClassKey\InprocServer32") {
    $dll = (Get-Item "$ClassKey\InprocServer32").GetValue('')
}

$done = $false
if ($dll -and (Test-Path $dll)) {
    $regsvr32 = Join-Path $env:SystemRoot 'System32\regsvr32.exe'
    $process = Start-Process -FilePath $regsvr32 -ArgumentList '/u', '/s', "`"$dll`"" -Wait -PassThru
    if ($process.ExitCode -eq 0) {
        Write-Host "Unregistered $dll"
        $done = $true
    } else {
        Write-Host "regsvr32 /u failed with exit code $($process.ExitCode)."
    }
} elseif ($dll) {
    Write-Host "The registered DLL is missing: $dll"
} elseif (-not (Test-Path $TipKey)) {
    Write-Host 'Myanglish is not registered.'
    $done = $true
}

if (-not $done) {
    if (-not $Force) {
        throw 'Not fully unregistered. Run again with -Force to remove the registry keys directly.'
    }
    foreach ($key in $ClassKey, $TipKey) {
        if (Test-Path $key) {
            Remove-Item $key -Recurse
            Write-Host "Removed $key"
        }
    }
}

if (Test-Path $DevDir) {
    Get-ChildItem $DevDir -Filter 'myanglish_tsf-*.dll' | ForEach-Object {
        $file = $_
        try {
            Remove-Item $file.FullName -ErrorAction Stop
            Write-Host "Deleted $($file.Name)"
        } catch {
            Write-Host "Still loaded by an app until it restarts or you sign out: $($file.Name)"
        }
    }
}
