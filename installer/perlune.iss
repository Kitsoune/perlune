#ifndef AppVersion
  #error Pass the version with /DAppVersion=x.y.z
#endif

[Setup]
AppId={{6B0E4C1B-6F3F-4D53-9B52-6D2D5C1F7A91}
AppName=Perlune
AppVersion={#AppVersion}
AppPublisher=Kitsoune
AppPublisherURL=https://github.com/Kitsoune/perlune
DefaultDirName={autopf}\Perlune
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=yes
LicenseFile=..\LICENSE
OutputDir=output
OutputBaseFilename=Perlune-{#AppVersion}-setup
SetupIconFile=..\crates\app\assets\icon.ico
UninstallDisplayIcon={app}\perlune.exe
WizardStyle=modern

[Languages]
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"

[Files]
Source: "..\target\release\perlune.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"
Source: "..\NOTICE.md"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\Perlune"; Filename: "{app}\perlune.exe"
Name: "{autodesktop}\Perlune"; Filename: "{app}\perlune.exe"; Tasks: desktopicon

[Registry]
Root: HKA; Subkey: "Software\Classes\.perlune"; ValueType: string; ValueData: "Perlune.Pattern"; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Perlune.Pattern"; ValueType: string; ValueData: "Perlune"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Perlune.Pattern\DefaultIcon"; ValueType: string; ValueData: "{app}\perlune.exe,0"
Root: HKA; Subkey: "Software\Classes\Perlune.Pattern\shell\open\command"; ValueType: string; ValueData: """{app}\perlune.exe"" ""%1"""

[Run]
Filename: "{app}\perlune.exe"; Description: "{cm:LaunchProgram,Perlune}"; Flags: nowait postinstall skipifsilent
