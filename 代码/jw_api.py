# -*- coding: utf-8 -*-
"""
大连医科大学中山学院 教务管理系统（https://jw.dmuzs.edu.cn）API 客户端。

站点是一个 Vue 低代码 SPA，所有业务请求都是：
    POST https://jw.dmuzs.edu.cn/api/<path>
    Header: access-token: <登录返回的 JWT>
    Body:   JSON
响应统一为 {"result": 0, "errorMessage": null, "data": ...}
    result == 0 成功；1 未登录/无权限；9 业务错误

本模块只依赖 requests。
"""
from __future__ import annotations

import json
import os
import time
from typing import Any, Dict, List, Optional

import requests
import urllib3

urllib3.disable_warnings(urllib3.exceptions.InsecureRequestWarning)

# ---- 站点常量（来自前端 app.js 与 /api/siteInfo/menu 返回） -----------------
GROUP_HOME = "E958C42A856DAF24"           # 首页：管理首页
GROUP_TERM_SCHEDULE = "7D33663FD14D3F78"  # 课表查询 -> 学期课表查询
GROUP_WEEK_SCHEDULE = "0C469C4123240277"  # 课表查询 -> 周课表查询
GROUP_COURSE_TOTAL = "345B2D9BD6E3367C"   # 课表查询 -> 课程总表
PAGE_DEFAULT = "A3FFBEBFDB713E27"         # 以上页面的默认 pageId

UA = (
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36"
)


class JWError(RuntimeError):
    """业务/网络错误。"""


