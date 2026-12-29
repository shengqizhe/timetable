//! 业务流程：登录教务 → 获取学期/学生信息 → 按开学时间推算下周周次 → 拉取下周课表与考试 → 生成 HTML → 发邮件。

use crate::api::JwClient;
use crate::config::MailConfig;
use crate::html::build_email;
use crate::mail;
use crate::timetable::{
    calc_next_week, date_prefix, parse_date, pick_default_term, StudentInfo, SCHOOL_NAME,
};
use chrono::NaiveDate;

#[derive(Clone, Debug)]
pub struct JobInput {
    pub account: String,
    pub password: String,
    pub email: String,
    pub start_date: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Ok,
    Err,
}

pub struct JobOutput {
    pub subject: String,
    pub html: String,
    pub summary: String,
}

pub fn is_valid_email(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() || s.chars().any(|c| c.is_whitespace()) {
        return false;
    }
    let mut parts = s.split('@');
    let local = parts.next().unwrap_or("");
    let domain = parts.next().unwrap_or("");
    if local.is_empty() || domain.is_empty() || parts.next().is_some() {
        return false;
    }
    domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
}

impl JobInput {
    /// 表单校验（界面点击按钮前的预检与流程入口共用同一套规则）。
    pub fn validate(&self) -> Result<(), String> {
        let account = self.account.trim();
        let email = self.email.trim();
        if account.is_empty() {
            return Err("请填写账号（学号）".into());
        }
        if self.password.is_empty() {
            return Err("请填写密码".into());
        }
        if email.is_empty() {
            return Err("请填写收件邮箱".into());
        }
        if !is_valid_email(email) {
            return Err(format!("收件邮箱格式不正确：{email}"));
        }
        Ok(())
    }
}

/// 执行完整流程。`dry_run=true` 时只生成邮件内容不发送（用于测试/预览）。
pub fn run_job(
    input: &JobInput,
    today: NaiveDate,
    dry_run: bool,
    log: &mut dyn FnMut(Level, String),
) -> Result<JobOutput, String> {
    input.validate()?;
    let account = input.account.trim();
    let email = input.email.trim();

    // 1. 登录
    log(Level::Info, "正在登录教务系统…".into());
    let mut client = JwClient::new()?;
    client
        .login(account, &input.password)
        .map_err(|e| format!("登录失败：{e}"))?;
    log(Level::Ok, format!("登录成功：{}", client.user_name));

    // 2. 学期
    let terms = client.terms().map_err(|e| format!("获取学期信息失败：{e}"))?;
    let term = pick_default_term(&terms).ok_or_else(|| "未获取到学期信息".to_string())?;
    log(
        Level::Info,
        format!("学期：{}（{}）", term.term_name, term.term_id),
    );

    // 3. 开学时间 → 下周周次
    let start = if input.start_date.trim().is_empty() {
        let s = date_prefix(&term.start_date);
        let d = parse_date(&s).map_err(|_| {
            format!(
                "未填写开学时间，且教务系统返回的学期开始日期无法识别：{}",
                term.start_date
            )
        })?;
        log(
            Level::Info,
            format!("未填写开学时间，按教务系统学期开始日期 {} 计算", d.format("%Y-%m-%d")),
        );
        d
    } else {
        parse_date(input.start_date.trim()).map_err(|e| format!("开学时间有误：{e}"))?
    };
    let week = calc_next_week(start, today)?;
    log(
        Level::Info,
        format!("今天是 {}，下周为第 {} 周（{} ~ {}）", today.format("%Y-%m-%d"), week.week_num, week.monday.format("%Y-%m-%d"), week.sunday.format("%Y-%m-%d")),
    );

    // 4. 学生信息（姓名 / 学号 / 专业班级）
    let mut student = StudentInfo {
        name: client.user_name.clone(),
        number: account.to_string(),
        department: String::new(),
        class_name: String::new(),
    };
    match client.student_info() {
        Ok(Some(info)) => {
            if !info.name.trim().is_empty() {
                student.name = info.name.trim().to_string();
            }
            if !info.number.trim().is_empty() {
                student.number = info.number.trim().to_string();
            }
            student.department = info.department;
            student.class_name = info.class_name;
        }
        Ok(None) => {}
        Err(e) => log(Level::Info, format!("学生班级信息获取失败（已忽略）：{e}")),
    }
    let class_disp = format!("{} {}", student.department.trim(), student.class_name.trim()).trim().to_string();
    log(
        Level::Info,
        format!(
            "学生：{}  学号：{}{}",
            student.name,
            student.number,
            if class_disp.is_empty() { String::new() } else { format!("  {} {}", student.department.trim(), student.class_name.trim()) }
        ),
    );

    // 5. 下周课表 + 下周考试
    log(Level::Info, format!("正在获取第 {} 周课表…", week.week_num));
    let courses = client
        .week_courses(&term.term_id, week.week_num)
        .map_err(|e| format!("获取周课表失败：{e}"))?;
    let exams = client
        .week_exams(&term.term_id, week.week_num)
        .map_err(|e| format!("获取周考试安排失败：{e}"))?;
    log(
        Level::Ok,
        format!(
            "第 {} 周课表获取成功：{} 门课程、{} 场考试{}",
            week.week_num,
            courses.len(),
            exams.len(),
            if courses.is_empty() && exams.is_empty() { "（下周暂无安排）" } else { "" }
        ),
    );

    // 6. 生成邮件内容
    let generated_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let content = build_email(
        SCHOOL_NAME,
        &student,
        &term,
        &week,
        &courses,
        &exams,
        &generated_at,
    );

    // 7. 发送邮件
    if dry_run {
        log(Level::Ok, "演练模式：已生成邮件内容，未发送。".into());
    } else {
        let mail_cfg = MailConfig::load()?;
        log(
            Level::Info,
            format!("正在通过 {} 发送邮件到 {}…", mail_cfg.user, email),
        );
        mail::send_email(&mail_cfg, email, &content.subject, &content.plain, &content.html)?;
        log(Level::Ok, format!("邮件已发送至 {}", email));
    }

    let summary = format!(
        "{} 第{}周课表{}：{} 门课程、{} 场考试，收件人 {}",
        student.name,
        week.week_num,
        if dry_run { "已生成（未发送）" } else { "已发送" },
        courses.len(),
        exams.len(),
        email
    );
    Ok(JobOutput {
        subject: content.subject,
        html: content.html,
        summary,
    })
}

#[cfg(test)]
mod tests {
    use super::is_valid_email;

    #[test]
    fn email_validation() {
        assert!(is_valid_email("student@example.com"));
        assert!(is_valid_email(" a.b@example.com "));
        assert!(!is_valid_email("abc"));
        assert!(!is_valid_email("a@b"));
        assert!(!is_valid_email("a b@c.com"));
        assert!(!is_valid_email("a@@b.com"));
        assert!(!is_valid_email(""));
    }
}
