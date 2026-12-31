; Per-user installer. Build the release first, then:
;   ISCC /DVersion=1.2.3 installer\zasbar.iss
#ifndef Version
  #define Version "0.1.0"
#endif
#define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"

[Setup]
; Do not change: it is how an update finds the previous installation.
AppId={{6F1C3B52-8D4E-4A7B-9C21-5E0A7D4B9F13}
AppName=Zasbar
AppVersion={#Version}
AppPublisher=Samuel Gonzalez
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DefaultDirName={autopf}\Zasbar
DisableProgramGroupPage=yes
DisableDirPage=yes
; Zasbar ignores a polite close request (it only hides), so it is forced.
CloseApplications=force
RestartApplications=no
SetupIconFile=..\ui\zasbar.ico
UninstallDisplayIcon={app}\zasbar.exe
OutputDir=..\target\installer
OutputBaseFilename=ZasbarSetup-{#Version}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Files]
Source: "..\target\release\zasbar.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"
Source: "..\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\Zasbar"; Filename: "{app}\zasbar.exe"

[Run]
Filename: "{app}\zasbar.exe"; Description: "{cm:LaunchProgram,Zasbar}"; Flags: nowait postinstall skipifsilent
; A silent run is an update: Zasbar comes back with its bar open, to say it is ready.
Filename: "{app}\zasbar.exe"; Parameters: "--updated"; Flags: nowait; Check: WizardSilent

[Code]
// "Start with Windows" already on: point it at the installed copy.
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and RegValueExists(HKCU, '{#RunKey}', 'Zasbar') then
    RegWriteStringValue(HKCU, '{#RunKey}', 'Zasbar', '"' + ExpandConstant('{app}\zasbar.exe') + '"');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Exe, Quoted, Value: String;
  Code: Integer;
begin
  if CurUninstallStep <> usUninstall then
    exit;
  Exe := ExpandConstant('{app}\zasbar.exe');
  // Stop only the installed copy, so its file can be deleted.
  Quoted := Exe;
  StringChangeEx(Quoted, '''', '''''', True);
  Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -Command "Get-Process zasbar -ErrorAction SilentlyContinue | Where-Object Path -eq ''' + Quoted + ''' | Stop-Process -Force -PassThru | Wait-Process"',
    '', SW_HIDE, ewWaitUntilTerminated, Code);
  if RegQueryStringValue(HKCU, '{#RunKey}', 'Zasbar', Value) and (CompareText(Value, '"' + Exe + '"') = 0) then
    RegDeleteValue(HKCU, '{#RunKey}', 'Zasbar');
end;
