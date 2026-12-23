; Builds the Myanglish installer with Inno Setup 6.3 or later. From the repo root:
;   cargo build --release -p windows-tsf --target x86_64-pc-windows-msvc --target i686-pc-windows-msvc
;   cargo run --release -p engine-cli -- build-dict --dict data/dict.tsv
;   ISCC /DAppVersion=<version> /DDict=dict-<version> installer\windows\myanglish.iss
; The installer is written to target\installer.

#ifndef AppVersion
  #error Pass /DAppVersion=<the version in Cargo.toml>
#endif
#ifndef Dict
  #error Pass /DDict=<the name of the dictionary folder in data>
#endif
#define Repo SourcePath + "..\.."
#define Url "https://github.com/zeyarwinthu/myanglish"
#define Dll "myanglish_tsf-" + AppVersion + ".dll"
; The DLL has the icon in it.
#define Icon "{app}\x64\" + Dll

[Setup]
AppId={{60822113-D064-49A3-A871-8F5F4580C485}
AppName=Myanglish
AppVersion={#AppVersion}
AppVerName=Myanglish {#AppVersion}
AppPublisher=Myanglish
AppPublisherURL={#Url}
AppSupportURL={#Url}/issues
VersionInfoVersion={#Copy(AppVersion, 1, Pos("-", AppVersion + "-") - 1)}
DefaultDirName={autopf}\Myanglish
DisableDirPage=yes
DefaultGroupName=Myanglish
DisableProgramGroupPage=yes
DisableWelcomePage=no
PrivilegesRequired=admin
UsedUserAreasWarning=no
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0
CloseApplications=no
WizardStyle=modern
SetupIconFile={#Repo}\windows-tsf\myanglish.ico
UninstallDisplayIcon={#Icon}
Compression=lzma2
SolidCompression=yes
SetupLogging=yes
OutputDir={#Repo}\target\installer
OutputBaseFilename=Myanglish-Setup-{#AppVersion}

; Older versions. A file that an app still has open stays until the next update or uninstall.
[InstallDelete]
Type: files; Name: "{app}\x86\myanglish_tsf-*.dll"
Type: files; Name: "{app}\x64\myanglish_tsf-*.dll"
Type: filesandordirs; Name: "{app}\dict-*"

; A dictionary folder is never changed in place: apps have its files mapped. The DLL names carry
; the version, so an update needs no restart. The 64-bit DLL registers last.
[Files]
Source: "{#Repo}\data\{#Dict}\*"; DestDir: "{app}\{#Dict}"; Flags: onlyifdoesntexist uninsrestartdelete
Source: "{#Repo}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "{#Repo}\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Repo}\THIRD_PARTY_LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "switch.cmd"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Repo}\target\i686-pc-windows-msvc\release\myanglish_tsf.dll"; DestDir: "{app}\x86"; DestName: "{#Dll}"; Flags: 32bit regserver ignoreversion restartreplace uninsrestartdelete
Source: "{#Repo}\target\x86_64-pc-windows-msvc\release\myanglish_tsf.dll"; DestDir: "{app}\x64"; DestName: "{#Dll}"; Flags: 64bit regserver ignoreversion restartreplace uninsrestartdelete

[Registry]
Root: HKLM64; Subkey: "SOFTWARE\Myanglish"; ValueType: string; ValueName: "Dictionary"; ValueData: "{app}\{#Dict}"; Flags: uninsdeletekey
; Windows leaves this key behind, empty, when the DLLs unregister.
Root: HKLM64; Subkey: "SOFTWARE\Microsoft\CTF\TIP\{{DC8BBF17-9153-489E-BEB5-D41A24934781}"; Flags: dontcreatekey uninsdeletekey

[Icons]
Name: "{group}\Turn Myanglish off"; Filename: "{app}\switch.cmd"; Parameters: "off"; IconFilename: "{#Icon}"
Name: "{group}\Turn Myanglish on"; Filename: "{app}\switch.cmd"; Parameters: "on"; IconFilename: "{#Icon}"
Name: "{group}\Report a Myanglish problem"; Filename: "{#Url}/issues/new/choose"; IconFilename: "{#Icon}"

[Run]
Filename: "ms-settings:regionlanguage"; Description: "Open the Windows language settings to add the keyboard"; Flags: postinstall shellexec nowait skipifsilent

[Messages]
WelcomeLabel2=This installs [name/ver], a keyboard that turns Myanglish typing into Myanmar text.%n%nThis is a test version. What you type stays on this PC.
FinishedLabel=Myanglish is installed.%n%nTo use it, add Myanmar (Burmese) in the Windows language settings, then add the Myanglish keyboard to it. Switch keyboards with Win+Space.%n%nRestart the apps you want to type in.

[Code]
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Roaming: String;
begin
  if Step <> usPostUninstall then
    Exit;
  DelTree(ExpandConstant('{localappdata}\Myanglish'), True, True, True);
  Roaming := ExpandConstant('{userappdata}\Myanglish');
  if not DirExists(Roaming) or UninstallSilent then
    Exit;
  if MsgBox('Keep the words Myanglish learned from you, and your settings?', mbConfirmation, MB_YESNO) = IDNO then
  begin
    DeleteFile(Roaming + '\user.tsv');
    DeleteFile(Roaming + '\user.tsv.tmp');
    DeleteFile(Roaming + '\config.toml');
    RemoveDir(Roaming);
  end;
end;
