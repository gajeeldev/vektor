# Ejecuta cargo con las bibliotecas de MSVC y del SDK de Windows localizadas.
# Hace falta porque el enlazador de Rust (ver .cargo/config.toml) no las busca solo.
$ErrorActionPreference = 'Stop'
$pf = ${env:ProgramFiles(x86)}

$msvc = Get-ChildItem "$env:ProgramFiles\Microsoft Visual Studio\*\*\VC\Tools\MSVC\*\lib\x64\msvcrt.lib",
    "$pf\Microsoft Visual Studio\*\*\VC\Tools\MSVC\*\lib\x64\msvcrt.lib" -ErrorAction SilentlyContinue |
    Sort-Object FullName | Select-Object -Last 1
$sdk = Get-ChildItem "$pf\Windows Kits\10\Lib\*\um\x64\kernel32.lib" -ErrorAction SilentlyContinue |
    Sort-Object FullName | Select-Object -Last 1
if (-not $msvc -or -not $sdk) {
    throw 'Faltan las bibliotecas de C++ o el SDK de Windows. Instala "Desarrollo para el escritorio con C++" en Visual Studio Build Tools.'
}
$um = $sdk.DirectoryName
$ucrt = $um -replace '\\um\\x64$', '\ucrt\x64'
$env:LIB = "$($msvc.DirectoryName);$um;$ucrt"

Push-Location $PSScriptRoot
try { & cargo @args } finally { Pop-Location }
exit $LASTEXITCODE
