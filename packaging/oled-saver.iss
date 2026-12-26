; Inno Setup script for OLED Saver (Rust / Win32)
; Builds a per-user installer; no administrator rights are required.
; Compile with: ISCC.exe packaging\oled-saver.iss

#define MyAppName "OLED Saver"
#define MyAppVersion "2.0.0"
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
