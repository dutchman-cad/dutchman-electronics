; The per-user Windows installer: one program into Dutchman's modules folder; license texts,
; icon and uninstaller into its own folder. windows.ps1 passes the definitions.
#ifndef Version
  #error Version is required
#endif
#define Program "dutchman-electronics.exe"
[Setup]
AppId=DutchmanElectronics
AppName=Dutchman Electronics
AppVersion={#Version}
AppVerName=Dutchman Electronics {#Version}
AppPublisher=Dutchman contributors
AppPublisherURL=https://github.com/dutchman-cad/dutchman-electronics
VersionInfoVersion={#NumericVersion}
VersionInfoProductName=Dutchman Electronics
DefaultDirName={localappdata}\Programs\Dutchman Electronics
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
DisableWelcomePage=no
ShowLanguageDialog=no
LicenseFile={#Source}\LICENSE
SetupIconFile={#Artwork}\installer.ico
UninstallDisplayName=Dutchman Electronics
UninstallDisplayIcon={app}\installer.ico
WizardImageFile={#Artwork}\wizard.bmp,{#Artwork}\wizard@2x.bmp
WizardSmallImageFile={#Artwork}\wizard-small.bmp,{#Artwork}\wizard-small@2x.bmp
; Inno Setup 6.6 and later follow the system's light or dark mode.
#if Ver >= EncodeVer(6,6,0)
WizardStyle=modern dynamic
WizardImageFileDynamicDark={#Artwork}\wizard-dark.bmp,{#Artwork}\wizard-dark@2x.bmp
WizardSmallImageFileDynamicDark={#Artwork}\wizard-small-dark.bmp,{#Artwork}\wizard-small-dark@2x.bmp
#else
WizardStyle=modern
#endif
OutputDir={#Output}
OutputBaseFilename=dutchman-electronics-{#Version}-windows-setup
Compression=lzma2
SolidCompression=yes
CloseApplications=no
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "german"; MessagesFile: "compiler:Languages\German.isl"

[Messages]
english.WelcomeLabel2=This installs [name/ver], the module that lets Dutchman open circuit board files, for your account. An older copy is replaced.
german.WelcomeLabel2=[name/ver] wird für Ihr Konto installiert. Mit diesem Modul öffnet Dutchman Leiterplattendateien. Eine ältere Kopie wird ersetzt.

[CustomMessages]
english.Installed=Dutchman Electronics is installed. Start Dutchman again, then open a circuit board file.
german.Installed=Dutchman Electronics ist installiert. Starten Sie Dutchman neu und öffnen Sie eine Leiterplattendatei.
english.NeedsDutchman=Dutchman Electronics is installed. You also need the Dutchman app, which opens circuit board files. Get it at%nhttps://github.com/dutchman-cad/dutchman/releases
german.NeedsDutchman=Dutchman Electronics ist installiert. Sie brauchen außerdem die App Dutchman, die Leiterplattendateien öffnet. Herunterladen:%nhttps://github.com/dutchman-cad/dutchman/releases
english.OpenDutchman=Open Dutchman now
german.OpenDutchman=Dutchman jetzt öffnen
english.InUse=%1 is in use, so it was not changed. Close Dutchman and try again.
german.InUse=%1 wird gerade verwendet und wurde deshalb nicht geändert. Schließen Sie Dutchman und versuchen Sie es erneut.

[Files]
Source: "{#Source}\{#Program}"; DestDir: "{code:ModulesDir}"; Flags: ignoreversion
Source: "{#Source}\*"; DestDir: "{app}"; Excludes: "{#Program},README.md,INSTALL.md"; Flags: ignoreversion
Source: "{#Artwork}\installer.ico"; DestDir: "{app}"; Flags: ignoreversion

[INI]
Filename: "{app}\install.ini"; Section: "Payload"; Key: "Program"; String: "{code:ModulesDir}\{#Program}"

[UninstallDelete]
Type: files; Name: "{app}\install.ini"
Type: dirifempty; Name: "{code:ModulesDir}"

[Run]
Filename: "{localappdata}\Programs\Dutchman\dutchman-gui.exe"; Description: "{cm:OpenDutchman}"; Flags: postinstall nowait skipifsilent; Check: HasDutchman

[Code]
// The same folder Dutchman looks in. DUTCHMAN_USER_DIR counts only as an absolute path.
function ModulesDir(Param: String): String;
var User: String;
begin
  User := GetEnv('DUTCHMAN_USER_DIR');
  if (Copy(User, 2, 2) = ':\') or (Copy(User, 2, 2) = ':/') or (Copy(User, 1, 2) = '\\') then
    Result := AddBackslash(User) + 'modules'
  else
    Result := ExpandConstant('{localappdata}\Dutchman\modules');
end;

function HasDutchman: Boolean;
begin
  Result := FileExists(ExpandConstant('{localappdata}\Programs\Dutchman\dutchman-gui.exe'));
end;

// A running program cannot be opened for writing.
function CanReplace(Path: String): Boolean;
var Stream: TFileStream;
begin
  Result := not FileExists(Path);
  if Result then
    Exit;
  try
    Stream := TFileStream.Create(Path, fmOpenReadWrite or fmShareExclusive);
    Stream.Free;
    Result := True;
  except
    Log('The program is in use: ' + Path);
  end;
end;

// Waits a few seconds, then asks. False if the program stays in use.
function WaitUntilFree(Path: String): Boolean;
var Tries: Integer;
begin
  repeat
    for Tries := 1 to 10 do begin
      Result := CanReplace(Path);
      if Result then
        Exit;
      Sleep(500);
    end;
  until SuppressibleMsgBox(FmtMessage(CustomMessage('InUse'), [Path]), mbError, MB_RETRYCANCEL, IDCANCEL) <> IDRETRY;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var Path: String;
begin
  Result := '';
  Path := ModulesDir('') + '\{#Program}';
  if not WaitUntilFree(Path) then
    Result := FmtMessage(CustomMessage('InUse'), [Path]);
end;

function InitializeUninstall: Boolean;
var Path: String;
begin
  Path := GetIniString('Payload', 'Program', '', ExpandConstant('{app}\install.ini'));
  Result := (Path = '') or WaitUntilFree(Path);
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID <> wpFinished then
    Exit;
  if HasDutchman then
    WizardForm.FinishedLabel.Caption := CustomMessage('Installed')
  else
    WizardForm.FinishedLabel.Caption := CustomMessage('NeedsDutchman');
  WizardForm.FinishedLabel.AdjustHeight;
  WizardForm.RunList.Top := WizardForm.FinishedLabel.Top + WizardForm.FinishedLabel.Height + ScaleY(12);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssDone then
    RegWriteDWordValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\DutchmanElectronics_is1',
      'EstimatedSize', {#InstalledKiB});
end;
