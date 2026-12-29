; =============================================================================
; Bypass Browser — Inno Setup 6 Windows Installer Script
; Produces BypassBrowser-Windows-x64-Setup.exe (zero ZIP extraction required).
; Author: Chirag Chanchal (chiragchanchal2345@gmail.com)
; =============================================================================

#ifndef MyAppVersion
  #define EnvVer GetEnv("BYPASS_BUILD_VERSION")
  #if EnvVer != ""
    #define MyAppVersion EnvVer
  #else
    #define MyAppVersion "2.0.3"
  #endif
#endif

#define MyAppName "Bypass Browser"
#define MyAppPublisher "Chirag Chanchal"
#define MyAppURL "https://chiragchanchal.github.io/Bypass-Browser/"
#define MyAppExeName "BypassBrowser.exe"

[Setup]
AppId={{9E5A3D4B-7D6F-4C9B-B19F-8F7230A1C8E1}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL=https://github.com/chiragchanchal/Bypass-Browser/issues
AppUpdatesURL=https://github.com/chiragchanchal/Bypass-Browser/releases
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=BypassBrowser-Windows-x64-Setup
SetupIconFile=..\..\assets\app_icon.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
CloseApplicationsFilter=*.exe
RestartApplications=no
VersionInfoVersion={#MyAppVersion}.0
VersionInfoCompany={#MyAppPublisher}
VersionInfoProductName={#MyAppName}
VersionInfoDescription=Bypass Browser Windows Setup

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Dirs]
Name: "{app}\extensions"

[Files]
Source: "..\..\dist\BypassBrowser\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\dist\BypassBrowser\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\..\dist\BypassBrowser\startpage\*"; DestDir: "{app}\startpage"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "..\..\dist\BypassBrowser\extensions\*"; DestDir: "{app}\extensions"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"
Name: "{group}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
