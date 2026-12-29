# 大连医科大学中山学院 · 课表助手

针对教务系统 <https://jw.dmuzs.edu.cn> 的课表工具集：

- **`课表邮件助手.exe`**（Rust 桌面程序，根目录）：输入账号 / 密码 / 收件邮箱 / 开学时间，一键获取**下周课表**并渲染成 HTML 邮件发送到收件邮箱。
- **Python 脚本**（`代码/`）：接口验证、学期课表抓取导出（Excel / CSV / JSON）、真实浏览器登录截图。

## 目录结构

```
20261229-课表/                      # 项目根目录：非代码文件都放这里
├── .env                           # 【敏感，不提交 git】教务账号密码 + 发件邮箱 SMTP 配置
├── .env.example                   # .env 模板（可提交）
├── .gitignore
├── .github/workflows/build.yml    # GitHub Actions：自动测试、构建 Windows exe，打 v* 标签自动发 Release
├── 课表邮件助手.exe                # Rust 桌面程序 release 版（单文件，约 5.4 MB）
├── README.md
├── 输出/                           # 运行产物（含个人信息，默认不入库）
│   ├── 首页截图.png / 学期课表查询截图.png / 周课表查询截图.png
│   ├── 课表_学期.xlsx / .csv / .json
│   ├── 桌面程序界面.png / 日期选择器弹窗.png
│   └── 邮件预览_第18周.png / 邮件预览_第19周.png / .html
└── 代码/                           # 所有源代码
    ├── .gitignore
    ├── jw-desktop/                # Rust 桌面程序源码
    │   ├── Cargo.toml / Cargo.lock
    │   ├── .cargo/config.toml     # 本机构建目录配置（纯英文路径）
    │   └── src/
    │       ├── main.rs            # 入口：GUI（eframe/egui）+ CLI 模式；界面、自绘日历、字体
    │       ├── config.rs          # 加载 .env，SMTP 发件配置
    │       ├── settings.rs        # 本地设置（%APPDATA%\jw-timetable\settings.json）
    │       ├── api.rs             # 教务接口：登录、学期、学生信息、周课表、周考试
    │       ├── timetable.rs       # 数据模型、JSON 解析、周次推算（含单元测试）、课表网格
    │       ├── html.rs            # 邮件 HTML（内联 CSS 表格）+ 纯文本兜底
    │       ├── mail.rs            # lettre 发送 SMTP 邮件
    │       └── pipeline.rs        # 完整业务流程编排 + 入参校验
    ├── jw_api.py                  # requests 版教务接口客户端
    ├── export_schedule.py         # 课表整理与导出：JSON / CSV / Excel（含网格 Sheet）
    ├── get_schedule.py            # 抓取学期课表、周课表、周考试并校验导出
    ├── screenshot.py              # Playwright 驱动本机 Chrome 登录并截图
    └── run_all.py                 # 一键执行 screenshot.py + get_schedule.py
```

> 编译缓存目录不在项目内：GNU ld 无法往含中文的路径写文件，`代码/jw-desktop/.cargo/config.toml` 把 cargo 的 `target-dir` 设为 `D:/opencode_data/jw-desktop-target`；另有一个从 MSYS2 镜像取的最小 binutils 放在 `D:\opencode_data\mingw-tools`（提供 `as.exe` 给 Rust 的 dlltool 调用）。

## 敏感配置 `.env`（不提交 git）

`.env` 放在**根目录**，桌面程序和 Python 脚本都会自动找到它（模板见 `.env.example`）。项目 `.gitignore` 已忽略 `.env`、`.env.*`，只保留 `.env.example`。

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
| `SMTP_USER` | 发件邮箱地址（仅用于 SMTP 登录认证） |
| `SMTP_PASS` | 发件邮箱的 SMTP 授权码（QQ 邮箱是授权码，不是登录密码） |
| `SMTP_FROM_NAME` | 发件人显示名，默认「课表邮件助手」 |

- 查找顺序：环境变量 `JW_ENV_FILE` → 当前工作目录及其上级目录的 `.env` → 程序所在目录及其上级目录的 `.env`（最多 5 层）；进程环境变量里已有的键不会被 `.env` 覆盖。
- 分发时把 `.env` 放在 exe 同目录即可。

## 桌面程序：课表邮件助手

### 使用

双击根目录 `课表邮件助手.exe`：

