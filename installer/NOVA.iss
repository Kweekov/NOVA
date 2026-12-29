#define AppVersion "10.0.0"
#define InstanceNames "Local\Nova.Workstation.1,Local\NOVA.7.Instance"
[Setup]
AppMutex={#InstanceNames}
AppId={{DBEFF09F-4FBC-4D7B-B9DD-24F86D800D92}
AppName=NOVA
AppVersion={#AppVersion}
AppVerName=NOVA 10
VersionInfoCompany=NOVA
VersionInfoDescription=NOVA 10 · Установка
VersionInfoProductName=NOVA
VersionInfoVersion={#AppVersion}.0
AppPublisher=NOVA
DefaultDirName={localappdata}\Programs\NOVA
DefaultGroupName=NOVA
DisableProgramGroupPage=yes
DisableWelcomePage=no
DisableDirPage=auto
DisableReadyPage=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
SetupIconFile=..\nova-rs\assets\nova.ico
UninstallDisplayName=NOVA 10
UninstallDisplayIcon={app}\NOVA.exe
WizardStyle=modern dark
WizardImageFile=sidebar.bmp
WizardSmallImageFile=mark.bmp
WizardImageStretch=yes
OutputDir=build
OutputBaseFilename=NOVA-10-Setup-x64
Compression=lzma2/normal
SolidCompression=yes
CloseApplications=no
RestartApplications=no
UsePreviousTasks=no

[Languages]
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[Messages]
ru.WelcomeLabel1=Установка NOVA 10
ru.WelcomeLabel2=Настраивай звук для каждой игры, управляй музыкой и переключай приложения прямо из панели NOVA.%n%nУстановка только для текущего пользователя. Автозапуск можно изменить в настройках NOVA.
ru.FinishedHeadingLabel=NOVA 10 установлена
ru.FinishedLabel=Открой NOVA из меню «Пуск». Если приложение уже работает, нажми на его значок рядом с часами.
ru.SelectTasksLabel2=Выбери дополнительные параметры установки.

ru.SetupAppRunningError=NOVA уже запущена.%n%nВ меню значка NOVA рядом с часами выбери «Выйти из NOVA», затем нажми «OK», чтобы продолжить установку.

[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; Check: HadDesktop
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; Flags: unchecked; Check: not HadDesktop
Name: "startup"; Description: "Запускать NOVA в трее при входе в Windows"; Check: HadStartup
Name: "startup"; Description: "Запускать NOVA в трее при входе в Windows"; Flags: unchecked; Check: not HadStartup

[InstallDelete]
; Only remove exact copies of the five obsolete runtime files deployed in 6.0 and 6.1.
Type: files; Name: "{app}\D3DCompiler_47_cor3.dll"; Check: FromV6('D3DCompiler_47_cor3.dll', 'A05F99734F7C4822FEFC12B367AF21FD0976ED6608752FB1E1E80B6ECE7ECBBB')
Type: files; Name: "{app}\PenImc_cor3.dll"; Check: FromV6('PenImc_cor3.dll', '7ABBBF1F9C64C08E69DEE3340B56623FF4809297BCBA42D7C92FB3C3DECF11D0')
Type: files; Name: "{app}\PresentationNative_cor3.dll"; Check: FromV6('PresentationNative_cor3.dll', '931AE412F521932B91DB1FAC7A10C1A5690721B08A5F6C86B767B5855F8B57DB')
Type: files; Name: "{app}\vcruntime140_cor3.dll"; Check: FromV6('vcruntime140_cor3.dll', 'D5E4D9A3E835FA679450145D6A7D94E36573A509317111904D9B3712C30D9066')
Type: files; Name: "{app}\wpfgfx_cor3.dll"; Check: FromV6('wpfgfx_cor3.dll', '4032BB15F41399123C77A7F02BB19037F213CB32A66159CF1B536BF5F9F1FF92')
Type: files; Name: "{userstartup}\NOVA (автозапуск).lnk"; Check: not WizardIsTaskSelected('startup')

[UninstallDelete]
Type: files; Name: "{userstartup}\NOVA (автозапуск).lnk"; Check: OwnStartup

[Files]
Source: "..\nova-rs\target\release\nova.exe"; DestDir: "{app}"; DestName: "NOVA.exe"; Flags: ignoreversion
Source: "payload\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

Source: "..\sdk\Workshop\pulse.novamod"; DestDir: "{app}\Workshop"; Flags: ignoreversion
Source: "..\sdk\Workshop\atelier.novamod"; DestDir: "{app}\Workshop"; Flags: ignoreversion
Source: "..\sdk\Workshop\series.novamod"; DestDir: "{app}\Workshop"; Flags: ignoreversion
Source: "..\sdk\Workshop\recap.novamod"; DestDir: "{app}\Workshop"; Flags: ignoreversion

[Icons]
Name: "{userstartup}\NOVA (автозапуск)"; Filename: "{app}\NOVA.exe"; WorkingDir: "{app}"; Parameters: "--startup"; Tasks: startup; Comment: "Запуск NOVA в области уведомлений"; Flags: uninsneveruninstall
Name: "{userprograms}\NOVA"; Filename: "{app}\NOVA.exe"; WorkingDir: "{app}"; Comment: "Игры, звук и музыка"
Name: "{userdesktop}\NOVA"; Filename: "{app}\NOVA.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\NOVA.exe"; WorkingDir: "{app}"; Flags: nowait; Check: RestartAfterUpdate
Filename: "{app}\NOVA.exe"; WorkingDir: "{app}"; Description: "Запустить NOVA"; Flags: nowait postinstall skipifsilent; Check: CanStartNova

[Code]
var
  StartupExists, DesktopExists: Boolean;

function InitializeSetup(): Boolean;
begin
  StartupExists := FileExists(ExpandConstant('{userstartup}\NOVA (автозапуск).lnk'));
  DesktopExists := FileExists(ExpandConstant('{userdesktop}\NOVA.lnk'));
  Result := True;
end;

function FromV6(FileName, ExpectedHash: String): Boolean;
var
  FullPath: String;
begin
  Result := False;
  FullPath := ExpandConstant('{app}\') + FileName;
  if not FileExists(FullPath) then exit;
  try
    Result := CompareText(GetSHA256OfFile(FullPath), ExpectedHash) = 0;
  except
    Log('Could not inspect previous runtime file. Leaving file in place.');
  end;
end;

function HadStartup(): Boolean;
begin
  Result := StartupExists;
end;

function HadDesktop(): Boolean;
begin
  Result := DesktopExists;
end;

function OwnStartup(): Boolean;
var
  Wsh, Link: Variant;
  FileName: String;
begin
  Result := False;
  FileName := ExpandConstant('{userstartup}\NOVA (автозапуск).lnk');
  if not FileExists(FileName) then exit;
  try
    Wsh := CreateOleObject('WScript.Shell'); Link := Wsh.CreateShortcut(FileName);
    Result := CompareText(Link.TargetPath, ExpandConstant('{app}\NOVA.exe')) = 0;
  except
    Log('Could not inspect NOVA shortcut.');
  end;
end;

function CanStartNova(): Boolean;
begin
  Result := not CheckForMutexes('{#InstanceNames}');
end;

function RestartAfterUpdate(): Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:NOVARESTART|0}') = '1') and CanStartNova();
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID = wpFinished) and not CanStartNova() then
    WizardForm.FinishedLabel.Caption := 'NOVA уже работает. Чтобы перейти на установленную версию, выбери «Выйти из NOVA» в меню значка NOVA в трее, затем открой NOVA из меню «Пуск».';
end;

