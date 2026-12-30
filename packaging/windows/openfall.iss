[Setup]
AppName=Openfall
AppVersion={#Version}
DefaultDirName={localappdata}\Programs\Openfall
PrivilegesRequired=lowest
OutputBaseFilename=Openfall-Windows-Setup
UninstallDisplayIcon={app}\openfall.exe

[Files]
Source: "{#Stage}\*"; DestDir: "{app}"; Flags: ignoreversion

[Run]
Filename: "{app}\openfall.exe"; WorkingDir: "{app}"; Flags: nowait; Check: StartBar

[Code]
function Relaunch: Boolean;
begin
  Result := ExpandConstant('{param:relaunch|0}') = '1';
end;
function StartBar: Boolean;
begin
  Result := Relaunch or not WizardSilent;
end;
function InitializeSetup: Boolean;
begin
  { The old one closes itself first. }
  if Relaunch then Sleep(2000);
  Result := True;
end;

[Icons]
Name: "{userprograms}\Openfall"; Filename: "{app}\openfall.exe"; WorkingDir: "{app}"