- **账号（学号）**：默认取 `.env` 的 `JW_ACCOUNT`（可改，本地保存）
- **密码**：默认取 `.env` 的 `JW_PASSWORD`（不保存到本地设置）
- **邮箱（收件人）**：手动填写，本地保存
- **开学时间**：自绘蓝白风格**日历选择器**（不能手动输入），点日期栏弹出日历，`« ‹ 年月 › »` 翻年/翻月，点击日期即选中并保存，按 Esc 或点击外部关闭；默认 `2026-08-31`（第一周周一）
  - 下方实时显示推算结果，例如：`今天 2026-12-29 → 下周为第 19 周（2027-01-04 ~ 2027-01-10）`
  - 周次算法：`下周周一 - 开学时间` 的天数整除 7 再加 1（今天周二，下周一为 +6 天；今天周一，下周一为 +7 天）
- 点击「获取课表并发送邮件」，一步完成并显示运行日志：

1. `POST /api/userInfo/auth` 登录（接口不需要验证码）
2. 读取默认学期和学生信息（姓名、学号、专业班级）
3. 按开学时间推算下周周次，调 `/api/process/execute` 拉取该周课程（含教师）与该周考试
4. 生成 HTML 课表邮件（表格 + 内联 CSS，适配 QQ 邮箱 / 163 邮箱），正文包含：
   **学校名称（大连医科大学中山学院）+ 学生姓名 + 学号 + 专业班级 + 学年学期 + 下周课表**
5. 通过 QQ 邮箱 SMTP（`smtp.qq.com:465`）**只发给界面填写的收件邮箱**（无抄送、无密送；发件邮箱仅用于 SMTP 登录认证）

本地设置：`%APPDATA%\jw-timetable\settings.json`（账号、收件邮箱、开学时间；不保存密码）。

### 命令行模式（测试/调试）

```powershell
# 只生成 HTML 不发信（不需要配置 SMTP_USER/SMTP_PASS）
.\课表邮件助手.exe --cli --dry-run --out-html out.html
# 实际发送
.\课表邮件助手.exe --cli --to someone@qq.com
# 指定「今天」测试周次推算
.\课表邮件助手.exe --cli --dry-run --today 2026-12-21 --out-html out.html
```

参数：`--account`、`--password`、`--to`、`--start YYYY-MM-DD`、`--today YYYY-MM-DD`、`--dry-run`、`--out-html <路径>`，`--help` 查看说明。

### 编译（Rust）

环境：Rust stable（本机 `x86_64-pc-windows-gnu`，rustc 1.101）+ GNU binutils（`as.exe` 供 dlltool 调用）。用 MSVC 工具链 + VS Build Tools 也可编译。

```powershell
cd 代码\jw-desktop
$env:Path = "$env:USERPROFILE\.cargo\bin;D:\opencode_data\mingw-tools;$env:Path"
cargo test                        # 8 项单元测试：周次推算、邮箱校验、.env 解析
cargo build --release             # 产物：D:\opencode_data\jw-desktop-target\release\jw-desktop.exe
Copy-Item D:\opencode_data\jw-desktop-target\release\jw-desktop.exe ..\..\课表邮件助手.exe -Force
```

### GitHub Actions 自动构建 / 发布

工作流文件：`.github/workflows/build.yml`（Windows runner + MSVC 工具链，不影响本地 GNU 工具链）。

| 触发条件 | 执行内容 |
| --- | --- |
| push 到 `main` / `dev`、向 `main` / `dev` 提 PR、手动 `workflow_dispatch` | `cargo test --locked` → `cargo build --release --locked` → 打包 `课表邮件助手.exe` + `.env.example` 为 `课表邮件助手-windows-x64.zip` → 上传为 Actions Artifact（名称 `jw-desktop-windows-x64`，保留 30 天） |
| 推送 `v` 开头的标签（如 `v0.1.0`） | 在上述构建基础上自动创建 GitHub Release，并把 zip 作为 Release 附件上传（release notes 自动生成） |

说明：
- CI 中通过环境变量 `CARGO_TARGET_DIR=target` 覆盖 `.cargo/config.toml` 里本机专用的 `target-dir`（`D:/opencode_data/...`），构建缓存由 `Swatinem/rust-cache@v2` 管理。
- 构建产物只包含 exe 与 `.env.example`，**不包含 `.env`、`输出/`** 等敏感/个人信息。
- 发布新版本：
  ```powershell
  git tag v0.1.0
  git push origin v0.1.0
  ```
  然后到 GitHub 仓库的 **Actions** 页面查看构建进度，**Releases** 页面下载 `课表邮件助手-windows-x64.zip`。

## Python 脚本（`代码/`）

依赖：Python 3.10+、`requests`、`openpyxl`、`playwright`，本机已安装 Chrome。

```powershell
cd 代码

# 一键：登录截图 + 抓取课表并导出到 根目录/输出
python run_all.py

# 只截图（--headed 可看到浏览器窗口）
python screenshot.py
python screenshot.py --headed

# 只抓课表（可指定学期 / 周次 / 输出目录）
python get_schedule.py
python get_schedule.py --week 8
python get_schedule.py --term 202601 --outdir ..\输出
```

