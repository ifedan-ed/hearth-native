; The installer of the Windows app outside the Store (Inno Setup 6, which
; GitHub's Windows runners have): for the person alone, in their own
; programs folder, without administrator rights. It carries the published
; app with the sync service beside it. Three settings on the command line,
; each required:
;   /DAppDir=<the published app's folder>
;   /DAppVersion=<its version>
;   /O<the folder for Hearth-Setup.exe>
;
; Before the files are replaced (an update) or removed, `Hearth.exe --stop`
; ends the app and the sync services: a service is never cut off in a
; transfer, and no file is in use. The synced folder and the app's state
; (the accounts) stay after an uninstall; Sign out removes an account's.
#ifndef AppDir
  #error AppDir is not set
#endif
#ifndef AppVersion
  #error AppVersion is not set
#endif

[Setup]
AppId=com.danvics.hearth.desktop
AppName=Hearth
AppVersion={#AppVersion}
AppPublisher=Hearth
DefaultDirName={autopf}\Hearth
PrivilegesRequired=lowest
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
MinVersion=10.0.19041
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; The app is ended by PrepareToInstall, not by Setup's own file check.
CloseApplications=no
WizardStyle=modern dynamic
SetupIconFile=..\App\Assets\Hearth.ico
UninstallDisplayIcon={app}\Hearth.exe
OutputBaseFilename=Hearth-Setup
Compression=lzma2
SolidCompression=yes

[Files]
Source: "{#AppDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Hearth"; Filename: "{app}\Hearth.exe"

[Registry]
; The app writes this value itself (Settings, General); here it only goes
; with the app.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Hearth"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\Hearth.exe"; Description: "{cm:LaunchProgram,Hearth}"; Flags: nowait postinstall

[UninstallRun]
Filename: "{app}\Hearth.exe"; Parameters: "--stop"; RunOnceId: "stop"

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  App: String;
  Code: Integer;
begin
  Result := '';
  App := ExpandConstant('{app}\Hearth.exe');
  if FileExists(App) and not (Exec(App, '--stop', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0)) then
    Result := 'Hearth is still running.';
end;
