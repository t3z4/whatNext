; whatNext Windows installer (Inno Setup 6).
;
; Per-user install, no administrator rights needed. The
; AppId is fixed, so installing again over an existing copy
; updates it in place, and installing the same version again
; replaces the program files, which acts as a repair.
; Silent installs work with /VERYSILENT.
;
; Build: stage whatNext.exe and whatNext.ico next to this
; script, then run: ISCC.exe whatNext.iss

#ifndef AppVersion
  #define AppVersion "0.3.0"
#endif

[Setup]
AppId={{9A5D0F57-CF2C-4DBD-9864-CF350C36DE05}
AppName=whatNext
AppVersion={#AppVersion}
AppVerName=whatNext {#AppVersion}
AppPublisher=t3z4
AppPublisherURL=https://github.com/t3z4/whatNext
AppSupportURL=https://github.com/t3z4/whatNext/issues
AppUpdatesURL=https://github.com/t3z4/whatNext/releases
DefaultDirName={localappdata}\Programs\whatNext
DefaultGroupName=whatNext
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputBaseFilename=whatNext-Setup
SetupIconFile=whatNext.ico
UninstallDisplayName=whatNext
UninstallDisplayIcon={app}\whatNext.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "whatNext.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "whatNext.ico"; DestDir: "{app}"; Flags: ignoreversion
; The bundled spell-check dictionaries carry license terms
; that must ship with the binary: install the notice and both
; license texts under {app}\licenses\dicts.
Source: "dict-licenses\NOTICE.md"; DestDir: "{app}\licenses\dicts"; Flags: ignoreversion
Source: "dict-licenses\README-en_US.txt"; DestDir: "{app}\licenses\dicts"; Flags: ignoreversion
Source: "dict-licenses\LICENSE-id_ID"; DestDir: "{app}\licenses\dicts"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\whatNext"; Filename: "{app}\whatNext.exe"; IconFilename: "{app}\whatNext.ico"
Name: "{userdesktop}\whatNext"; Filename: "{app}\whatNext.exe"; IconFilename: "{app}\whatNext.ico"; Tasks: desktopicon

[Registry]
; The app writes this Run value itself when the start at login
; setting is on (see autostart.rs; the value name there and here
; are a matched pair, pinned by an app test). The entry here is
; cleanup-only (ValueType: none writes nothing): installation
; must not create or replace the value, because autostart is
; default-off and only the user's own setting turns it on. The
; installer owns the cleanup, so uninstalling removes the
; value even though the running app created it.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "whatNext"; Flags: uninsdeletevalue

; The link scheme: whatNext. The portable executable writes the
; identical keys itself at startup (see deep_link.rs); the
; installer owns them here. Uninstall removes a scheme key
; only while it still points at this install (see the [Code]
; section below): the portable copy registers the same keys
; for its own path, and an unconditional uninsdeletekey would
; delete the portable copy's registration along with the
; installed one.
Root: HKCU; Subkey: "Software\Classes\whatNext"; ValueType: string; ValueData: "URL:whatNext Protocol"
Root: HKCU; Subkey: "Software\Classes\whatNext"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\whatNext\DefaultIcon"; ValueType: string; ValueData: """{app}\whatNext.exe,0"""
Root: HKCU; Subkey: "Software\Classes\whatNext\shell\open\command"; ValueType: string; ValueData: """{app}\whatNext.exe"" ""%1"""

[Run]
Filename: "{app}\whatNext.exe"; Description: "Launch whatNext"; Flags: nowait postinstall skipifsilent

[Code]
// Uninstall removes a link-scheme key only while its open
// command still points at this install: the portable
// executable registers the same keys for its own path (see
// deep_link.rs), so deleting the key unconditionally would
// take the portable copy's registration with the installed
// one. A key the portable copy owns is left alone, and the
// portable copy re-registers it on its next startup.
function SchemeCommandPointsAtInstall(const Scheme: String): Boolean;
var
  Command: String;
begin
  Result := RegQueryStringValue(HKCU, 'Software\Classes\' + Scheme + '\shell\open\command', '', Command)
    and (Command = '"' + ExpandConstant('{app}\whatNext.exe') + '" "%1"');
end;

procedure DeleteSchemeKeyIfInstalled(const Scheme: String);
begin
  if SchemeCommandPointsAtInstall(Scheme) then
    RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\' + Scheme);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    DeleteSchemeKeyIfInstalled('whatNext');
  end;
end;
