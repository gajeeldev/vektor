# Instala una versión antigua, la abre y espera a que se actualice sola a la última publicada.
param([Parameter(Mandatory)][string]$From, [Parameter(Mandatory)][string]$To)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'Solo para integración continua: cambiaría el Vektor de este equipo.' }

$exe = "$env:LOCALAPPDATA\Programs\Vektor\vektor.exe"
function Get-Version { try { (Get-Item $exe).VersionInfo.ProductVersion } catch { '' } }

$setup = "$PSScriptRoot\..\target\installer\VektorSetup-$From.exe"
$p = Start-Process $setup -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -PassThru -Wait
if ($p.ExitCode -or (Get-Version) -ne $From) { throw "No se instaló la $From" }

$old = Start-Process $exe -ArgumentList '--background' -PassThru
foreach ($i in 1..120) { if ((Get-Version) -eq $To) { break }; Start-Sleep 1 }
if ((Get-Version) -ne $To) { throw "Falla: sigue en la $(Get-Version), no pasó a la $To" }
"bien: pasó sola de la $From a la $To en $i s"
if (-not $old.WaitForExit(5000)) { throw 'Falla: la versión antigua sigue abierta' }
# La 0.1.0 aún no sabía volver a abrirse.
if ([version]$To -ge [version]'0.2.0') {
    Start-Sleep 5
    if (@(Get-Process vektor -ErrorAction SilentlyContinue).Count -ne 1) { throw 'Falla: no volvió a la bandeja' }
    'bien: vuelve a la bandeja'
}
