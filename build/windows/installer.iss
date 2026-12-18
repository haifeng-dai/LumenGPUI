; Lumen Windows 安装程序脚本 (Inno Setup)
; 下载 Inno Setup: https://jrsoftware.org/isdl.php

#define MyAppName "LumenGPUI"
#ifndef MyAppVersion
  #define MyAppVersion "0.1.6"
#endif
#define MyAppPublisher "Lumen Team"
#define MyAppURL "https://github.com/LumenLib/Lumen"
#define MyAppExeName "lumen-gpui.exe"

[Setup]
; 应用基本信息
AppId={{B7F4C2D9-6E8A-4B3C-9D1E-2F5A7C8B9E04}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
; LicenseFile=LICENSE
OutputDir=..\..\dist
OutputBaseFilename=LumenGPUI-{#MyAppVersion}-Windows-x64-Setup
SetupIconFile=..\..\assets\app_icon.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
; Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion (已排除)
; 如果有 DLL 依赖，取消下面的注释
; Source: "target\release\*.dll"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[Registry]
Root: HKLM; Subkey: "Software\{#MyAppName}"; Flags: uninsdeletekeyifempty
Root: HKLM; Subkey: "Software\{#MyAppName}"; ValueType: string; ValueName: "InstallPath"; ValueData: "{app}"
