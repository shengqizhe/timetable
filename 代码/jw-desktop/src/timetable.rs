//! 课表数据模型、接口 JSON 解析、周次计算、课表网格组装。

use chrono::{Datelike, Duration as ChronoDuration, NaiveDate};
use serde_json::Value;

pub const SCHOOL_NAME: &str = "大连医科大学中山学院";

pub const WEEKDAY_NAMES: [&str; 7] = [
    "星期一", "星期二", "星期三", "星期四", "星期五", "星期六", "星期日",
];
pub const WEEKDAY_SHORT: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
pub const SECTION_TIMES: [&str; 5] = [
    "08:00-09:30",
    "09:50-11:20",
    "13:20-14:50",
    "15:10-16:40",
    "17:30-19:00",
];
pub const SECTION_LABELS: [&str; 5] = ["1-2节", "3-4节", "5-6节", "7-8节", "9-10节"];
pub const BASE_SECTION_COUNT: usize = 5;

// ---------------------------------------------------------------- 通用取值
fn val_str(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn val_u32(v: Option<&Value>) -> u32 {
    match v {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0) as u32,
        Some(Value::String(s)) => s.trim().parse::<u32>().unwrap_or(0),
        _ => 0,
    }
}

fn fmt_credit(v: Option<&Value>) -> String {
    match v {
        Some(Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(0.0);
            if (f.fract()).abs() < 1e-9 {
                format!("{:.0}", f)
            } else {
                format!("{}", f)
            }
        }
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------- 数据结构
#[derive(Clone, Debug, Default)]
pub struct Term {
    pub term_id: String,
    pub term_name: String,
    pub start_date: String,
    #[allow(dead_code)]
    pub end_date: String,
    pub default_flg: String,
}

#[derive(Clone, Debug, Default)]
pub struct StudentInfo {
    /// 教务接口返回的学生姓名
    pub name: String,
    /// 学号
    pub number: String,
    pub department: String,
    pub class_name: String,
}

#[derive(Clone, Debug)]
pub struct CourseSlot {
    pub day: u32,
    pub section: u32,
    pub course_name: String,
    pub teachers: Vec<String>,
    pub room: String,
    pub credit: String,
    pub teach_type: String, // 0 理论 / 1 实践
    pub course_type: String, // 0 必修 / 1 选修
    pub exam_type: String,   // 0 考试 / 1 考查 / 2 选修
    pub main_flg: bool,
}

#[derive(Clone, Debug)]
pub struct ExamSlot {
    pub day: u32,
    pub section: u32,
    pub course_name: String,
    pub room: String,
    pub exam_type: String,
}

#[derive(Clone, Debug)]
pub enum CellItem {
    Course(CourseSlot),
    Exam(ExamSlot),
}

#[derive(Clone, Debug)]
pub struct Grid {
    pub max_section: usize,
    /// cells[section - 1][day - 1]
    pub cells: Vec<Vec<Vec<CellItem>>>,
}

pub fn teach_type_label(code: &str) -> &'static str {
    match code {
        "0" => "理论",
        "1" => "实践",
        _ => "",
    }
}

pub fn course_type_label(code: &str) -> &'static str {
    match code {
        "0" => "必修",
        "1" => "选修",
        _ => "",
    }
}

pub fn exam_type_label(code: &str) -> &'static str {
    match code {
        "0" => "考试",
        "1" => "考查",
        "2" => "选修",
        _ => "",
    }
}

// ---------------------------------------------------------------- JSON 解析
pub fn parse_terms(data: &Value) -> Vec<Term> {
    let rows = data.as_array().cloned().unwrap_or_default();
    let mut out = Vec::new();
    for r in rows {
        let term = Term {
            term_id: val_str(r.get("term_id")),
            term_name: val_str(r.get("term_name")),
            start_date: val_str(r.get("start_date")),
            end_date: val_str(r.get("end_date")),
            default_flg: val_str(r.get("default_flg")),
        };
        if !term.term_id.is_empty() {
            out.push(term);
        }
    }
    out
}

pub fn pick_default_term(terms: &[Term]) -> Option<Term> {
    terms
        .iter()
        .find(|t| t.default_flg == "1")
        .or_else(|| terms.first())
        .cloned()
}

