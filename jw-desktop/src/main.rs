//! 课表邮件助手：输入账号 / 密码 / 邮箱 / 开学时间，点击「获取课表并发送邮件」，
//! 自动登录大连医科大学中山学院教务系统，获取下周课表并渲染成 HTML 邮件推送到邮箱。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod config;
mod html;
mod mail;
mod pipeline;
mod settings;
mod timetable;

use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveDate};
use pipeline::{JobInput, Level};
use settings::Settings;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use timetable::{calc_next_week, parse_date};

// ------------------------------------------------------------------ 配色
fn c_bg() -> egui::Color32 {
    egui::Color32::from_rgb(238, 243, 250)
}
fn c_card() -> egui::Color32 {
    egui::Color32::from_rgb(255, 255, 255)
}
fn c_border() -> egui::Color32 {
    egui::Color32::from_rgb(214, 224, 238)
}
fn c_primary() -> egui::Color32 {
    egui::Color32::from_rgb(31, 78, 140)
}
fn c_title() -> egui::Color32 {
    egui::Color32::from_rgb(31, 56, 100)
}
fn c_label() -> egui::Color32 {
    egui::Color32::from_rgb(58, 72, 92)
}
fn c_muted() -> egui::Color32 {
    egui::Color32::from_rgb(122, 136, 156)
}
fn c_ok() -> egui::Color32 {
    egui::Color32::from_rgb(17, 122, 74)
}
fn c_err() -> egui::Color32 {
    egui::Color32::from_rgb(190, 40, 50)
}
fn c_link() -> egui::Color32 {
    egui::Color32::from_rgb(31, 100, 190)
}

// ------------------------------------------------------------------ GUI
enum UiMsg {
    Log(Level, String),
    Done(Result<String, String>),
}

struct LogEntry {
    level: Level,
    time: String,
    text: String,
}

/// 默认开学时间（本学期的第一周周一）
fn default_start_date() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 8, 31).expect("valid default date")
}

/// 某天所在月份的 1 号
fn month_start(d: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap_or(d)
}

/// 月份加减，返回 (年, 月)
fn shift_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta;
    (total.div_euclid(12), (total.rem_euclid(12) + 1) as u32)
}

/// 日历弹窗尺寸常量（用于定位与预留）
const CAL_WIDTH: f32 = 294.0;
const CAL_CELL_W: f32 = 42.0;
const CAL_CELL_H: f32 = 34.0;
const CAL_EST_HEIGHT: f32 = 344.0;

