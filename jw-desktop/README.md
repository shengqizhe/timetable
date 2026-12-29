# 课表邮件助手（jw-desktop）

大连医科大学中山学院教务系统（<https://jw.dmuzs.edu.cn>）桌面小工具：Rust + egui/eframe 编写，Windows 单 exe。

输入账号、密码、收件邮箱和开学时间 → 点击「获取课表并发送邮件」→ 自动完成：

1. 调 `POST /api/userInfo/auth` 登录教务系统（接口不需要验证码）
2. 读取默认学期和学生信息（姓名、学号、专业班级）
3. 按「开学时间」推算**下周**是第几教学周（下周一 ~ 下周日）
4. 调 `/api/process/execute` 拉取该周课程（含教师）与该周考试
5. 生成 HTML 课表邮件（表格 + 内联 CSS，适配 QQ 邮箱 / 163 邮箱），正文包含：
   **学校名称 + 学生姓名 + 学号 + 专业班级 + 学年学期 + 下周课表**
6. 通过 QQ 邮箱 SMTP（`smtp.qq.com:465`）**只发送给界面上填写的收件邮箱**（无抄送、无密送；`.env` 里的发件邮箱仅用于 SMTP 登录认证，不会收到邮件副本）

## 界面

- 账号（学号）——默认取 `.env` 的 `JW_ACCOUNT`
- 密码——默认取 `.env` 的 `JW_PASSWORD`（不保存到本地设置）
- 邮箱（收件人）——本地保存
- 开学时间（**自绘日历选择器**，点击日期栏弹出日历，不能手动输入；显示格式 `YYYY-MM-DD`，选第一周周一，默认 `2026-08-31`）——本地保存
  - 样式与界面统一的蓝白主题：白色圆角卡片 + 轻阴影；顶部 `« ‹ 年月 › »` 翻年/翻月；星期表头「一 二 三 四 五 六 日」；选中日期为蓝底白字胶囊，今天为蓝色描边，悬浮为浅蓝底，非本月日期为浅灰字；底部「关闭」按钮
  - 点击日期即选中并保存，同时关闭弹窗；按 Esc、点击弹窗/日期栏以外区域也会关闭
  - 日期下方实时显示推算结果，例如：`今天 2026-12-29 → 下周为第 19 周（2027-01-04 ~ 2027-01-10）`
  - 周次算法：`下周周一 - 开学时间` 的天数整除 7 再加 1（今天周二，下周一为 +6 天；今天周一，下周一为 +7 天）
- 「获取课表并发送邮件」按钮 + 运行状态日志

本地设置保存在 `%APPDATA%\jw-timetable\settings.json`（账号、收件邮箱、开学时间；**不保存密码**）。

## 敏感配置 `.env`（不提交 git）

项目根 `.gitignore` 已忽略 `.env`、`.env.*`（只保留 `.env.example`）。

`.env`（已在 `代码\.env` 写好，程序会从「当前目录 / exe 所在目录 / 上级目录」自动查找）：

```dotenv
# 教务系统账号密码
JW_ACCOUNT=你的学号
JW_PASSWORD=你的教务密码

# 发件邮箱（QQ 邮箱 SMTP）
SMTP_HOST=smtp.qq.com
SMTP_PORT=465
SMTP_USER=你的发件邮箱@qq.com
SMTP_PASS=你的SMTP授权码
SMTP_FROM_NAME=课表邮件助手
```

| 变量 | 说明 |
| --- | --- |
| `JW_ACCOUNT` | 教务系统账号（学号） |
| `JW_PASSWORD` | 教务系统密码 |
| `SMTP_HOST` / `SMTP_PORT` | SMTP 服务器，默认 `smtp.qq.com` / `465`（SSL） |
| `SMTP_USER` | 发件邮箱地址 |
| `SMTP_PASS` | 发件邮箱的 SMTP 授权码（QQ 邮箱是授权码，不是登录密码） |
| `SMTP_FROM_NAME` | 发件人显示名，默认「课表邮件助手」 |

分发 exe 时把 `.env` 放在 exe 同目录即可；也可以用 `JW_ENV_FILE` 环境变量指定路径，或直接用进程环境变量覆盖同名键。

## 编译

