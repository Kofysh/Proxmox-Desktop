#define AppName "Proxmox Desktop"
#define AppExe "proxmox-desktop.exe"
#ifndef AppVersion
  #define AppVersion "0.1.7"
#endif
#ifndef BinaryDir
  #define BinaryDir "..\target\x86_64-pc-windows-msvc\release"
#endif

[Setup]
; Keep this AppId so an upgrade replaces the existing installation.
AppId={{BD582587-4B09-4FBF-AC90-09E8F05F293C}
AppName={#AppName}
AppVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\ProxmoxDesktop
; Upgrades keep the directory already recorded for this AppId.
UsePreviousAppDir=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\installer
OutputBaseFilename=proxmox-desktop-{#AppVersion}-setup-win-x64
WizardStyle=modern
SetupIconFile=..\app\assets\proxmox-desktop.ico
UninstallDisplayIcon={app}\{#AppExe}

; Drop the previous filename and shortcut when upgrading in the same directory.
[InstallDelete]
Type: files; Name: "{app}\proxmox-desktop-rs.exe"
Type: files; Name: "{userprograms}\Proxmox Desktop (Rust).lnk"

[Files]
Source: "..\LICENSE"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "{#BinaryDir}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion

Source: "..\app\fonts\*-OFL.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"