struct App {
    account: String,
    password: String,
    email: String,
    start_date: NaiveDate,
    /// 是否展开日历弹窗
    show_calendar: bool,
    /// 日历当前显示的月份（该月 1 号）
    cal_view: NaiveDate,
    cal_anchor: Option<egui::Pos2>,
    cal_trigger_rect: Option<egui::Rect>,
    cal_trigger_h: f32,
    running: bool,
    logs: Vec<LogEntry>,
    tx: Sender<UiMsg>,
    rx: Receiver<UiMsg>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);
        let saved = settings::load().unwrap_or_default();
        // 账号、密码优先取 .env（JW_ACCOUNT / JW_PASSWORD）；邮箱、开学时间取本地保存的设置
        let env_account = config::get("JW_ACCOUNT");
        let env_password = config::get("JW_PASSWORD");
        let account = if env_account.is_empty() { saved.account } else { env_account };
        let password = env_password;
        let email = saved.email;
        let start_date = parse_date(saved.start_date.trim()).unwrap_or_else(|_| default_start_date());
        let (tx, rx) = channel();
        Self {
            account,
            password,
            email,
            start_date,
            show_calendar: false,
            cal_view: month_start(start_date),
            cal_anchor: None,
            cal_trigger_rect: None,
            cal_trigger_h: 38.0,
            running: false,
            logs: Vec::new(),
            tx,
            rx,
        }
    }

    fn save_settings(&self) {
        let s = Settings {
            account: self.account.trim().to_string(),
            email: self.email.trim().to_string(),
            start_date: self.start_date.format("%Y-%m-%d").to_string(),
        };
        if let Err(e) = settings::save(&s) {
            eprintln!("保存配置失败：{e}");
        }
    }

    fn push_log(&mut self, level: Level, text: String) {
        self.logs.push(LogEntry {
            level,
            time: Local::now().format("%H:%M:%S").to_string(),
            text,
        });
    }

    fn drain_messages(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                UiMsg::Log(level, text) => self.push_log(level, text),
                UiMsg::Done(res) => {
                    self.running = false;
                    match res {
                        Ok(summary) => self.push_log(Level::Ok, format!("全部完成：{summary}")),
                        Err(e) => self.push_log(Level::Err, format!("失败：{e}")),
                    }
                }
            }
        }
    }

    fn precheck(&self) -> Result<(), String> {
        if self.account.trim().is_empty() {
            return Err("请填写账号（学号）".into());
        }
        if self.password.is_empty() {
            return Err("请填写密码".into());
        }
        if self.email.trim().is_empty() {
            return Err("请填写收件邮箱".into());
        }
        if !pipeline::is_valid_email(self.email.trim()) {
            return Err(format!("收件邮箱格式不正确：{}", self.email.trim()));
        }
        // 发件邮箱（SMTP）必须已在 .env 中配置
        config::MailConfig::load().map_err(|e| {
            format!("{e}（程序会在当前目录、程序目录及其上级目录查找 .env）")
        })?;
        Ok(())
    }

    fn start_job(&mut self, ctx: &egui::Context) {
        if self.running {
            return;
        }
        if let Err(e) = self.precheck() {
            self.logs.clear();
            self.push_log(Level::Err, e);
            return;
        }
        self.save_settings();
        self.logs.clear();
        self.running = true;
        self.push_log(Level::Info, "开始执行：登录 → 获取下周课表 → 发送邮件".into());

        let input = JobInput {
            account: self.account.trim().to_string(),
            password: self.password.clone(),
            email: self.email.trim().to_string(),
            start_date: self.start_date.format("%Y-%m-%d").to_string(),
        };
        let tx = self.tx.clone();
        let ctx_bg = ctx.clone();
        let today = Local::now().date_naive();
        std::thread::spawn(move || {
            let tx_log = tx.clone();
            let ctx_log = ctx_bg.clone();
            let mut log = move |level: Level, text: String| {
                let _ = tx_log.send(UiMsg::Log(level, text));
                ctx_log.request_repaint();
            };
            let result = pipeline::run_job(&input, today, false, &mut log).map(|o| o.summary);
            let _ = tx.send(UiMsg::Done(result));
            ctx_bg.request_repaint();
        });
    }

    fn form_ui(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        egui::Frame::default()
            .fill(c_card())
            .stroke(egui::Stroke::new(1.0_f32, c_border()))
            .corner_radius(egui::CornerRadius::same(12))
            .inner_margin(egui::Margin::same(18))
            .show(ui, |ui| {
                changed |= input_row(ui, "账号（学号）", "请输入学号", &mut self.account, false);
                changed |= input_row(ui, "密码", "请输入教务系统密码", &mut self.password, true);
                changed |= input_row(ui, "邮箱（收件人）", "例如 name@qq.com", &mut self.email, false);

                // 开学时间：点击弹出日历选择（不能手动输入）
                ui.label(
                    egui::RichText::new("开学时间")
                        .size(13.5)
                        .strong()
                        .color(c_label()),
                );
                let open = self.show_calendar;
                let trigger = egui::Frame::default()
                    .fill(if open {
                        egui::Color32::from_rgb(236, 243, 253)
                    } else {
                        egui::Color32::from_rgb(247, 249, 252)
                    })
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        if open { c_primary() } else { c_border() },
                    ))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.set_min_height(24.0);
                            ui.label(
                                egui::RichText::new(self.start_date.format("%Y-%m-%d").to_string())
                                    .size(15.0)
                                    .color(egui::Color32::from_rgb(26, 43, 69)),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(if open { "收起" } else { "选择日期" })
                                            .size(12.5_f32)
                                            .color(c_link()),
                                    );
                                    // 小箭头（自绘，避免字体缺字）：收起时朝上，展开时朝下
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::vec2(12.0, 12.0),
                                        egui::Sense::hover(),
                                    );
                                    let c = rect.center();
                                    let stroke = egui::Stroke::new(1.6_f32, c_link());
                                    let painter = ui.painter();
                                    if open {
                                        painter.line_segment(
                                            [egui::pos2(c.x - 4.0, c.y + 2.0), egui::pos2(c.x, c.y - 2.0)],
                                            stroke,
                                        );
                                        painter.line_segment(
                                            [egui::pos2(c.x, c.y - 2.0), egui::pos2(c.x + 4.0, c.y + 2.0)],
                                            stroke,
                                        );
                                    } else {
                                        painter.line_segment(
                                            [egui::pos2(c.x - 4.0, c.y - 2.0), egui::pos2(c.x, c.y + 2.0)],
                                            stroke,
                                        );
                                        painter.line_segment(
                                            [egui::pos2(c.x, c.y + 2.0), egui::pos2(c.x + 4.0, c.y - 2.0)],
                                            stroke,
                                        );
                                    }
                                },
                            );
                        })
                    })
                    .response
                    .interact(egui::Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                self.cal_trigger_rect = Some(trigger.rect);
                self.cal_anchor = Some(trigger.rect.left_bottom());
                self.cal_trigger_h = trigger.rect.height();
                if trigger.clicked() {
                    self.show_calendar = !self.show_calendar;
                    if self.show_calendar {
                        self.cal_view = month_start(self.start_date);
                    }
                }
                ui.add_space(5.0);

                // 推算提示
                let today = Local::now().date_naive();
                match calc_next_week(self.start_date, today) {
                    Ok(w) => {
                        ui.label(
                            egui::RichText::new(format!(
                                "今天 {} → 下周为第 {} 周（{} ~ {}）",
                                today.format("%Y-%m-%d"),
                                w.week_num,
                                w.monday.format("%Y-%m-%d"),
                                w.sunday.format("%Y-%m-%d")
                            ))
                            .size(12.5_f32)
                            .color(c_link()),
                        );
                    }
                    Err(e) => {
                        ui.label(egui::RichText::new(e).size(12.5_f32).color(c_err()));
                    }
                }
                ui.label(
                    egui::RichText::new("点击日期栏打开日历，选择第一周周一作为开学时间")
                        .size(11.5_f32)
                        .color(c_muted()),
                );
            });
        if changed {
            self.save_settings();
        }
    }

    /// 自绘日历弹窗（蓝白主题，与界面其余部分风格一致）
    fn calendar_popup(&mut self, ctx: &egui::Context) {
        if !self.show_calendar {
            return;
        }
        let anchor = match self.cal_anchor {
            Some(p) => p,
            None => return,
        };
        let screen = ctx.screen_rect();
        let mut pos = anchor + egui::vec2(0.0, 4.0);
        if pos.y + CAL_EST_HEIGHT > screen.bottom() - 6.0 {
            pos.y = (anchor.y - self.cal_trigger_h - 4.0 - CAL_EST_HEIGHT).max(screen.top() + 6.0);
        }
        let today = Local::now().date_naive();
        let mut clicked_date: Option<NaiveDate> = None;
        let mut close_clicked = false;
        let mut back_to_selected = false;

        let area = egui::Area::new(egui::Id::new("start_date_calendar"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::default()
                    .fill(c_card())
                    .stroke(egui::Stroke::new(1.0_f32, c_border()))
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(14))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 6],
                        blur: 20,
                        spread: 0,
                        color: egui::Color32::from_black_alpha(38),
                    })
                    .show(ui, |ui| {
                        ui.set_width(CAL_WIDTH);
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                        let year = self.cal_view.year();
                        let month = self.cal_view.month();

                        // 顶部：年月标题 + 翻页按钮
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if nav_btn(ui, "«", "上一年") {
                                let (y, m) = shift_month(year, month, -12);
                                if let Some(d) = NaiveDate::from_ymd_opt(y, m, 1) {
                                    self.cal_view = d;
                                }
                            }
                            if nav_btn(ui, "‹", "上一月") {
                                let (y, m) = shift_month(year, month, -1);
                                if let Some(d) = NaiveDate::from_ymd_opt(y, m, 1) {
                                    self.cal_view = d;
                                }
                            }
                            let title_w = (CAL_WIDTH - 2.0 * (30.0 + 4.0) * 2.0).max(80.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(title_w, 28.0),
                                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                                |ui| {
                                    let title = format!("{}年{}月", year, month);
                                    let r = ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(title)
                                                .size(15.0)
                                                .strong()
                                                .color(c_title()),
                                        )
                                        .sense(egui::Sense::click()),
                                    );
                                    let r = r
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .on_hover_text("回到所选月份");
                                    if r.clicked() {
                                        back_to_selected = true;
                                    }
                                },
                            );
                            if nav_btn(ui, "›", "下一月") {
                                let (y, m) = shift_month(year, month, 1);
                                if let Some(d) = NaiveDate::from_ymd_opt(y, m, 1) {
                                    self.cal_view = d;
                                }
                            }
                            if nav_btn(ui, "»", "下一年") {
                                let (y, m) = shift_month(year, month, 12);
                                if let Some(d) = NaiveDate::from_ymd_opt(y, m, 1) {
                                    self.cal_view = d;
                                }
                            }
                        });
                        ui.add_space(8.0);

                        // 星期表头（周一为一周开始）
                        ui.horizontal(|ui| {
                            for w in ["一", "二", "三", "四", "五", "六", "日"] {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(CAL_CELL_W, 20.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    w,
                                    egui::FontId::new(12.0_f32, egui::FontFamily::Proportional),
                                    c_muted(),
                                );
                            }
                        });
                        ui.add_space(2.0);

                        // 日期网格 6 行 × 7 列
                        let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(self.cal_view);
                        let leading = first.weekday().num_days_from_monday() as i64;
                        let grid_start = first - ChronoDuration::days(leading);
                        for row in 0..6 {
                            ui.horizontal(|ui| {
                                for col in 0..7 {
                                    let date = grid_start + ChronoDuration::days(row * 7 + col);
                                    if day_cell(ui, date, year, month, today, self.start_date) {
                                        clicked_date = Some(date);
                                    }
                                }
                            });
                        }
                        ui.add_space(8.0);

                        // 分隔线
                        let (line_rect, _) = ui.allocate_exact_size(
                            egui::vec2(CAL_WIDTH, 1.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(
                            line_rect,
                            egui::CornerRadius::ZERO,
                            egui::Color32::from_rgb(232, 238, 246),
                        );
                        ui.add_space(8.0);

                        // 底部
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("点击日期即选中")
                                    .size(11.5_f32)
                                    .color(c_muted()),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let btn = egui::Button::new(
                                        egui::RichText::new("关闭")
                                            .size(12.5_f32)
                                            .color(c_label()),
                                    )
                                    .fill(egui::Color32::from_rgb(240, 244, 250))
                                    .corner_radius(egui::CornerRadius::same(6))
                                    .min_size(egui::vec2(56.0, 26.0));
                                    if ui.add(btn).clicked() {
                                        close_clicked = true;
                                    }
                                },
                            );
                        });
                    });
            });

        if let Some(d) = clicked_date {
            self.start_date = d;
            self.show_calendar = false;
            self.save_settings();
        } else if back_to_selected {
            self.cal_view = month_start(self.start_date);
        } else if close_clicked || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.show_calendar = false;
        } else {
            // 点击弹窗和日期栏以外的区域时关闭
            let popup_rect = area.response.rect;
            let clicked_outside = ctx.input(|i| {
                i.pointer.any_click()
                    && i.pointer
                        .interact_pos()
                        .map(|p| {
                            !popup_rect.contains(p)
                                && !self
                                    .cal_trigger_rect
                                    .map_or(false, |r| r.contains(p))
                        })
                        .unwrap_or(false)
            });
            if clicked_outside {
                self.show_calendar = false;
            }
        }
    }

    fn status_ui(&mut self, ui: &mut egui::Ui) {
        egui::Frame::default()
            .fill(c_card())
            .stroke(egui::Stroke::new(1.0_f32, c_border()))
            .corner_radius(egui::CornerRadius::same(12))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("运行状态")
                        .size(13.0)
                        .strong()
                        .color(c_label()),
                );
                ui.add_space(2.0);
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .max_height(168.0)
                    .show(ui, |ui| {
                        ui.set_min_height(150.0);
                        if self.logs.is_empty() {
                            ui.label(
                                egui::RichText::new("点击上方按钮开始：登录教务系统 → 获取下周课表 → 发送到邮箱")
                                    .size(13.0)
                                    .color(c_muted()),
                            );
                        }
                        for entry in &self.logs {
                            let color = match entry.level {
                                Level::Info => c_label(),
                                Level::Ok => c_ok(),
                                Level::Err => c_err(),
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(
                                    egui::RichText::new(&entry.time)
                                        .size(12.0)
                                        .color(c_muted()),
                                );
                                ui.label(
                                    egui::RichText::new(&entry.text)
                                        .size(13.5_f32)
                                        .color(color),
                                );
                            });
                        }
                    });
            });
    }
}

