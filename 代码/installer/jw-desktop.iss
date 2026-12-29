; 课表邮件助手 - Inno Setup 安装脚本（Inno Setup 6.5+）
; 编译：ISCC.exe jw-desktop.iss /DMyAppVersion=0.2.0 [/O输出目录]
; 输出：jw-desktop-setup-x64.exe

#ifndef MyAppVersion
  #define MyAppVersion "0.3.0"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif
; 待打包的 release exe 路径（默认是 CI 中的构建产物；本机 GNU 工具链编译时可传 /DAppExePath=... 覆盖）
#ifndef AppExePath
  #define AppExePath "..\jw-desktop\target\release\jw-desktop.exe"
#endif

#define MyAppName "课表邮件助手"
#define MyAppPublisher "课表邮件助手"
#define MyAppExeName "课表邮件助手.exe"
#define MyAppURL "https://github.com/shengqizhe/timetable"

[Setup]
AppId={{8F3C2A1E-6B7D-4E9A-9C2F-3D5B7A9E1C4F}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir={#OutputDir}
OutputBaseFilename=jw-desktop-setup-x64
SetupIconFile=app.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes
RestartApplications=no
MinVersion=10.0

[Languages]
Name: "chinesesimplified"; MessagesFile: "ChineseSimplified.isl"

[Tasks]
Name: "desktopicon"; Description: "创建桌面快捷方式"; GroupDescription: "附加任务："; Flags: checkedonce

[Files]
Source: "{#AppExePath}"; DestDir: "{app}"; DestName: "{#MyAppExeName}"; Flags: ignoreversion
Source: "..\..\.env.example"; DestDir: "{app}"; Flags: ignoreversion
Source: "使用说明.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\使用说明"; Filename: "{app}\使用说明.txt"
Name: "{group}\卸载 {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "立即运行 {#MyAppName}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; 卸载时把程序在安装目录内产生的所有数据文件一并删除，做到彻底卸载
Type: files; Name: "{app}\.env"
Type: files; Name: "{app}\.env.bak"
Type: files; Name: "{app}\settings.json"
Type: dirifempty; Name: "{app}"
; 清理旧版本（v0.2.0 及以前）遗留在用户目录的数据
Type: filesandordirs; Name: "{userappdata}\jw-timetable"

[Code]
var
  EnvPage: TInputQueryWizardPage;

procedure InitializeWizard;
begin
  EnvPage := CreateInputQueryPage(wpSelectTasks,
    '配置教务账号与发件邮箱',
    '这些信息只会写入安装目录下的 .env 文件，安装完成后即可直接使用。',
    '请填写教务系统账号密码和发件邮箱（QQ 邮箱 SMTP）。全部留空则跳过，安装后可手动编辑安装目录下的 .env 文件。');
  EnvPage.Add('教务账号（学号）：', False);
  EnvPage.Add('教务系统密码：', True);
  EnvPage.Add('发件邮箱（QQ 邮箱）：', False);
  EnvPage.Add('发件邮箱 SMTP 授权码：', True);
end;

procedure RemoveLegacyAppData;
var
  LegacyDir: String;
begin
  // 旧版本曾把配置保存在 %APPDATA%\jw-timetable，这里在安装时顺手清理，避免残留
  LegacyDir := ExpandConstant('{userappdata}\jw-timetable');
  DeleteFile(LegacyDir + '\.env');
  DeleteFile(LegacyDir + '\.env.bak');
  DeleteFile(LegacyDir + '\settings.json');
  RemoveDir(LegacyDir);
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  EnvPath, Content: String;
  Account, Password, MailUser, MailPass: String;
begin
  if CurStep = ssPostInstall then
  begin
    RemoveLegacyAppData;
    Account  := Trim(EnvPage.Values[0]);
    Password := Trim(EnvPage.Values[1]);
    MailUser := Trim(EnvPage.Values[2]);
    MailPass := Trim(EnvPage.Values[3]);
    if (Account <> '') or (Password <> '') or (MailUser <> '') or (MailPass <> '') then
    begin
      // 只写入安装目录
      EnvPath := ExpandConstant('{app}\.env');
      if FileExists(EnvPath) then
        CopyFile(EnvPath, EnvPath + '.bak', False);
      Content := 'JW_ACCOUNT=' + Account + #13#10 +
                 'JW_PASSWORD=' + Password + #13#10 +
                 'SMTP_HOST=smtp.qq.com' + #13#10 +
                 'SMTP_PORT=465' + #13#10 +
                 'SMTP_USER=' + MailUser + #13#10 +
                 'SMTP_PASS=' + MailPass + #13#10;
      SaveStringToFile(EnvPath, Content, False);
    end;
  end;
end;
