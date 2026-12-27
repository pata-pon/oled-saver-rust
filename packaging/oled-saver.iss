; Inno Setup script for OLED Saver (Rust / Win32)
; Builds a per-user installer; no administrator rights are required.
; Compile with: ISCC.exe packaging\oled-saver.iss

#define MyAppName "OLED Saver"
#define MyAppVersion "2.2.0"
#define MyAppPublisher "OLED Saver contributors"
#define MyAppURL "https://github.com/pata-pon/oled-saver-rust"
#define MyAppExeName "oled-saver.exe"

[Setup]
AppId={{6D1F2C7A-3B4E-4E71-9C2A-7B5D8E1F0A42}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}
VersionInfoVersion={#MyAppVersion}.0
DefaultDirName={localappdata}\Programs\OLED Saver
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=OledSaver-Setup-{#MyAppVersion}
SetupIconFile=..\assets\OledSaverPixIcon.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
LicenseFile=..\LICENSE
InfoAfterFile=..\THIRD-PARTY-NOTICES.md
; Updates/upgrades never touch the per-user settings in %APPDATA%\OledSaver.
; If the app is running during setup, Restart Manager closes it gracefully
; (tray WM_CLOSE -> gamma/hardware restore) before replacing files.
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\tools\PresentMon.exe"; DestDir: "{app}\tools"; Flags: ignoreversion
Source: "..\tools\PresentMon-README.txt"; DestDir: "{app}\tools"; Flags: ignoreversion

; License notices shipped alongside the binary (OFL / MIT / ISC require them
; to travel with copies of the fonts, icon masks and bundled tools).
Source: "..\LICENSE"; DestDir: "{app}\licenses"; DestName: "OLED-Saver-LICENSE.txt"; Flags: ignoreversion
Source: "..\assets\fonts\inter\OFL.txt"; DestDir: "{app}\licenses"; DestName: "Inter-OFL.txt"; Flags: ignoreversion
Source: "..\assets\fonts\comfortaa\OFL.txt"; DestDir: "{app}\licenses"; DestName: "Comfortaa-OFL.txt"; Flags: ignoreversion
Source: "..\assets\fonts\fredoka\OFL.txt"; DestDir: "{app}\licenses"; DestName: "Fredoka-OFL.txt"; Flags: ignoreversion
Source: "..\assets\icon-packs\lucide\LICENSE"; DestDir: "{app}\licenses"; DestName: "Lucide-LICENSE.txt"; Flags: ignoreversion
Source: "..\assets\icon-packs\tabler\LICENSE"; DestDir: "{app}\licenses"; DestName: "Tabler-LICENSE.txt"; Flags: ignoreversion
Source: "..\assets\icon-packs\phosphor\LICENSE"; DestDir: "{app}\licenses"; DestName: "Phosphor-LICENSE.txt"; Flags: ignoreversion
Source: "..\assets\icon-packs\iconoir\LICENSE"; DestDir: "{app}\licenses"; DestName: "Iconoir-LICENSE.txt"; Flags: ignoreversion
Source: "..\tools\PresentMon-LICENSE.txt"; DestDir: "{app}\licenses"; DestName: "PresentMon-LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}\licenses"
Type: filesandordirs; Name: "{app}\tools"

[Code]
// Uninstall choice: keep the user's stored settings by default (so a later
// reinstall/update picks them up), or delete them when the user asks.
// Interactive uninstallers show a Yes/No prompt; silent uninstallers keep the
// data unless /REMOVESETTINGS=1 is passed (e.g. "unins000.exe /VERYSILENT
// /REMOVESETTINGS=1"). Upgrades run the old uninstaller silently, so settings
// always carry over automatically.
function RemoveSettingsRequestedByParam(): Boolean;
var
  Value: String;
begin
  Value := Lowercase(Trim(ExpandConstant('{param:REMOVESETTINGS|}')));
  Result := (Value = '1') or (Value = 'true') or (Value = 'yes');
end;

function ShouldRemoveUserData(): Boolean;
begin
  if UninstallSilent then
    Result := RemoveSettingsRequestedByParam()
  else
    Result := MsgBox(
      'Do you also want to delete your stored OLED Saver settings?' + #13#10#13#10 +
      'Yes: remove settings, panel-care history, recovery data and logs.' + #13#10 +
      'No: keep them in %APPDATA%\OledSaver so a future install restores your setup.',
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    // The per-user autostart entry would point at a removed executable.
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'OledSaver');
    if ShouldRemoveUserData() then
    begin
      DelTree(ExpandConstant('{userappdata}\OledSaver'), True, True, True);
      DelTree(ExpandConstant('{localappdata}\OledSaver'), True, True, True);
    end;
  end;
end;
