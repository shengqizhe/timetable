//! 教务系统（https://jw.dmuzs.edu.cn）接口客户端（同步 reqwest）。

use crate::timetable::{
    parse_student_info, parse_terms, parse_week_courses, parse_week_exams, CourseSlot, ExamSlot,
    StudentInfo, Term,
};
use serde_json::{json, Value};
use std::time::Duration;

const BASE: &str = "https://jw.dmuzs.edu.cn";
/// 「课表查询 -> 学期课表查询」页面分组（也用于查学期列表、学生信息）
const GROUP_TERM_SCHEDULE: &str = "7D33663FD14D3F78";
/// 「课表查询 -> 周课表查询」页面分组（用于查周课表、周考试）
const GROUP_WEEK_SCHEDULE: &str = "0C469C4123240277";
const PAGE_DEFAULT: &str = "A3FFBEBFDB713E27";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36";

pub struct JwClient {
    http: reqwest::blocking::Client,
    token: Option<String>,
    /// 内部 userId（32 位数字串），不是学号；课表查询要用它
    pub user_id: String,
    pub user_name: String,
}

impl JwClient {
    pub fn new() -> Result<Self, String> {
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(15))
            .user_agent(UA)
            .build()
            .map_err(|e| format!("初始化网络客户端失败：{e}"))?;
        Ok(Self {
            http,
            token: None,
            user_id: String::new(),
            user_name: String::new(),
        })
    }

    fn post(&self, path: &str, body: &Value, with_token: bool) -> Result<Value, String> {
        let url = format!("{BASE}/api{path}");
        let mut req = self
            .http
            .post(&url)
            .header("Origin", BASE)
            .header("Referer", format!("{BASE}/"))
            .json(body);
        if with_token {
            if let Some(t) = &self.token {
                req = req.header("access-token", t);
            }
        }
        let resp = req
            .send()
            .map_err(|e| format!("网络请求失败（{path}）：{e}"))?;
        let status = resp.status();
        if status.as_u16() == 401 {
            return Err("未登录或登录已过期（HTTP 401）".into());
        }
        let text = resp
            .text()
            .map_err(|e| format!("读取响应失败（{path}）：{e}"))?;
        let v: Value = serde_json::from_str(&text)
            .map_err(|_| format!("接口返回的不是有效 JSON（{path}，HTTP {status}）"))?;
        let result = match v.get("result") {
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::String(s)) => s.trim().to_string(),
            _ => String::new(),
        };
        if result == "0" {
            Ok(v.get("data").cloned().unwrap_or(Value::Null))
        } else {
            let msg = v
                .get("errorMessage")
                .and_then(|x| x.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("未知错误");
            if result == "1" {
                Err(format!("未登录或没有权限：{msg}"))
            } else {
                Err(format!("教务系统返回错误（result={result}）：{msg}"))
            }
        }
    }

    /// 登录：POST /api/userInfo/auth {userId, password}
    pub fn login(&mut self, account: &str, password: &str) -> Result<(), String> {
        let data = self.post(
            "/userInfo/auth",
            &json!({ "userId": account.trim(), "password": password }),
            false,
        )?;
        let token = data
            .get("accessToken")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "登录失败：接口未返回 accessToken".to_string())?
            .to_string();
        let user_id = data
            .pointer("/userInfo/userId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if user_id.is_empty() {
            return Err("登录失败：接口未返回用户信息".into());
        }
        self.user_name = data
            .pointer("/userInfo/userName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        self.user_id = user_id;
        self.token = Some(token);
        Ok(())
    }

    /// 调 /api/process/execute 的 P00 数据源。
    fn datasource(&self, group: &str, ds_index: &str, o1: Value) -> Result<Value, String> {
        let body = json!([{
            "type": "P00",
            "stringData1": group,
            "stringData2": PAGE_DEFAULT,
            "stringData3": ds_index,
            "objData1": o1,
            "objData3": {}
        }]);
        let data = self.post("/process/execute", &body, true)?;
        Ok(data.get(0).cloned().unwrap_or(Value::Null))
    }

    /// 学期列表（数据源 3 = schoolTerm）
    pub fn terms(&self) -> Result<Vec<Term>, String> {
        let data = self.datasource(
            GROUP_TERM_SCHEDULE,
            "3",
            json!({ "student_id": self.user_id, "default_flg": "1" }),
        )?;
        Ok(parse_terms(&data))
    }

    /// 学生班级/专业信息（数据源 5 = studentClassInfo）
    pub fn student_info(&self) -> Result<Option<StudentInfo>, String> {
        let data = self.datasource(
            GROUP_TERM_SCHEDULE,
            "5",
            json!({ "student_id": self.user_id, "default_flg": "1" }),
        )?;
        Ok(parse_student_info(&data))
    }

    /// 某一周的课程（周课表查询 数据源 1 = studentDayCourseTable）
    pub fn week_courses(&self, term_id: &str, week_num: u32) -> Result<Vec<CourseSlot>, String> {
        let data = self.datasource(
            GROUP_WEEK_SCHEDULE,
            "1",
            json!({
                "week_num": week_num,
                "student_id": self.user_id,
                "term_id": term_id,
                "search_course_flag": 1
            }),
        )?;
        Ok(parse_week_courses(&data))
    }

    /// 某一周的考试（周课表查询 数据源 8 = studentWeekExamTable）
    pub fn week_exams(&self, term_id: &str, week_num: u32) -> Result<Vec<ExamSlot>, String> {
        let data = self.datasource(
            GROUP_WEEK_SCHEDULE,
            "8",
            json!({
                "week_num": week_num,
                "student_id": self.user_id,
                "term_id": term_id
            }),
        )?;
        Ok(parse_week_exams(&data))
    }
}
