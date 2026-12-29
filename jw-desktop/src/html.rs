//! 生成邮件内容：HTML 课表（全部内联样式，适配 QQ 邮箱 / 163 邮箱等）+ 纯文本兜底。

use crate::timetable::{
    build_grid, course_type_label, exam_type_label, teach_type_label, CellItem, CourseSlot,
    ExamSlot, Grid, NextWeek, StudentInfo, Term, SECTION_LABELS, SECTION_TIMES, WEEKDAY_SHORT,
};
pub struct EmailContent {
    pub subject: String,
    pub html: String,
    pub plain: String,
}

pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

const PALETTE: [(&str, &str, &str); 6] = [
    ("#e9f2fe", "#2f72d6", "#174a8b"),
    ("#e7f7ef", "#22a06b", "#11603f"),
    ("#f3ecff", "#8b5cf6", "#5b2ca6"),
    ("#e6f7fb", "#0ea5c6", "#075e73"),
    ("#fdecf0", "#e04f6b", "#8f1d33"),
    ("#f1f4f9", "#5b6b82", "#2d3b4f"),
];

fn palette_for(name: &str) -> (&'static str, &'static str, &'static str) {
    let mut h: u32 = 2166136261;
    for b in name.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(16777619);
    }
    PALETTE[(h as usize) % PALETTE.len()]
}

fn section_label(section_1based: u32) -> String {
    SECTION_LABELS
        .get(section_1based as usize - 1)
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("{}-{}节", section_1based * 2 - 1, section_1based * 2))
}

fn section_time(section_1based: u32) -> String {
    SECTION_TIMES
        .get(section_1based as usize - 1)
        .map(|s| s.to_string())
        .unwrap_or_default()
}

fn course_meta_line(c: &CourseSlot) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.push(course_type_label(&c.course_type).to_string());
    parts.push(exam_type_label(&c.exam_type).to_string());
    parts.push(teach_type_label(&c.teach_type).to_string());
    if c.main_flg {
        parts.push("主干课".to_string());
    }
    parts.retain(|x| !x.is_empty());
    parts.join(" · ")
}

fn course_card_html(c: &CourseSlot) -> String {
    let (bg, border, title_color) = palette_for(&c.course_name);
    let mut meta: Vec<String> = Vec::new();
    meta.push(format!("学分：{}", esc(if c.credit.is_empty() { "-" } else { &c.credit })));
    let m = course_meta_line(c);
    if !m.is_empty() {
        meta.push(esc(&m));
    }

    let mut info_lines: Vec<String> = Vec::new();
    if !c.teachers.is_empty() {
        info_lines.push(format!("教师：{}", esc(&c.teachers.join("、"))));
    }
    let room = if c.room.is_empty() { "无需教室" } else { c.room.as_str() };
    info_lines.push(format!("教室：{}", esc(room)));
    info_lines.push(meta.join(" · "));

    format!(
        "<div style=\"background-color:{bg};border-left:4px solid {border};border-radius:5px;padding:8px 9px;margin:0 0 6px 0;\">\
<div style=\"font-size:13px;font-weight:bold;color:{title_color};line-height:1.45;\">{name}</div>\
<div style=\"font-size:12px;color:#33475f;line-height:1.65;\">{info}</div>\
</div>",
        bg = bg,
        border = border,
        title_color = title_color,
        name = esc(&c.course_name),
        info = info_lines.join("<br>"),
    )
}

fn exam_card_html(e: &ExamSlot) -> String {
    let label = section_label(e.section);
    let time = section_time(e.section);
    let time_text = if time.is_empty() { label } else { time };
    let room = if e.room.is_empty() { "无需教室" } else { e.room.as_str() };
    format!(
        "<div style=\"background-color:#fff3e6;border-left:4px solid #e07b1a;border-radius:5px;padding:8px 9px;margin:0 0 6px 0;\">\
<div style=\"font-size:13px;font-weight:bold;color:#9a4e00;line-height:1.45;\">【考试】{name}</div>\
<div style=\"font-size:12px;color:#5a4634;line-height:1.65;\">时间：{time}<br>教室：{room}<br>考核方式：{exam_type}</div>\
</div>",
        name = esc(&e.course_name),
        time = esc(&time_text),
        room = esc(room),
        exam_type = esc(&e.exam_type),
    )
}

fn cell_html(items: &[CellItem]) -> String {
    if items.is_empty() {
        return "&nbsp;".to_string();
    }
    let mut out = String::new();
    for it in items {
        match it {
            CellItem::Course(c) => out.push_str(&course_card_html(c)),
            CellItem::Exam(e) => out.push_str(&exam_card_html(e)),
        }
    }
    out
}

fn is_empty_grid(grid: &Grid) -> bool {
    grid.cells.iter().all(|row| row.iter().all(|cell| cell.is_empty()))
}