环境：Rust stable（本机为 `x86_64-pc-windows-gnu` 工具链，rustc 1.101）+ GNU binutils（`as.exe` / `dlltool.exe`，可由 MinGW-w64 或 MSYS2 提供）。用 MSVC 工具链 + VS Build Tools 也可编译。

本机构建命令（`D:\opencode_data\mingw-tools` 放了从 MSYS2 镜像取的最小 binutils，供 Rust 内置 dlltool 调用 `as.exe`）：

```powershell
cd 代码\jw-desktop
$env:Path = "$env:USERPROFILE\.cargo\bin;D:\opencode_data\mingw-tools;$env:Path"
cargo build --release
Copy-Item D:\opencode_data\jw-desktop-target\release\jw-desktop.exe .\jw-desktop.exe -Force
```

说明：
- 项目 `.cargo\config.toml` 把 `target-dir` 设为纯英文绝对路径 `D:/opencode_data/jw-desktop-target`，因为 GNU ld 无法写出带中文的路径；换机器/换目录/换 MSVC 工具链时可删除或改成任意纯英文绝对路径。
- 已编译好的 release 版就在 `代码\jw-desktop\jw-desktop.exe`（约 5.4 MB，单文件，无控制台窗口）。

## 运行

```powershell
# 图形界面（双击 代码\jw-desktop\jw-desktop.exe 即可；同目录或上级目录有 .env 即可读取配置）
.\jw-desktop.exe

# 命令行模式（测试/调试用）：只生成 HTML 不发信
.\jw-desktop.exe --cli --dry-run --out-html out.html
# 实际发送
.\jw-desktop.exe --cli --to someone@qq.com
# 指定「今天」测试周次推算（例如按 2026-12-21 算下周为第 18 周）
.\jw-desktop.exe --cli --dry-run --today 2026-12-21 --out-html out.html
```

CLI 参数：`--account`、`--password`、`--to`、`--start YYYY-MM-DD`、`--today YYYY-MM-DD`（测试周次推算）、`--dry-run`、`--out-html <路径>`。`--help` 查看说明。
CLI 中账号/密码默认取 `.env`，收件邮箱和开学时间默认取本地设置；`--dry-run` 不需要配置 `SMTP_USER/SMTP_PASS`。

## 代码结构

```
src/
├── main.rs      # 入口：GUI（eframe/egui）+ CLI 模式；界面、字体（微软雅黑）、状态日志
├── config.rs    # 加载 .env，SMTP 发件配置
├── settings.rs  # 本地设置（%APPDATA%\jw-timetable\settings.json）
├── api.rs       # 教务接口：登录、学期、学生信息、周课表、周考试
├── timetable.rs # 数据模型、JSON 解析、周次推算（含单元测试）、课表网格
├── html.rs      # 邮件 HTML（内联 CSS 表格）+ 纯文本兜底
├── mail.rs      # lettre 发送 SMTP 邮件
└── pipeline.rs  # 完整业务流程编排
```

## 测试

```powershell
cargo test          # 周次推算、邮箱校验、.env 解析单元测试（8 项）
```

## 已完成的实测（2026-12-29）

- 单元测试 8/8 通过。
- `--cli --dry-run`：用真实学生账号登录成功，按 2026-08-31 开学推算下周为第 19 周（2027-01-04 ~ 2027-01-10）；按 `--today 2026-12-21` 推算为第 18 周（2026-12-28 ~ 2027-01-03），生成含 2 门课程 + 1 场考试的 HTML 邮件。
- 用 `.env` 中配置的 QQ 邮箱实际发送成功（第 19 周：4 场考试）。邮件**只发给界面里填写的收件邮箱**（`To` 只有一个，无抄送/密送）；发件邮箱仅用于 SMTP 登录认证，不会收到副本。
- GUI 截图见 `代码\输出\桌面程序界面.png`，邮件 HTML 预览见 `代码\输出\邮件预览_第18周.png`、`邮件预览_第19周.png`。

## 说明

- 课表邮件是「下周（下周一 ~ 下周日）」的周课表，包含当周课程（教师、教室、学分、类型）和当周考试安排。
- 若推算出的周次该周没有课（如假期/学期结束），邮件仍会发送，课表区域显示「下周暂无课程或考试安排」。
- 教务接口与前端逻辑的详细逆向说明见上一级目录的 `README.md`。