/// 日历顶部的翻页小按钮
fn nav_btn(ui: &mut egui::Ui, text: &str, tip: &str) -> bool {
    let btn = egui::Button::new(
        egui::RichText::new(text)
            .size(15.0)
            .strong()
            .color(c_link()),
    )
    .fill(egui::Color32::from_rgb(240, 245, 252))
    .corner_radius(egui::CornerRadius::same(6))
    .min_size(egui::vec2(30.0, 28.0));
    ui.add(btn).on_hover_text(tip).clicked()
}

/// 日历中的一天（自绘：选中=主题蓝底白字，今天=蓝色描边，悬浮=浅蓝底，非本月=浅灰字）
fn day_cell(
    ui: &mut egui::Ui,
    date: NaiveDate,
    view_year: i32,
    view_month: u32,
    today: NaiveDate,
    selected: NaiveDate,
) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(CAL_CELL_W, CAL_CELL_H), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let in_month = date.year() == view_year && date.month() == view_month;
    let is_selected = date == selected;
    let is_today = date == today;
    let cell = rect.shrink2(egui::vec2(3.0, 2.0));
    let painter = ui.painter();
    if is_selected {
        painter.rect_filled(cell, egui::CornerRadius::same(7), c_primary());
    } else if resp.hovered() {
        painter.rect_filled(
            cell,
            egui::CornerRadius::same(7),
            egui::Color32::from_rgb(232, 240, 252),
        );
    } else if is_today && in_month {
        painter.rect_stroke(
            cell,
            egui::CornerRadius::same(7),
            egui::Stroke::new(1.0_f32, c_primary()),
            egui::StrokeKind::Inside,
        );
    }
    let color = if is_selected {
        egui::Color32::WHITE
    } else if !in_month {
        egui::Color32::from_rgb(190, 199, 212)
    } else if is_today {
        c_primary()
    } else {
        c_label()
    };
    painter.text(
        cell.center(),
        egui::Align2::CENTER_CENTER,
        date.day().to_string(),
        egui::FontId::new(13.5_f32, egui::FontFamily::Proportional),
        color,
    );
    resp.clicked()
}

