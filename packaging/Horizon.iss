[Setup]
AppId={{52BBA2CF-2497-40F2-BAC0-E0535BC89173}
AppName=Horizon
AppVersion=0.1.0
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
OutputBaseFilename=Horizon-Setup-0.1.0-x64
SetupIconFile=..\desktop\assets\horizon.ico
UninstallDisplayIcon={app}\Horizon.exe
VersionInfoVersion=0.1.0.0
CloseApplications=no

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\target\distribution\release\desktop.exe"; DestDir: "{app}"; DestName: "Horizon.exe"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Horizon"; Filename: "{app}\Horizon.exe"
Name: "{userdesktop}\Horizon"; Filename: "{app}\Horizon.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Horizon.exe"; Description: "Launch Horizon"; Flags: nowait postinstall skipifsilent
