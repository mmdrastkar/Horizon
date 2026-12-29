[Setup]
AppId={{52BBA2CF-2497-40F2-BAC0-E0535BC89173}
AppName=Horizon
AppVersion=0.2.1
AppPublisher=Horizon
DefaultDirName={localappdata}\Programs\Horizon
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=Horizon-Setup-0.2.1-x64
SetupIconFile=..\desktop\assets\horizon.ico
UninstallDisplayIcon={app}\Horizon.exe
VersionInfoVersion=0.2.1.0
CloseApplications=no

[Types]
Name: "desktop"; Description: "Horizon desktop"
Name: "lab"; Description: "Desktop and optional self-hosted server"
Name: "custom"; Description: "Custom"; Flags: iscustom

[Components]
Name: "desktop"; Description: "Horizon desktop"; Types: desktop lab custom; Flags: fixed
Name: "server"; Description: "Optional relay and organization server (manual start only)"; Types: lab

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\target\distribution\release\server.exe"; DestDir: "{app}"; DestName: "HorizonServer.exe"; Components: server; Flags: ignoreversion
Source: "..\docs\DEPLOYMENT.md"; DestDir: "{app}"; Components: server; Flags: ignoreversion
Source: "..\docs\USER-GUIDE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\target\distribution\release\desktop.exe"; DestDir: "{app}"; DestName: "Horizon.exe"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Horizon"; Filename: "{app}\Horizon.exe"
Name: "{userdesktop}\Horizon"; Filename: "{app}\Horizon.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Horizon.exe"; Description: "Launch Horizon"; Flags: nowait postinstall skipifsilent