fn input_row(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    value: &mut String,
    password: bool,
) -> bool {
    ui.label(
        egui::RichText::new(label)
            .size(13.5)
            .strong()
            .color(c_label()),
    );
    let resp = egui::Frame::default()
        .fill(egui::Color32::from_rgb(247, 249, 252))
        .stroke(egui::Stroke::new(1.0_f32, c_border()))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.add_sized(
                [ui.available_width(), 24.0],
                egui::TextEdit::singleline(value)
                    .hint_text(
                        egui::RichText::new(hint).color(egui::Color32::from_rgb(160, 170, 185)),
                    )
                    .password(password)
                    .font(egui::TextStyle::Body)
                    .frame(false),
            )
        })
        .inner;
    ui.add_space(5.0);
    resp.changed()
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_messages();
        if self.running {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(c_bg())
                    .inner_margin(egui::Margin::symmetric(24, 20)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("课表邮件助手")
                        .size(24.0)
                        .strong()
                        .color(c_title()),
                );
                ui.label(
                    egui::RichText::new("大连医科大学中山学院 · 一键获取下周课表并发送到邮箱")
                        .size(13.0)
                        .color(c_muted()),
                );
                ui.add_space(14.0);

                self.form_ui(ui);
                self.calendar_popup(ui.ctx());
                ui.add_space(12.0);

                // 主按钮
                let (text, fill) = if self.running {
                    ("正在获取并发送，请稍候…", egui::Color32::from_rgb(138, 158, 188))
                } else {
                    ("获取课表并发送邮件", c_primary())
                };
                let btn = egui::Button::new(
                    egui::RichText::new(text).size(17.0).strong().color(egui::Color32::WHITE),
                )
                .fill(fill)
                .corner_radius(egui::CornerRadius::same(8));
                let clicked = ui
                    .add_enabled_ui(!self.running, |ui| {
                        ui.add_sized([ui.available_width(), 44.0], btn).clicked()
                    })
                    .inner;
                if clicked {
                    self.start_job(ctx);
                }
                ui.add_space(12.0);

                self.status_ui(ui);
                ui.add_space(8.0);
                let sender = config::get("SMTP_USER");
                let footer = if sender.is_empty() {
                    "发件邮箱未配置：请在 .env 中设置 SMTP_USER / SMTP_PASS".to_string()
                } else {
                    format!(
                        "发件邮箱：{sender}（smtp: {}:{}）· 账号/发件邮箱来自 .env · 其他设置自动保存",
                        {
                            let h = config::get("SMTP_HOST");
                            if h.is_empty() { "smtp.qq.com".to_string() } else { h }
                        },
                        {
                            let p = config::get("SMTP_PORT");
                            if p.is_empty() { "465".to_string() } else { p }
                        }
                    )
                };
                ui.label(egui::RichText::new(footer).size(11.5).color(c_muted()));
            });
    }
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let candidates = [
        "C:/Windows/Fonts/msyh.ttc",
        "C:/Windows/Fonts/msyh.ttf",
        "C:/Windows/Fonts/simhei.ttf",
        "C:/Windows/Fonts/simsun.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "cjk".to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "cjk".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("cjk".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = c_bg();
    visuals.window_fill = c_card();
    visuals.extreme_bg_color = egui::Color32::from_rgb(245, 248, 252);
    visuals.override_text_color = Some(c_label());
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, c_border());
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, c_primary());
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, c_primary());
    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(6.0, 6.0);
        style.text_styles.insert(
            egui::TextStyle::Heading,
            egui::FontId::new(24.0, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Body,
            egui::FontId::new(15.0, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            egui::FontId::new(16.0, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            egui::FontId::new(12.0, egui::FontFamily::Proportional),
        );
    });
}