class JWClient:
    def __init__(self, base_url: str = "https://jw.dmuzs.edu.cn", timeout: int = 30):
        self.base_url = base_url.rstrip("/")
        self.timeout = timeout
        self.session = requests.Session()
        self.session.verify = False  # 站点证书链在部分环境不完整
        self.session.headers.update({
            "User-Agent": UA,
            "Origin": self.base_url,
            "Referer": self.base_url + "/",
            "Accept": "application/json, text/plain, */*",
        })
        self.access_token: Optional[str] = None
        self.user_info: Optional[Dict[str, Any]] = None
        self.site: Optional[Dict[str, Any]] = None

    # ------------------------------------------------------------------ 基础
    def _post(self, path: str, payload: Any, with_token: bool = True) -> Any:
        headers = {}
        if with_token and self.access_token:
            headers["access-token"] = self.access_token
        url = self.base_url + "/api" + path
        try:
            resp = self.session.post(url, json=payload, headers=headers, timeout=self.timeout)
        except requests.RequestException as exc:
            raise JWError(f"请求失败 {url}: {exc}") from exc
        if resp.status_code == 401:
            raise JWError("未登录或登录已过期（HTTP 401）")
        if resp.status_code != 200:
            raise JWError(f"HTTP {resp.status_code}: {url}")
        try:
            body = resp.json()
        except ValueError as exc:
            raise JWError(f"响应不是 JSON: {url} -> {resp.text[:200]}") from exc
        result = body.get("result")
        if str(result) == "0":
            return body.get("data")
        if str(result) == "1":
            raise JWError("当前用户操作权限不足或未登录: " + str(body.get("errorMessage")))
        raise JWError(f"业务错误 result={result}: {body.get('errorMessage')}")
    # ------------------------------------------------------------------ 登录
    def login(self, account: str, password: str) -> Dict[str, Any]:
        """POST /api/userInfo/auth  {userId, password, _bri: 0}"""
        data = self._post(
            "/userInfo/auth",
            {"userId": account, "password": password},
            with_token=False,
        )
        if not data or not data.get("accessToken"):
            raise JWError("登录失败：未返回 accessToken")
        self.access_token = data["accessToken"]
        self.user_info = data.get("userInfo") or {}
        return data

    @property
    def uid(self) -> str:
        """内部 user_id（32 位数字串），不是学号。"""
        if not self.user_info:
            raise JWError("尚未登录")
        return self.user_info["userId"]

    def get_site_info(self) -> Dict[str, Any]:
        data = self._post("/siteInfo/find", {"siteId": "default"})
        self.site = data
        return data

    def menu(self, menu_type: int = 2) -> List[Dict[str, Any]]:
        site_id = (self.site or {}).get("siteId", "default")
        return self._post("/siteInfo/menu", {"siteId": site_id, "menuType": menu_type}) or []

    # ------------------------------------------------------ 页面数据源/流程调用
    def execute(self, requests_list: List[Dict[str, Any]]) -> List[Any]:
        """
        调用 /api/process/execute。
        前端 convertProcessParam 把 {t, s1..s10, o1..o10, l1..l10} 转成：
            {type: t, stringData1..10, objData1..10, listData1..10}
        返回的 data 是与请求等长的数组，每个元素是该流程的输出。
        """
        return self._post("/process/execute", requests_list)

    def _datasource(self, group_id: str, ds_index: str, o1: Dict[str, Any],
                    page_id: str = PAGE_DEFAULT) -> Any:
        """拉取页面数据源：{type:'P00', stringData1:groupId, stringData2:pageId, stringData3:数据源序号, objData1:参数, objData3:{}}"""
        req = {
            "type": "P00",
            "stringData1": group_id,
            "stringData2": page_id,
            "stringData3": str(ds_index),
            "objData1": o1,
            "objData3": {},
        }
        res = self.execute([req])
        return res[0] if res else None

    # ---------------------------------------------------------------- 业务接口
    def get_terms(self) -> List[Dict[str, Any]]:
        """学期列表（数据源 3 = schoolTerm）。"""
        return self._datasource(
            GROUP_TERM_SCHEDULE, "3", {"student_id": self.uid, "default_flg": "1"}
        ) or []

    def get_term_weeks(self, term_id: str) -> List[Dict[str, Any]]:
        """学期周次列表（数据源 2 = termWeeks）。"""
        return self._datasource(GROUP_WEEK_SCHEDULE, "2", {"term_id": term_id}) or []

    def get_current_week(self, term_id: str, date_str: Optional[str] = None) -> Optional[Dict[str, Any]]:
        """按日期查当前教学周（数据源 4 = schoolCalendar），date 格式 YYYY/M/D。"""
        if date_str is None:
            t = time.localtime()
            date_str = f"{t.tm_year}/{t.tm_mon}/{t.tm_mday}"
        rows = self._datasource(GROUP_WEEK_SCHEDULE, "4", {"date": date_str, "term_id": term_id}) or []
        return rows[0] if rows else None

    def get_student_class_info(self) -> Any:
        """学生班级/专业信息（学期课表页数据源 5 = studentClassInfo，非初始化数据源，按需调用）。"""
        return self._datasource(
            GROUP_TERM_SCHEDULE, "5", {"student_id": self.uid, "default_flg": "1"}
        )

    def get_term_schedule(self, term_id: str) -> List[Dict[str, Any]]:
        """
        学期课表查询（学生学期课表查询页 数据源 1 = studentTermCourseTable）。
        页面代码：u.send({t:"P00",a:"p",s3:"1",o1:{student_id:lu.userId,term_id:pg.s1.term_id,search_course_flag:1}}, ...)
        """
        rows = self._datasource(
            GROUP_TERM_SCHEDULE, "1",
            {"student_id": self.uid, "term_id": term_id, "search_course_flag": 1},
        )
        return rows or []

    def get_week_schedule(self, term_id: str, week_num: int) -> List[Dict[str, Any]]:
        """
        周课表查询（学生周课表查询页 数据源 1 = studentDayCourseTable）。
        """
        rows = self._datasource(
            GROUP_WEEK_SCHEDULE, "1",
            {"week_num": week_num, "student_id": self.uid, "term_id": term_id, "search_course_flag": 1},
        )
        return rows or []

    def get_week_exams(self, term_id: str, week_num: int) -> List[Dict[str, Any]]:
        """周课表页同屏显示的当周考试（学生周课表查询页 数据源 8 = studentWeekExamTable）。"""
        rows = self._datasource(
            GROUP_WEEK_SCHEDULE, "8",
            {"week_num": week_num, "student_id": self.uid, "term_id": term_id},
        )
        return rows or []


