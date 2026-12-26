[Setup]
AppName=Openfall
AppVersion={#Version}
DefaultDirName={localappdata}\Programs\Openfall
PrivilegesRequired=lowest
OutputBaseFilename=Openfall-Windows-Setup
UninstallDisplayIcon={app}\openfall.exe

[Files]
Source: "{#Stage}\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Openfall"; Filename: "{app}\openfall.exe"; WorkingDir: "{app}"
