; Instalador de Vektor (Inno Setup 6). Se instala para el usuario actual, sin permisos de administrador.
; Compilar: ISCC /DVersion=0.1.0 installer\vektor.iss
#ifndef Version
  #error Falta la versión: /DVersion=x.y.z
#endif

[Setup]
AppId={{6F0B7C52-3C0E-4B7B-9C55-8E1D5A2F4C71}
AppName=Vektor
AppVersion={#Version}
AppVerName=Vektor {#Version}
AppPublisher=gajeeldev
AppPublisherURL=https://github.com/gajeeldev/vektor
AppSupportURL=https://github.com/gajeeldev/vektor/issues
AppUpdatesURL=https://github.com/gajeeldev/vektor/releases
VersionInfoVersion={#Version}
DefaultDirName={autopf}\Vektor
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
SetupIconFile=..\assets\vektor.ico
UninstallDisplayIcon={app}\vektor.exe
UninstallDisplayName=Vektor
OutputDir=..\target\installer
OutputBaseFilename=VektorSetup-{#Version}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
; Lo cierra el código de abajo, que respeta los cambios sin guardar.
CloseApplications=no

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "startup"; Description: "Iniciar con Windows, para tener siempre los atajos de captura"; Flags: unchecked
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\vektor.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENCIAS-TERCEROS.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Vektor"; Filename: "{app}\vektor.exe"
Name: "{autodesktop}\Vektor"; Filename: "{app}\vektor.exe"; Tasks: desktopicon

; "Abrir con" y Configuración > Aplicaciones predeterminadas. No cambia ninguna asociación por su cuenta.
#define Capabilities "Software\Vektor\Capabilities"
[Registry]
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Vektor"; ValueData: """{app}\vektor.exe"" --background"; Tasks: startup; Check: not Updating
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Vektor"; Tasks: not startup; Check: not Updating; Flags: deletevalue
; Se puede activar después en Configuración, así que se borra al desinstalar en cualquier caso.
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Vektor"; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Vektor.Media"; ValueType: string; ValueData: "Archivo multimedia"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Vektor.Media\DefaultIcon"; ValueType: string; ValueData: "{app}\vektor.exe,0"
Root: HKA; Subkey: "Software\Classes\Vektor.Media\shell\open\command"; ValueType: string; ValueData: """{app}\vektor.exe"" ""%1"""
Root: HKA; Subkey: "Software\Vektor"; Flags: uninsdeletekey
Root: HKA; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Vektor"
Root: HKA; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Visor de imágenes y video, anotación rápida y capturas de pantalla"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Vektor"; ValueData: "{#Capabilities}"; Flags: uninsdeletevalue
; Los mismos que src/core/folder.rs.
#dim Types[12] {"png", "jpg", "jpeg", "webp", "gif", "bmp", "mp4", "m4v", "mov", "mkv", "webm", ""}
#define I
#sub Association
Root: HKA; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".{#Types[I]}"; ValueData: "Vektor.Media"
Root: HKA; Subkey: "Software\Classes\.{#Types[I]}\OpenWithProgids"; ValueType: string; ValueName: "Vektor.Media"; ValueData: ""; Flags: uninsdeletevalue
#endsub
#for {I = 0; Types[I] != ""; I++} Association

[Run]
Filename: "{app}\vektor.exe"; Description: "{cm:LaunchProgram,Vektor}"; Flags: nowait postinstall skipifsilent
; Al actualizarse solo, Vektor pide volver como estaba: con ventana o en la bandeja.
Filename: "{app}\vektor.exe"; Flags: nowait; Check: Reopens('window')
Filename: "{app}\vektor.exe"; Parameters: "--background"; Flags: nowait; Check: Reopens('background')

[Code]
const
  StillOpen = 'Vektor sigue abierto. Si tiene cambios sin guardar, guárdalos o descártalos, y vuelve a intentarlo.';

var
  TasksSynced: Boolean;

function Reopens(How: String): Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:RELAUNCH|}') = How);
end;

{ Vektor se actualiza solo: manda lo elegido en Configuración, no las casillas de la primera vez. }
function Updating: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:RELAUNCH|}') <> '');
end;

{ Al reinstalar a mano, la casilla enseña si ahora arranca con Windows. }
procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID = wpSelectTasks) and not TasksSynced then
  begin
    TasksSynced := True;
    if RegKeyExists(HKEY_AUTO, 'Software\Vektor') then
      if RegValueExists(HKEY_AUTO, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Vektor') then
        WizardSelectTasks('startup')
      else
        WizardSelectTasks('!startup');
  end;
end;

function InUse(Path: String): Boolean;
var
  F: TFileStream;
begin
  Result := False;
  if FileExists(Path) then
    try
      F := TFileStream.Create(Path, fmOpenReadWrite);
      F.Free;
    except
      Result := True;
    end;
end;

{ Pide a Vektor que se cierre y espera. False si sigue abierto. }
function CloseVektor: Boolean;
var
  Path: String;
  Code, I: Integer;
begin
  Path := ExpandConstant('{app}\vektor.exe');
  if InUse(Path) then
  begin
    Exec(Path, '--quit', '', SW_SHOWNORMAL, ewWaitUntilTerminated, Code);
    for I := 1 to 50 do
      if InUse(Path) then Sleep(100);
  end;
  Result := not InUse(Path);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if CloseVektor then Result := '' else Result := StillOpen;
end;

function InitializeUninstall: Boolean;
begin
  Result := CloseVektor;
  if not Result then SuppressibleMsgBox(StillOpen, mbError, MB_OK, IDOK);
end;
