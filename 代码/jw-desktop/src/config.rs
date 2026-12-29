//! 敏感配置：从 `.env` 读取教务账号密码与发件邮箱（SMTP）信息。
//!
//! `.env` 不提交到 git（见 .gitignore）。查找顺序：
//!   1. 环境变量 JW_ENV_FILE 指定的文件（仅调试/测试用，可选）
//!   2. 程序所在目录（即安装目录）下的 `.env`
//! 只读取安装目录内的配置，不读取用户目录或其它目录，保证每个安装目录互不影响。
//! 已经存在于进程环境变量里的键不会被 .env 覆盖（方便临时用环境变量覆盖）。

use std::path::{Path, PathBuf};

fn parse_line(line: &str) -> Option<(String, String)> {
    let mut t = line.trim();
    if t.is_empty() || t.starts_with('#') {
        return None;
    }
    if let Some(rest) = t.strip_prefix("export ") {
        t = rest.trim();
    }
    let (k, v) = t.split_once('=')?;
    let key = k.trim().to_string();
    if key.is_empty() {
        return None;
    }
    let raw = v.trim();
    let quoted = raw.len() >= 2
        && ((raw.starts_with('"') && raw.ends_with('"')) || (raw.starts_with('\'') && raw.ends_with('\'')));
    let mut val = if quoted { raw[1..raw.len() - 1].to_string() } else { raw.to_string() };
    // 行尾注释（仅未加引号时）：value  # comment
    if !quoted {
        if let Some(pos) = val.find(" #") {
            val = val[..pos].trim_end().to_string();
        }
    }
    Some((key, val))
}

fn apply_env_file(path: &Path) -> Result<usize, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("读取 {} 失败：{e}", path.display()))?;
    let mut count = 0usize;
    for line in text.lines() {
        if let Some((k, v)) = parse_line(line) {
            if std::env::var_os(&k).is_none() {
                std::env::set_var(&k, &v);
            }
            count += 1;
        }
    }
    Ok(count)
}

fn candidate_paths() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    // 调试/测试用：显式指定 .env 路径（可选）
    if let Ok(p) = std::env::var("JW_ENV_FILE") {
        if !p.trim().is_empty() {
            out.push(PathBuf::from(p));
        }
    }
    // 只从程序所在目录（安装目录）读取 .env
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join(".env"));
        }
    }
    out
}

/// 启动时调用：加载 .env。返回实际加载的文件路径。
pub fn init() -> Option<PathBuf> {
    for p in candidate_paths() {
        if p.is_file() {
            match apply_env_file(&p) {
                Ok(_) => return Some(p),
                Err(e) => eprintln!("{e}"),
            }
        }
    }
    None
}

pub fn get(key: &str) -> String {
    std::env::var(key).unwrap_or_default().trim().to_string()
}

/// 发件邮箱（SMTP）配置，来自 .env。
#[derive(Clone, Debug)]
pub struct MailConfig {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub auth_code: String,
    pub from_name: String,
}

impl MailConfig {
    pub fn load() -> Result<Self, String> {
        let host = {
            let h = get("SMTP_HOST");
            if h.is_empty() { "smtp.qq.com".to_string() } else { h }
        };
        let port = {
            let p = get("SMTP_PORT");
            p.parse::<u16>().unwrap_or(465)
        };
        let user = get("SMTP_USER");
        let auth_code = get("SMTP_PASS");
        let from_name = {
            let n = get("SMTP_FROM_NAME");
            if n.is_empty() { "课表邮件助手".to_string() } else { n }
        };
        if user.is_empty() || auth_code.is_empty() {
            return Err("未配置发件邮箱：请在 .env 中设置 SMTP_USER（发件邮箱）和 SMTP_PASS（SMTP 授权码）".into());
        }
        Ok(Self {
            host,
            port,
            user,
            auth_code,
            from_name,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::parse_line;

    #[test]
    fn parse_basic() {
        assert_eq!(parse_line("JW_ACCOUNT=2026000001").unwrap(), ("JW_ACCOUNT".to_string(), "2026000001".to_string()));
        assert_eq!(parse_line(" export A = \"x y\" ").unwrap().1, "x y");
        assert_eq!(parse_line("P='abc'").unwrap().1, "abc");
        assert_eq!(parse_line("K=v # 注释").unwrap().1, "v");
        assert!(parse_line("# c=1").is_none());
        assert!(parse_line("").is_none());
    }
}