pub fn build_email(
    school: &str,
    student: &StudentInfo,
    term: &Term,
    week: &NextWeek,
    courses: &[CourseSlot],
    exams: &[ExamSlot],
    generated_at: &str,
) -> EmailContent {
    let grid = build_grid(courses, exams);
    let week_title = format!("第{}周课表", week.week_num);
    let date_range = format!(
        "{} 至 {}",
        week.monday.format("%Y-%m-%d"),
        week.sunday.format("%Y-%m-%d")
    );
    let subject = if student.number.is_empty() {
        format!("{} {} - {}", school, week_title, student.name)
    } else {
        format!("{} {} - {} {}", school, week_title, student.name, student.number)
    };

    let class_text = {
        let d = student.department.trim();
        let c = student.class_name.trim();
        match (d.is_empty(), c.is_empty()) {
            (false, false) => format!("{} {}", d, c),
            (false, true) => d.to_string(),
            (true, false) => c.to_string(),
            (true, true) => "—".to_string(),
        }
    };
    let term_name = term.term_name.trim();

    // ------------------------------------------------------------ HTML
    let mut h = String::with_capacity(16 * 1024);
    h.push_str("<!DOCTYPE html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"utf-8\">\n");
    h.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n");
    h.push_str(&format!("<title>{}</title>\n</head>\n", esc(&subject)));
    h.push_str("<body style=\"margin:0;padding:0;background-color:#eef2f7;\">\n");
    h.push_str("<div style=\"background-color:#eef2f7;padding:24px 10px;\">\n");
    h.push_str("<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" style=\"border-collapse:collapse;\">\n<tr><td align=\"center\">\n");
    h.push_str("<table role=\"presentation\" width=\"1040\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" style=\"width:1040px;max-width:100%;border-collapse:collapse;background-color:#ffffff;border:1px solid #d9e2ef;border-radius:12px;font-family:'Microsoft YaHei','PingFang SC','Hiragino Sans GB',Arial,sans-serif;\">\n");

    // 顶部校名横幅
    h.push_str("<tr><td style=\"background-color:#1f4e8c;padding:22px 28px;border-radius:11px 11px 0 0;\">\n");
    h.push_str(&format!(
        "<div style=\"font-size:23px;font-weight:bold;color:#ffffff;letter-spacing:1px;line-height:1.3;\">{}</div>\n",
        esc(school)
    ));
    h.push_str("<div style=\"font-size:13px;color:#cfe0f5;margin-top:5px;\">教务管理系统 · 周课表推送</div>\n");
    h.push_str("</td></tr>\n");

    // 学生信息
    h.push_str("<tr><td style=\"padding:22px 26px 4px 26px;\">\n");
    h.push_str("<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" style=\"border-collapse:collapse;font-size:14px;color:#33475f;\">\n");
    h.push_str("<tr>\n");
    h.push_str(&format!(
        "<td style=\"padding:4px 0;width:50%;\"><span style=\"color:#7b8aa0;\">姓名：</span><span style=\"font-weight:bold;color:#1f3864;\">{}</span></td>\n",
        esc(&student.name)
    ));
    h.push_str(&format!(
        "<td style=\"padding:4px 0;width:50%;\"><span style=\"color:#7b8aa0;\">学号：</span><span style=\"font-weight:bold;color:#1f3864;\">{}</span></td>\n",
        esc(&student.number)
    ));
    h.push_str("</tr>\n<tr>\n");
    h.push_str(&format!(
        "<td style=\"padding:4px 0;\"><span style=\"color:#7b8aa0;\">专业班级：</span>{}</td>\n",
        esc(&class_text)
    ));
    h.push_str(&format!(
        "<td style=\"padding:4px 0;\"><span style=\"color:#7b8aa0;\">学年学期：</span>{}</td>\n",
        esc(if term_name.is_empty() { "—" } else { term_name })
    ));
    h.push_str("</tr>\n</table>\n");

    // 周次标题
    h.push_str(&format!(
        "<div style=\"margin-top:16px;font-size:20px;font-weight:bold;color:#1f3864;line-height:1.4;\">第{}周课表 <span style=\"font-size:14px;font-weight:normal;color:#5a6b82;\">（{}）</span></div>\n",
        week.week_num,
        esc(&date_range)
    ));
    h.push_str(&format!(
        "<div style=\"margin-top:5px;font-size:12px;color:#7b8aa0;\">共 {} 门课程、{} 场考试 · 生成时间：{}</div>\n",
        courses.len(),
        exams.len(),
        esc(generated_at)
    ));
    h.push_str("</td></tr>\n");

    // 课表表格
    h.push_str("<tr><td style=\"padding:16px 26px 24px 26px;\">\n");
    h.push_str("<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" style=\"width:100%;border-collapse:collapse;table-layout:fixed;font-size:12px;\">\n");
    // 表头
    h.push_str("<tr>\n");
    h.push_str("<td width=\"74\" style=\"width:74px;background-color:#1f4e8c;color:#ffffff;font-size:13px;font-weight:bold;text-align:center;padding:10px 4px;border:1px solid #1f4e8c;\">节次</td>\n");
    for d in 0..7 {
        let date = week.monday + chrono::Duration::days(d as i64);
        h.push_str(&format!(
            "<td style=\"background-color:#1f4e8c;color:#ffffff;font-size:13px;font-weight:bold;text-align:center;padding:8px 4px;border:1px solid #1f4e8c;line-height:1.4;\">{}<br><span style=\"font-size:11px;font-weight:normal;color:#cfe0f5;\">{}</span></td>\n",
            WEEKDAY_SHORT[d],
            date.format("%m-%d")
        ));
    }
    h.push_str("</tr>\n");

    if is_empty_grid(&grid) {
        h.push_str("<tr><td colspan=\"8\" style=\"padding:34px 10px;text-align:center;color:#7b8aa0;font-size:14px;background-color:#f8fafd;border:1px solid #d9e2ef;\">下周暂无课程或考试安排</td></tr>\n");
    } else {
        for s in 0..grid.max_section {
            h.push_str("<tr>\n");
            let label = section_label(s as u32 + 1);
            let time = section_time(s as u32 + 1);
            let time_html = if time.is_empty() {
                String::new()
            } else {
                format!("<br><span style=\"font-size:11px;font-weight:normal;color:#5a6b82;\">{}</span>", time)
            };
            h.push_str(&format!(
                "<td style=\"background-color:#f1f5fb;color:#1f3864;font-size:12px;font-weight:bold;text-align:center;vertical-align:middle;padding:8px 3px;border:1px solid #d9e2ef;line-height:1.5;\">{}{}</td>\n",
                esc(&label), time_html
            ));
            for d in 0..7 {
                let items = &grid.cells[s][d];
                let bg = if items.is_empty() { "#fbfcfe" } else { "#ffffff" };
                h.push_str(&format!(
                    "<td style=\"vertical-align:top;padding:6px 5px;border:1px solid #d9e2ef;background-color:{};height:58px;line-height:1.5;\">{}</td>\n",
                    bg,
                    cell_html(items)
                ));
            }
            h.push_str("</tr>\n");
        }
    }
    h.push_str("</table>\n");
    h.push_str("</td></tr>\n");

    // 页脚
    h.push_str("<tr><td style=\"padding:13px 26px;background-color:#f7f9fc;border-top:1px solid #e3e9f1;border-radius:0 0 11px 11px;font-size:12px;color:#8a97a8;line-height:1.6;\">本邮件由「课表邮件助手」自动发送。数据来源：");
    h.push_str(&esc(school));
    h.push_str("教务管理系统。</td></tr>\n");
    h.push_str("</table>\n</td></tr>\n</table>\n</div>\n</body>\n</html>\n");

    // ------------------------------------------------------------ 纯文本
    let mut p = String::new();
    p.push_str(&format!("{}\n{}（{}）\n\n", school, week_title, date_range));
    p.push_str(&format!("姓名：{}\n学号：{}\n专业班级：{}\n学年学期：{}\n\n", student.name, student.number, class_text, if term_name.is_empty() { "—" } else { term_name }));
    if is_empty_grid(&grid) {
        p.push_str("下周暂无课程或考试安排。\n");
    } else {
        for d in 0..7usize {
            let mut lines: Vec<String> = Vec::new();
            for s in 0..grid.max_section {
                for it in &grid.cells[s][d] {
                    match it {
                        CellItem::Course(c) => {
                            let mut parts = vec![format!("{} {}", section_label(c.section), c.course_name)];
                            if !c.teachers.is_empty() {
                                parts.push(format!("教师：{}", c.teachers.join("、")));
                            }
                            parts.push(format!("教室：{}", if c.room.is_empty() { "无需教室" } else { &c.room }));
                            let m = course_meta_line(c);
                            if !m.is_empty() {
                                parts.push(m);
                            }
                            lines.push(parts.join(" | "));
                        }
                        CellItem::Exam(e) => {
                            lines.push(format!(
                                "{} 【考试】{} | 教室：{} | 考核方式：{}",
                                section_label(e.section),
                                e.course_name,
                                if e.room.is_empty() { "无需教室" } else { &e.room },
                                e.exam_type
                            ));
                        }
                    }
                }
            }
            if lines.is_empty() {
                continue;
            }
            let date = week.monday + chrono::Duration::days(d as i64);
            p.push_str(&format!("【{} {}】\n", crate::timetable::WEEKDAY_NAMES[d], date.format("%m-%d")));
            for l in lines {
                p.push_str(&format!("  {}\n", l));
            }
            p.push('\n');
        }
    }
    p.push_str(&format!("共 {} 门课程、{} 场考试。\n生成时间：{}\n", courses.len(), exams.len(), generated_at));

    EmailContent { subject, html: h, plain: p }
}