def _load_dotenv(path: str) -> Dict[str, str]:
    """读取 KEY=VALUE 形式的 .env 文件（不存在或读失败时返回空字典）。"""
    out: Dict[str, str] = {}
    if not os.path.exists(path):
        return out
    try:
        with open(path, "r", encoding="utf-8-sig") as f:
            for line in f:
                t = line.strip()
                if not t or t.startswith("#"):
                    continue
                if t.startswith("export "):
                    t = t[7:].strip()
                if "=" not in t:
                    continue
                k, v = t.split("=", 1)
                k, v = k.strip(), v.strip()
                if len(v) >= 2 and ((v[0] == '"' and v[-1] == '"') or (v[0] == "'" and v[-1] == "'")):
                    v = v[1:-1]
                elif " #" in v:
                    v = v.split(" #", 1)[0].rstrip()
                if k:
                    out[k] = v
    except OSError:
        pass
    return out


def _find_dotenv() -> Optional[str]:
    """查找 .env：JW_ENV_FILE 指定路径 -> 项目根目录（代码/ 的上一级）-> 代码目录。"""
    here = os.path.dirname(os.path.abspath(__file__))
    explicit = os.environ.get("JW_ENV_FILE")
    candidates = [explicit] if explicit else []
    candidates += [os.path.join(os.path.dirname(here), ".env"), os.path.join(here, ".env")]
    for p in candidates:
        if p and os.path.exists(p):
            return p
    return None


def load_config(path: Optional[str] = None) -> Dict[str, str]:
    """
    读取配置，优先级（低 -> 高）：
      默认值 < 可选的 config.json < 项目根目录 .env（JW_ACCOUNT / JW_PASSWORD） < 进程环境变量。
    .env 已被 .gitignore 忽略，不提交到 git。
    """
    here = os.path.dirname(os.path.abspath(__file__))
    cfg = {
        "base_url": "https://jw.dmuzs.edu.cn",
        "account": "",
        "password": "",
    }
    if path is None:
        path = os.path.join(here, "config.json")
    if os.path.exists(path):
        with open(path, "r", encoding="utf-8") as f:
            cfg.update({k: v for k, v in json.load(f).items() if v is not None})
    env_path = _find_dotenv()
    dotenv = _load_dotenv(env_path) if env_path else {}
    if dotenv.get("JW_ACCOUNT"):
        cfg["account"] = dotenv["JW_ACCOUNT"]
    if dotenv.get("JW_PASSWORD"):
        cfg["password"] = dotenv["JW_PASSWORD"]
    cfg["account"] = os.environ.get("JW_ACCOUNT", cfg["account"])
    cfg["password"] = os.environ.get("JW_PASSWORD", cfg["password"])
    cfg["base_url"] = os.environ.get("JW_BASE_URL", cfg["base_url"])
    return cfg


if __name__ == "__main__":
    # 简单自检：登录并列出菜单与学期
    import io, sys
    sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding="utf-8", errors="replace")
    cfg = load_config()
    client = JWClient(cfg["base_url"])
    info = client.login(cfg["account"], cfg["password"])
    print("登录成功:", client.user_info.get("userName"), "| 内部 userId:", client.uid)
    print("站点:", client.get_site_info().get("siteName"))
    for m in client.menu():
        print(" -", m["menuName"], [c["menuName"] for c in m.get("childMenuList") or []])
    terms = client.get_terms()
    print("学期:", [(t["term_id"], t["term_name"], t.get("default_flg")) for t in terms])
    if terms:
        tid = next((t["term_id"] for t in terms if str(t.get("default_flg")) == "1"), terms[0]["term_id"])
        rows = client.get_term_schedule(tid)
        print(f"学期 {tid} 课表记录数:", len(rows))
