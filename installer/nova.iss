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
CloseApplications=yes

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "nova.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Nova"; Filename: "{app}\nova.exe"

[Run]
Filename: "{app}\nova.exe"; Description: "Launch Nova"; Flags: nowait postinstall skipifsilent
Filename: "{app}\nova.exe"; Flags: nowait skipifnotsilent
