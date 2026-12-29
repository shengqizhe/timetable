# 大连医科大学中山学院 · 课表助手

针对教务系统 <https://jw.dmuzs.edu.cn> 的课表工具集：

- **`课表邮件助手.exe`**（Rust 桌面程序，根目录）：输入账号 / 密码 / 收件邮箱 / 开学时间，一键获取**下周课表**并渲染成 HTML 邮件发送到收件邮箱。
- **Python 脚本**（`代码/`）：接口验证、学期课表抓取导出（Excel / CSV / JSON）、真实浏览器登录截图。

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

## 注意

- `.env` 和 `输出/` 含明文密码 / 授权码 / 真实姓名学号等个人信息，已被 `.gitignore` 忽略，请勿提交到公共仓库或外发；需要分享时使用 `.env.example`。
- 站点证书链在部分环境不完整，`requests`/Playwright 均关闭了证书校验；Rust `reqwest` 使用默认证书校验（本机实测正常）。
