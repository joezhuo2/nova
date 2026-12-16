#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef Exe
  #define Exe "..\target\release\nova.exe"
#endif

[Setup]
AppId={{6F3C2A8E-4B1D-4E7A-9C55-2D8B71E0A4F3}
AppName=Nova
AppVersion={#AppVersion}
AppPublisherURL=https://github.com/joezhuo2/nova
DefaultDirName={autopf}\Nova
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=nova-{#AppVersion}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\assets\nova.ico
UninstallDisplayIcon={app}\nova.exe
CloseApplications=force
ChangesAssociations=yes

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "nova.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Nova"; Filename: "{app}\nova.exe"

[Registry]
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\joezhuo2.Nova"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\nova-toast"; Flags: uninsdeletekey dontcreatekey

[UninstallDelete]
Type: files; Name: "{userappdata}\nova\nova.png"

[Run]
Filename: "{app}\nova.exe"; Description: "Launch Nova"; Flags: nowait postinstall skipifsilent
Filename: "{app}\nova.exe"; Parameters: "{code:LaunchArgs}"; Flags: nowait skipifnotsilent; Check: Relaunch

[Code]
function HasSwitch(Name: String): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), Name) = 0 then
      Result := True;
end;

function Relaunch(): Boolean;
begin
  Result := not HasSwitch('/NOLAUNCH');
end;

function LaunchArgs(Param: String): String;
begin
  Result := '';
  if HasSwitch('/HIDDEN') then
    Result := '--hidden'
  else if ExpandConstant('{param:OPEN|}') <> '' then
    Result := '--toast nova-toast:open/' + ExpandConstant('{param:OPEN|}');
end;

function InitializeSetup(): Boolean;
var
  Tries: Integer;
begin
  Tries := 0;
  if WizardSilent then
  begin
    while CheckForMutexes('NovaSingleInstance') and (Tries < 150) do
    begin
      Sleep(100);
      Tries := Tries + 1;
    end;
    Sleep(300);
  end;
  Result := True;
end;
