[Setup]
AppName=Openfall
AppVersion={#Version}
DefaultDirName={localappdata}\Programs\Openfall
PrivilegesRequired=lowest
OutputBaseFilename=Openfall-Windows-Setup
UninstallDisplayIcon={app}\openfall.ico
SetupIconFile=openfall.ico
CloseApplications=force
RestartApplications=no

[Files]
Source: "{#Stage}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Run]
Filename: "{app}\openfall-start.exe"; WorkingDir: "{app}"; Flags: nowait; Check: StartBar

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
Name: "{userprograms}\Openfall"; Filename: "{app}\openfall-start.exe"; IconFilename: "{app}\openfall.ico"; WorkingDir: "{app}"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "OpenfallShortcut"; Flags: uninsdeletevalue

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/f /im openfall.exe /im openfall-runner.exe"; Flags: runhidden; RunOnceId: "StopOpenfall"
