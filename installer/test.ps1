# Instala, actualiza con Vektor abierto y desinstala, comprobando cada paso.
# Pensado para una máquina de pruebas: usa la instalación real del usuario actual.
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'Solo para integración continua: desinstalaría el Vektor de este equipo.' }

$setup = "$PSScriptRoot\..\target\installer\VektorSetup-$Version.exe"
$dir = "$env:LOCALAPPDATA\Programs\Vektor"
$exe = "$dir\vektor.exe"
$menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Vektor.lnk"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$apps = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'

function Assert($what, $ok) { if (-not $ok) { throw "Falla: $what" }; "bien: $what" }
function Invoke-Setup($path, $arguments) {
    $p = Start-Process $path -ArgumentList (@('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART') + $arguments) -PassThru
    if (-not $p.WaitForExit(120000)) { $p.Kill(); throw "$path no termina" }
    $p.ExitCode
}
function Get-Entry { Get-ItemProperty $apps -ErrorAction SilentlyContinue | Where-Object DisplayName -EQ 'Vektor' }

Assert 'instala' ((Invoke-Setup $setup '/TASKS=startup') -eq 0)
Assert 'el programa está en su carpeta' (Test-Path $exe)
Assert 'la versión del archivo' ((Get-Item $exe).VersionInfo.ProductVersion -eq $Version)
$bytes = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($exe))
Assert 'no necesita el paquete de Visual C++' (-not $bytes.Contains('VCRUNTIME140'))
Assert 'el acceso del menú Inicio' (Test-Path $menu)
Assert 'aparece en Aplicaciones instaladas' ((Get-Entry).DisplayVersion -eq $Version)
Assert 'arranca con Windows' ((Get-ItemProperty $run).Vektor -eq "`"$exe`" --background")
Assert 'Abrir con' ($null -ne (Get-ItemProperty 'HKCU:\Software\Classes\.png\OpenWithProgids').'Vektor.Media')

# Como si se quitara en Configuración: la actualización debe respetarlo.
Remove-ItemProperty $run -Name Vektor
$app = Start-Process $exe -ArgumentList '--background' -PassThru
Start-Sleep 5
Assert 'sigue en segundo plano' (-not $app.HasExited)
Assert 'actualiza con Vektor abierto' ((Invoke-Setup $setup '/RELAUNCH=background') -eq 0)
Assert 'y lo cierra antes' $app.WaitForExit(5000)
Start-Sleep 3
Assert 'y lo vuelve a abrir' (@(Get-Process vektor -ErrorAction SilentlyContinue).Count -eq 1)
Assert 'respeta que no arranque con Windows' ($null -eq (Get-ItemProperty $run).Vektor)
# Y como si se activara ahí: al desinstalar no debe quedar.
Set-ItemProperty $run -Name Vektor -Value "`"$exe`" --background"

Assert 'desinstala' ((Invoke-Setup "$dir\unins000.exe") -eq 0)
foreach ($i in 1..50) { if (Test-Path $dir) { Start-Sleep -Milliseconds 200 } }
Assert 'no deja la carpeta' (-not (Test-Path $dir))
Assert 'ni el acceso' (-not (Test-Path $menu))
Assert 'ni la entrada en Aplicaciones' ($null -eq (Get-Entry))
Assert 'ni el arranque' ($null -eq (Get-ItemProperty $run -ErrorAction SilentlyContinue).Vektor)
Assert 'ni sus claves' (-not (Test-Path 'HKCU:\Software\Vektor') -and -not (Test-Path 'HKCU:\Software\Classes\Vektor.Media'))
