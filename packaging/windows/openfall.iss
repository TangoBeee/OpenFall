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
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
DisableFinishedPage=yes
WizardStyle=modern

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
{ A program that runs cannot be replaced. Its name alone is closed, never what it has opened for the person. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  if FileExists(ExpandConstant('{app}\openfall.exe')) then begin
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/f /im openfall.exe /im openfall-runner.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
    Sleep(500);
  end;
  Result := '';
end;

[Icons]
Name: "{userprograms}\Openfall"; Filename: "{app}\openfall-start.exe"; IconFilename: "{app}\openfall.ico"; WorkingDir: "{app}"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "OpenfallShortcut"; Flags: uninsdeletevalue

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/f /im openfall.exe /im openfall-runner.exe"; Flags: runhidden; RunOnceId: "StopOpenfall"
