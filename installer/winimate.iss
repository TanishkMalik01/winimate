#ifndef MyAppVersion
  #define MyAppVersion "0.2.2"
#endif

[Setup]
AppId={{A7E4C92B-4F31-4C5D-9E88-7B2C1D9A0E55}
AppName=winimate
AppVersion={#MyAppVersion}
AppPublisher=TanishkMalik01
AppPublisherURL=https://github.com/TanishkMalik01/winimate
AppSupportURL=https://github.com/TanishkMalik01/winimate/issues
DefaultDirName={autopf}\winimate
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
OutputDir=..\target\release
OutputBaseFilename=winimate-setup
UninstallDisplayIcon={app}\winimate.exe
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "autostart"; Description: "Start winimate automatically when Windows starts"; GroupDescription: "Startup:"
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Additional icons:"; Flags: unchecked

[Files]
Source: "..\target\release\winimate.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\NOTICE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\winimate"; Filename: "{app}\winimate.exe"
Name: "{autodesktop}\winimate"; Filename: "{app}\winimate.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "winimate"; ValueData: """{app}\winimate.exe"" --background"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\winimate.exe"; Description: "Launch winimate now"; Flags: nowait postinstall skipifsilent

[Code]
procedure StopRunningWinimate;
var
  ResultCode: Integer;
begin
  Exec('taskkill.exe', '/IM winimate.exe /F', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then
    StopRunningWinimate;
end;

function InitializeUninstall(): Boolean;
begin
  StopRunningWinimate;
  Result := True;
end;