pub fn parse_student_info(data: &Value) -> Option<StudentInfo> {
    // 正常是对象；兼容数组形式
    let obj = match data {
        Value::Array(a) => a.first()?,
        Value::Object(_) => data,
        _ => return None,
    };
    let name = val_str(obj.get("student_name"));
    if name.is_empty() {
        return None;
    }
    Some(StudentInfo {
        name,
        number: val_str(obj.get("student_number")),
        department: val_str(obj.pointer("/class_info/department_info/department_name")),
        class_name: val_str(obj.pointer("/class_info/class_name")),
    })
}

fn parse_teacher_names(v: Option<&Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(Value::Array(arr)) = v {
        for t in arr {
            let n = val_str(t.get("teacher_name"));
            if !n.is_empty() && !out.contains(&n) {
                out.push(n);
            }
        }
    }
    if let Some(Value::String(s)) = v {
        for n in s.split(',').map(|x| x.trim().to_string()) {
            if !n.is_empty() && !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

/// 解析「周课表查询」数据源 studentDayCourseTable（data[0] 为数组）。
/// 按页面相同规则合并重复项（同一天/节次/课程/教室/类型），教师姓名去重合并。
pub fn parse_week_courses(data: &Value) -> Vec<CourseSlot> {
    let rows = data.as_array().cloned().unwrap_or_default();
    let mut merged: Vec<CourseSlot> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    for r in rows {
        let slot = CourseSlot {
            day: val_u32(r.get("day")),
            section: val_u32(r.get("section")),
            course_name: val_str(r.get("course_name")),
            teachers: parse_teacher_names(r.get("teacher_info")),
            room: val_str(r.get("room_name")),
            credit: fmt_credit(r.get("credit")),
            teach_type: val_str(r.get("teach_type")),
            course_type: val_str(r.get("course_type")),
            exam_type: val_str(r.get("exam_type")),
            main_flg: val_str(r.get("main_flg")) == "1",
        };
        if slot.day == 0 || slot.section == 0 || slot.course_name.is_empty() {
            continue;
        }
        let key = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}",
            slot.teach_type, slot.day, slot.section, slot.course_name, slot.course_type,
            slot.exam_type, slot.credit, slot.main_flg, slot.room
        );
        if let Some(idx) = keys.iter().position(|k| k == &key) {
            for t in slot.teachers {
                if !merged[idx].teachers.contains(&t) {
                    merged[idx].teachers.push(t);
                }
            }
        } else {
            keys.push(key);
            merged.push(slot);
        }
    }
    merged.sort_by_key(|c| (c.day, c.section));
    merged
}

/// 解析「周课表查询」数据源 studentWeekExamTable（data[0] 为数组）。
pub fn parse_week_exams(data: &Value) -> Vec<ExamSlot> {
    let rows = data.as_array().cloned().unwrap_or_default();
    let mut out = Vec::new();
    for r in rows {
        let slot = ExamSlot {
            day: val_u32(r.get("day")),
            section: val_u32(r.get("section")),
            course_name: val_str(r.get("course_name")),
            room: val_str(r.get("room_name")),
            exam_type: {
                let t = val_str(r.get("exam_type"));
                if t.is_empty() { "考试".to_string() } else { t }
            },
        };
        if slot.day > 0 && slot.section > 0 && !slot.course_name.is_empty() {
            out.push(slot);
        }
    }
    out.sort_by_key(|e| (e.day, e.section));
    out
}

// ---------------------------------------------------------------- 课表网格
pub fn build_grid(courses: &[CourseSlot], exams: &[ExamSlot]) -> Grid {
    let max_course = courses.iter().map(|c| c.section as usize).max().unwrap_or(0);
    let max_exam = exams.iter().map(|e| e.section as usize).max().unwrap_or(0);
    let max_section = BASE_SECTION_COUNT.max(max_course).max(max_exam);
    let mut cells: Vec<Vec<Vec<CellItem>>> = vec![vec![Vec::new(); 7]; max_section];
    for c in courses {
        let d = c.day as usize;
        let s = c.section as usize;
        if (1..=7).contains(&d) && (1..=max_section).contains(&s) {
            cells[s - 1][d - 1].push(CellItem::Course(c.clone()));
        }
    }
    for e in exams {
        let d = e.day as usize;
        let s = e.section as usize;
        if (1..=7).contains(&d) && (1..=max_section).contains(&s) {
            cells[s - 1][d - 1].push(CellItem::Exam(e.clone()));
        }
    }
    Grid { max_section, cells }
}

// ---------------------------------------------------------------- 周次计算
#[derive(Clone, Debug)]
pub struct NextWeek {
    pub week_num: u32,
    pub monday: NaiveDate,
    pub sunday: NaiveDate,
}

/// 解析用户输入的日期，支持 2026-08-31 / 2026/8/31 / 2026/08/31。
pub fn parse_date(s: &str) -> Result<NaiveDate, String> {
    let t = s.trim();
    if t.is_empty() {
        return Err("开学时间不能为空".into());
    }
    for fmt in ["%Y-%m-%d", "%Y/%m/%d"] {
        if let Ok(d) = NaiveDate::parse_from_str(t, fmt) {
            return Ok(d);
        }
    }
    Err(format!("开学时间格式应为 YYYY-MM-DD（例如 2026-08-31），当前为「{t}」"))
}

/// 从任意日期字符串（如接口的 2026-08-31T00:00:00.000+0800）中截取日期部分。
pub fn date_prefix(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 10 && t.as_bytes()[4] == b'-' && t.as_bytes()[7] == b'-' {
        t[..10].to_string()
    } else if t.len() >= 10 && t.as_bytes()[4] == b'/' {
        // 2026/08/31
        t[..10].replace('/', "-")
    } else {
        t.to_string()
    }
}

/// 以「今天」为基准，计算下周（下周一 ~ 下周日）是开学后的第几周。
/// 开学时间填第一周周一（例如 2026-08-31）；若填的是第一周内任意一天，同样按整除 7 计算。
pub fn calc_next_week(start: NaiveDate, today: NaiveDate) -> Result<NextWeek, String> {
    let wd = today.weekday().num_days_from_monday() as i64; // 周一=0 … 周日=6
    let days_to_next_monday = 7 - wd; // 周一->7（下周一），周二->6 … 周日->1
    let monday = today + ChronoDuration::days(days_to_next_monday);
    let sunday = monday + ChronoDuration::days(6);
    let diff = (monday - start).num_days();
    if diff < 0 {
        return Err(format!(
            "按开学时间 {} 推算，下周一（{}）时还未开学，请检查开学时间是否正确",
            start.format("%Y-%m-%d"),
            monday.format("%Y-%m-%d")
        ));
    }
    let week_num = (diff / 7 + 1) as u32;
    Ok(NextWeek { week_num, monday, sunday })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_week_from_tuesday() {
        let start = NaiveDate::from_ymd_opt(2026, 8, 31).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let w = calc_next_week(start, today).unwrap();
        assert_eq!(w.week_num, 19);
        assert_eq!(w.monday, NaiveDate::from_ymd_opt(2027, 1, 4).unwrap());
        assert_eq!(w.sunday, NaiveDate::from_ymd_opt(2027, 1, 10).unwrap());
    }

    #[test]
    fn next_week_from_monday() {
        let start = NaiveDate::from_ymd_opt(2026, 8, 31).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap(); // 周一
        let w = calc_next_week(start, today).unwrap();
        assert_eq!(w.week_num, 19);
        assert_eq!(w.monday, NaiveDate::from_ymd_opt(2027, 1, 4).unwrap());
    }

    #[test]
    fn next_week_from_sunday() {
        let start = NaiveDate::from_ymd_opt(2026, 8, 31).unwrap();
        let today = NaiveDate::from_ymd_opt(2027, 1, 3).unwrap(); // 周日
        let w = calc_next_week(start, today).unwrap();
        assert_eq!(w.week_num, 19);
        assert_eq!(w.monday, NaiveDate::from_ymd_opt(2027, 1, 4).unwrap());
    }

    #[test]
    fn first_week() {
        let start = NaiveDate::from_ymd_opt(2026, 8, 31).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 8, 31).unwrap();
        let w = calc_next_week(start, today).unwrap();
        assert_eq!(w.week_num, 2);
        assert_eq!(w.monday, NaiveDate::from_ymd_opt(2026, 9, 7).unwrap());
    }

    #[test]
    fn next_week_on_or_after_start_is_first_week() {
        // 周一当天看「下周」：下周一正好等于开学时间 → 第 1 周
        let start = NaiveDate::from_ymd_opt(2026, 9, 7).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 8, 31).unwrap();
        let w = calc_next_week(start, today).unwrap();
        assert_eq!(w.week_num, 1);
    }

    #[test]
    fn before_start_is_error() {
        // 今天 8/25（周二）→ 下周一 8/31，早于开学时间 9/7 → 报错
        let start = NaiveDate::from_ymd_opt(2026, 9, 7).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 8, 25).unwrap();
        assert!(calc_next_week(start, today).is_err());
    }
}
