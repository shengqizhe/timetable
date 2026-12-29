# 教务系统登录截图 & 课表获取验证

站点：<https://jw.dmuzs.edu.cn>（大连医科大学中山学院 教务管理系统）

## 结论（2026-12-29 实测）

| 项目 | 结果 |
| --- | --- |
| 登录 | ✅ 成功（学号 + 密码登录，返回学生信息） |
| 首页截图 | ✅ `输出/首页截图.png`（1600×900，已登录状态） |
| 学期课表查询 | ✅ 可获取：2026-2027学年第一学期（`term_id=202601`），**204 条**排课记录，合并同课程多周后 **47 个**条目，**15 门**课程 |
| 周课表查询 | ✅ 可获取：当前第 **18** 周（2026-12-28 ~ 2027-01-03），2 条课程 + 1 场考试（病理学） |
| 课表页面截图 | ✅ `输出/学期课表查询截图.png`、`输出/周课表查询截图.png` |
| 导出结果 | ✅ `输出/课表_学期.xlsx`、`课表_学期.csv`、`课表_学期.json` |

> 说明：今天是 2026-12-29（第 18 周，学期末），所以本周课很少；学期课表包含第 1-4、6-18 周的全部排课。

## 目录结构

```
代码/
├── .env                 # 【敏感，不提交 git】教务账号密码 + 发件邮箱 SMTP 配置
├── .env.example         # .env 模板（可提交）
├── config.example.json  # 配置模板：复制为 config.json 并填写学号/密码（未入库）
├── config.json          # 仅站点地址（账号密码已移到 .env；本地文件，已 .gitignore）
├── jw-desktop/          # Rust 桌面程序：课表邮件助手（详见 jw-desktop/README.md）
├── jw_api.py            # 纯 requests 的教务接口客户端（登录、菜单、学期、学期课表、周课表、周考试）
├── export_schedule.py   # 课表整理与导出：课表网格、明细、JSON、CSV、Excel
├── get_schedule.py      # 入口 1：调接口抓课表并校验、导出、打印结论
├── screenshot.py        # 入口 2：Playwright 驱动本机 Chrome 真实登录并截图
├── run_all.py           # 一键执行上面两个入口
├── README.md
└── 输出/
    ├── 首页截图.png
    ├── 学期课表查询截图.png
    ├── 周课表查询截图.png
    ├── 课表_学期.xlsx      # Sheet: 学期课表(网格) / 课程明细 / 周课表(第18周) / 周课表明细 / 第18周考试 / 汇总
    ├── 课表_学期.csv       # 学期课表明细（UTF-8-SIG，Excel 可直接打开）
    ├── 课表_学期.json      # 原始接口返回 + 元信息
    ├── 桌面程序界面.png     # Rust 桌面程序界面截图
    ├── 邮件预览_第18周.png  # 邮件 HTML 渲染预览（课程卡 + 考试卡）
    ├── 邮件预览_第19周.png / .html  # 下周（第19周）邮件预览
```

## 运行

依赖：Python 3.10+、`requests`、`openpyxl`、`playwright`，本机已安装 Chrome。

```powershell
cd D:\opencode_data\20261229-课表\代码

# 一键：登录截图 + 抓取课表
python run_all.py

# 只截图（--headed 可看到浏览器窗口）
python screenshot.py
python screenshot.py --headed

# 只抓课表（可指定学期 / 周次）
python get_schedule.py
python get_schedule.py --week 8
python get_schedule.py --term 202601 --outdir 输出
```

账号密码默认读取 `代码\.env` 中的 `JW_ACCOUNT` / `JW_PASSWORD`（模板见 `.env.example`，`.env` 已被 `.gitignore` 忽略、不会提交到 git），也可用参数 `--account/--password` 或环境变量 `JW_ACCOUNT/JW_PASSWORD` 传入；`config.json` 只保留站点地址。

## Rust 桌面程序（课表邮件助手）

位于 `jw-desktop/`，已编译好的 release 单文件程序：`jw-desktop\jw-desktop.exe`（约 5.4 MB）。

- 界面：账号（学号）、密码（来自 `.env`，不落盘）、邮箱（收件人）、开学时间（本地保存，用于推算下周周次）；点击「获取课表并发送邮件」一步完成。
- 邮件内容：**大连医科大学中山学院 + 学生姓名 + 学号 + 专业班级 + 下周课表 HTML**（表格 + 内联 CSS），通过 `.env` 中配置的 QQ 邮箱 SMTP 发送。
- 敏感配置（教务账号密码、发件邮箱 `SMTP_USER` / `SMTP_PASS`）统一放在 `代码\.env`（不提交 git）；模板见 `代码\.env.example`。
- 详细说明、编译方法、CLI 测试参数见 `jw-desktop/README.md`。

## 接口逆向说明（来自前端 `app.js`）

站点是 Vue 低代码 SPA，所有接口都是 `POST https://jw.dmuzs.edu.cn/api/<path>`，响应统一为
`{"result": 0, "errorMessage": null, "data": ...}`（`0` 成功、`1` 未登录/无权限、`9` 业务错误）。

1. **登录**：`POST /api/userInfo/auth`，body `{"userId": "<学号>", "password": "..."}`
   返回 `data.accessToken`（JWT）和 `data.userInfo`。之后请求头带 `access-token: <JWT>`。
   注意：`userInfo.userId` 是内部 32 位 ID（`17574709992013841413792571195400`），**不是学号**，后续课表查询用的是它。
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
4. **登录页验证码**：是前端用 canvas 随机生成并画出来的（不是后端图形验证码接口），
   自动化时通过 `#loginContainer.__vue__.code` 读取明文后填入弹窗即可。
5. 登录后页面会建立 `/api/ws` 的 SockJS 长轮询，因此 Playwright 中不能等 `networkidle`，脚本用
   「等待关键文本出现」的方式判断加载完成。

## 课表字段说明

学期课表每条记录字段：`course_name`(课程名)、`day`(1-7 星期)、`section`(第几大节 1-5)、`week_num`(周次)、
`room_name`(教室，可能为空/网课)、`credit`(学分)、`teach_type`(0理论/1实践)、`course_type`(0必修/1选修)、
`exam_type`(0考试/1考查/2选修)、`main_flg`(是否主干)、`plan_id`(教学计划ID)。同一门课每周一条记录，
页面的做法是按 `授课类型-星期-节次-课程名-...-教室-特殊时间` 分组并把周次合并显示；`export_schedule.py` 复刻了该合并逻辑。

大节时间对照（来自页面）：1-2节 08:00-09:30；3-4节 09:50-11:20；5-6节 13:20-14:50；7-8节 15:10-16:40；9-10节 17:30-19:00。

## 注意

- `.env` 里含明文密码与 SMTP 授权码，已被 `.gitignore` 忽略，请勿提交到公共仓库或外发；需要分享时使用 `.env.example`。
- 站点证书链在部分环境不完整，`requests`/Playwright 均关闭了证书校验。