- 账号密码默认读取根目录 `.env` 的 `JW_ACCOUNT` / `JW_PASSWORD`，也可用 `--account/--password` 或进程环境变量传入。
- 脚本默认把结果写到 `根目录/输出/`。
- 登录页验证码是前端用 canvas 随机生成并画出来的（不是后端图形验证码接口），`screenshot.py` 通过 `#loginContainer.__vue__.code` 读取明文后填入弹窗；登录后页面有 `/api/ws` 长轮询，所以不能等 `networkidle`。

## 接口逆向说明（来自前端 `app.js`）

站点是 Vue 低代码 SPA，所有接口都是 `POST https://jw.dmuzs.edu.cn/api/<path>`，响应统一为
`{"result": 0, "errorMessage": null, "data": ...}`（`0` 成功、`1` 未登录/无权限、`9` 业务错误）。

1. **登录**：`POST /api/userInfo/auth`，body `{"userId": "<学号>", "password": "..."}`
   返回 `data.accessToken`（JWT）和 `data.userInfo`。之后请求头带 `access-token: <JWT>`。
   注意：`userInfo.userId` 是内部 32 位 ID，**不是学号**，后续课表查询用的是它。
2. **菜单**：`POST /api/siteInfo/menu`，`{"siteId": "default", "menuType": 2}`，可看到「课表查询」：
   - 学期课表查询：`groupId=7D33663FD14D3F78`，`pageId=A3FFBEBFDB713E27`
   - 周课表查询：`groupId=0C469C4123240277`，`pageId=A3FFBEBFDB713E27`
3. **业务数据/流程**：`POST /api/process/execute`，body 是请求数组，每项格式为
   `{"type": "P00", "stringData1": groupId, "stringData2": pageId, "stringData3": 数据源序号, "objData1": {...}, "objData3": {}}`
   - `P00` + `s3=3`：学期列表（`schoolTerm`）
   - `P00` + `s3=2`：学期周次（`termWeeks`，`{term_id}`）
   - `P00` + `s3=4`：按日期查当前教学周（`schoolCalendar`，`{date: "YYYY/M/D", term_id}`）
   - **`P00` + `s3=1`（学期课表页）**：`objData1={"student_id": 内部ID, "term_id": "202601", "search_course_flag": 1}` → 学期课表原始记录
   - **`P00` + `s3=1`（周课表页）**：`objData1={"week_num": 18, "student_id": 内部ID, "term_id": "202601", "search_course_flag": 1}` → 当周课程（含教师）
   - `P00` + `s3=8`：当周考试（`studentWeekExamTable`）
   - `P00` + `s3=5`：学生班级/专业信息（`studentClassInfo`）

## 课表字段说明

学期课表每条记录字段：`course_name`(课程名)、`day`(1-7 星期)、`section`(第几大节 1-5)、`week_num`(周次)、
`room_name`(教室，可能为空/网课)、`credit`(学分)、`teach_type`(0理论/1实践)、`course_type`(0必修/1选修)、
`exam_type`(0考试/1考查/2选修)、`main_flg`(是否主干)、`plan_id`(教学计划ID)。同一门课每周一条记录，
页面按 `授课类型-星期-节次-课程名-...-教室-特殊时间` 分组并把周次合并显示；Rust 与 Python 两侧都复刻了该合并逻辑。

大节时间对照（来自页面）：1-2节 08:00-09:30；3-4节 09:50-11:20；5-6节 13:20-14:50；7-8节 15:10-16:40；9-10节 17:30-19:00。

## 已验证结果（2026-12-29）

- 登录：使用真实学生账号登录成功，首页/课表页截图见 `输出/`。
- 学期课表：2026-2027学年第一学期（`term_id=202601`），**204 条**排课记录，合并同课程多周后 **47 个**条目，**15 门**课程。
- 周课表：第 18 周（2026-12-28 ~ 2027-01-03）2 门课程 + 1 场考试；按开学时间 `2026-08-31` 推算的下周为第 19 周（2027-01-04 ~ 2027-01-10），4 场考试。
- Rust 单元测试 8/8 通过；release 版 CLI 登录、生成邮件 HTML、SMTP 实际发送成功；GUI 自绘日历选择日期、保存设置实测通过。

## 注意

- `.env` 和 `输出/` 含明文密码 / 授权码 / 真实姓名学号等个人信息，已被 `.gitignore` 忽略，请勿提交到公共仓库或外发；需要分享时使用 `.env.example`。
- 站点证书链在部分环境不完整，`requests`/Playwright 均关闭了证书校验；Rust `reqwest` 使用默认证书校验（本机实测正常）。
