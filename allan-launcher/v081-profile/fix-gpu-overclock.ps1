#Requires -Version 5.1
$ErrorActionPreference = 'Stop'
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Start-Process powershell.exe -Verb RunAs -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    exit 0
}

$cfg = 'C:\Program Files (x86)\MSI Afterburner\Profiles\VEN_10DE&DEV_1F06&SUBSYS_87301043&REV_A1&BUS_7&DEV_0&FN_0.cfg'
$ab  = 'C:\Program Files (x86)\MSI Afterburner\MSIAfterburner.exe'

if (!(Test-Path -LiteralPath $cfg)) {
    Write-Host "No se encontro el perfil de MSI Afterburner: $cfg" -ForegroundColor Red
    Read-Host 'Presiona Enter para salir'
    exit 1
}

$bak = "$cfg.bak-oc-105-800"
if (!(Test-Path -LiteralPath $bak)) {
    Copy-Item -LiteralPath $cfg -Destination $bak -Force
    Write-Host "Backup guardado en: $bak" -ForegroundColor Cyan
}

# [Startup] & [Profile1]: Stock seguro (+0 Core / +0 Mem, PowerLimit 105%, Fan Auto) para cero nvlddmkm 153
# [Profile2]: Overclock suave y estable para RT Turing (+45 MHz Core / +250 MHz Mem, PowerLimit 105%)
$newProfile = @"
[Startup]
Format=2
PowerLimit=105
ThermalLimit=86
ThermalPrioritize=0
CoreClkBoost=0
VFCurve=
MemClkBoost=0
FanMode=1
FanSpeed=36
FanMode2=
FanSpeed2=
[Profile1]
Format=2
PowerLimit=105
ThermalLimit=86
ThermalPrioritize=0
CoreClkBoost=0
VFCurve=
MemClkBoost=0
FanMode=1
FanSpeed=36
FanMode2=
FanSpeed2=
[Profile2]
Format=2
PowerLimit=105
ThermalLimit=86
ThermalPrioritize=0
CoreClkBoost=45000
VFCurve=
MemClkBoost=250000
FanMode=1
FanSpeed=36
FanMode2=
FanSpeed2=
"@

[System.IO.File]::WriteAllText($cfg, $newProfile, [System.Text.Encoding]::ASCII)
Write-Host 'Perfil de MSI Afterburner actualizado:' -ForegroundColor Green
Write-Host '  - Startup / Profile 1: STOCK estable (+0 MHz Core / +0 MHz Mem, PowerLimit 105%)'
Write-Host '  - Profile 2 (opcional): OC suave (+45 MHz Core / +250 MHz Mem, PowerLimit 105%)'

if (Test-Path -LiteralPath $ab) {
    Write-Host 'Aplicando Profile 1 (Stock estable) en vivo via MSI Afterburner...' -ForegroundColor Yellow
    Start-Process -FilePath $ab -ArgumentList '-Profile1'
    Start-Sleep -Seconds 3
    Get-Process -Name 'MSIAfterburner','RTSS','RTSSHooksLoader64' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}

Write-Host "`nRelojes actuales de la GPU (nvidia-smi):" -ForegroundColor Cyan
nvidia-smi --query-gpu=name,clocks.current.graphics,clocks.max.graphics,clocks.current.memory,clocks.max.memory,power.limit,temperature.gpu --format=csv
Write-Host ''
Read-Host 'Listo! Presiona Enter para cerrar'