fn run_gui() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([540.0, 800.0])
            .with_min_inner_size([480.0, 760.0])
            .with_title("课表邮件助手 - 大连医科大学中山学院"),
        ..Default::default()
    };
    eframe::run_native(
        "课表邮件助手",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

// ------------------------------------------------------------------ CLI（测试/调试用）
#[cfg(windows)]
fn attach_console() {
    unsafe {
        windows_sys::Win32::System::Console::AttachConsole(u32::MAX);
    }
}

fn print_help() {
    println!("课表邮件助手（默认启动图形界面）");
    println!("命令行模式：jw-desktop.exe --cli [选项]");
    println!("  --account <学号>       教务账号（默认取 .env 的 JW_ACCOUNT，其次本地设置）");
    println!("  --password <密码>      教务密码（默认取 .env 的 JW_PASSWORD）");
    println!("  --to <邮箱>            收件邮箱（默认读取本地设置）");
    println!("  --start <YYYY-MM-DD>   开学时间（第一周周一）；留空用教务系统学期开始日期");
    println!("  --today <YYYY-MM-DD>   以指定日期为「今天」计算下周（测试用，默认今天）");
    println!("  --dry-run              只生成邮件内容，不发信");
    println!("  --out-html <路径>      把生成的邮件 HTML 保存到文件");
}

fn cli_main(args: &[String]) -> i32 {
    let mut account: Option<String> = None;
    let mut password: Option<String> = None;
    let mut to: Option<String> = None;
    let mut start: Option<String> = None;
    let mut today_s: Option<String> = None;
    let mut out_html: Option<String> = None;
    let mut dry_run = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--cli" => {}
            "--help" | "-h" => {
                print_help();
                return 0;
            }
            "--dry-run" => dry_run = true,
            "--account" => {
                i += 1;
                account = args.get(i).cloned();
            }
            "--password" => {
                i += 1;
                password = args.get(i).cloned();
            }
            "--to" | "--email" => {
                i += 1;
                to = args.get(i).cloned();
            }
            "--start" => {
                i += 1;
                start = args.get(i).cloned();
            }
            "--today" => {
                i += 1;
                today_s = args.get(i).cloned();
            }
            "--out-html" => {
                i += 1;
                out_html = args.get(i).cloned();
            }
            other => {
                eprintln!("未知参数：{other}（--help 查看帮助）");
                return 2;
            }
        }
        i += 1;
    }

    let saved = settings::load().unwrap_or_default();
    let env_account = config::get("JW_ACCOUNT");
    let env_password = config::get("JW_PASSWORD");
    let input = JobInput {
        account: account.unwrap_or_else(|| {
            if env_account.is_empty() { saved.account } else { env_account }
        }),
        password: password.unwrap_or(env_password),
        email: to.unwrap_or(saved.email),
        start_date: start.unwrap_or(saved.start_date),
    };
    let today = match today_s {
        Some(s) => match parse_date(&s) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("--today 有误：{e}");
                return 2;
            }
        },
        None => Local::now().date_naive(),
    };

    let mut log = |level: Level, text: String| {
        let tag = match level {
            Level::Info => "[信息]",
            Level::Ok => "[成功]",
            Level::Err => "[失败]",
        };
        println!("{tag} {text}");
    };
    match pipeline::run_job(&input, today, dry_run, &mut log) {
        Ok(out) => {
            println!("邮件主题：{}", out.subject);
            if let Some(p) = out_html {
                match std::fs::write(&p, out.html.as_bytes()) {
                    Ok(_) => println!("邮件 HTML 已保存：{p}（{} 字节）", out.html.len()),
                    Err(e) => {
                        eprintln!("保存 HTML 失败：{e}");
                        return 1;
                    }
                }
            }
            println!("完成：{}", out.summary);
            0
        }
        Err(e) => {
            eprintln!("[失败] {e}");
            1
        }
    }
}

fn main() -> eframe::Result<()> {
    // 先加载 .env（教务账号密码、发件邮箱 SMTP 配置）
    config::init();
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--cli" || a == "--help" || a == "-h") {
        #[cfg(windows)]
        attach_console();
        std::process::exit(cli_main(&args));
    }
    run_gui()
}
