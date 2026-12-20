; Inno Setup 6 script for Bluetooth-Sound-Keep
; Local build:  iscc installer\setup.iss
; CI build:     iscc /DMyAppVersion=0.1.0 /DMyOutputBaseFilename=Bluetooth-Sound-Keep-v0.1.0-windows-x86_64-setup installer\setup.iss

#ifndef MyAppVersion
  #define MyAppVersion "1.0.0"
#endif

#ifndef MyOutputBaseFilename
  #define MyOutputBaseFilename "Bluetooth-Sound-Keep-v" + MyAppVersion + "-windows-x86_64-setup"
#endif

#define MyAppName "Bluetooth-Sound-Keep"
#define MyAppPublisher "Bluetooth-Sound-Keep"
#define MyAppURL "https://github.com/beinimaliesi/Bluetooth-Sound-Keep"
#define MyAppExeName "Bluetooth-Sound-Keep.exe"

[Setup]
; Fixed AppId ensures upgrades replace the previous installation cleanly
AppId={{7E8B4C2A-9D1F-4B6E-8A3C-5F2D1E9B4A7C}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}/releases
; Detect running tray instance via the app's single-instance mutex
AppMutex=Local\Bluetooth-Sound-Keep-GPUI-SingleInstance
; Per-user install by default (no UAC admin prompt required); user can still choose all users
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename={#MyOutputBaseFilename}
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked
Name: "autostart"; Description: "Start minimized to system tray on Windows login"; GroupDescription: "Startup:"

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
; Matches src/platform/autostart.rs HKCU Run key
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Bluetooth-Sound-Keep"; ValueData: """{app}\{#MyAppExeName}"" --minimized"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: dirifempty; Name: "{app}"
