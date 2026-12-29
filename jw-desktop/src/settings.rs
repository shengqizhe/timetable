//! 本地配置：保存账号、收件邮箱、开学时间（不保存密码）。
//! 位置：%APPDATA%\jw-timetable\settings.json（取不到 APPDATA 时退回当前目录 settings.json）。

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Settings {
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub start_date: String,
}

pub fn settings_path() -> PathBuf {
    match std::env::var("APPDATA") {
        Ok(dir) if !dir.trim().is_empty() => PathBuf::from(dir).join("jw-timetable").join("settings.json"),
        _ => PathBuf::from("settings.json"),
    }
}

/// 读取本地配置；文件不存在或损坏时返回 None。
pub fn load() -> Option<Settings> {
    let text = fs::read_to_string(settings_path()).ok()?;
    serde_json::from_str::<Settings>(&text).ok()
}

pub fn save(s: &Settings) -> Result<(), String> {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败：{e}"))?;
    }
    let text = serde_json::to_string_pretty(s).map_err(|e| format!("序列化配置失败：{e}"))?;
    fs::write(&path, text).map_err(|e| format!("保存配置失败：{e}"))
}
