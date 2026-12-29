//! 通过 SMTP（SSL 直连，如 QQ 邮箱 smtp.qq.com:465）发送邮件。
//! 发件邮箱与授权码来自 .env（见 config.rs），代码中不硬编码。

use crate::config::MailConfig;
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Message, SmtpTransport, Transport};
use std::time::Duration;

/// 发送 HTML 邮件（含纯文本兜底）。`to` 为收件邮箱；`cfg` 为发件邮箱配置。
pub fn send_email(cfg: &MailConfig, to: &str, subject: &str, plain: &str, html: &str) -> Result<(), String> {
    let from: Mailbox = format!("{} <{}>", cfg.from_name, cfg.user)
        .parse()
        .map_err(|e| format!("发件邮箱配置有误（SMTP_USER）：{e}"))?;
    let to_mb: Mailbox = to
        .trim()
        .parse()
        .map_err(|_| format!("收件邮箱格式不正确：{to}"))?;

    let email = Message::builder()
        .from(from)
        .to(to_mb)
        .subject(subject)
        .multipart(MultiPart::alternative_plain_html(
            plain.to_string(),
            html.to_string(),
        ))
        .map_err(|e| format!("构建邮件失败：{e}"))?;

    let creds = Credentials::new(cfg.user.clone(), cfg.auth_code.clone());
    let mailer = SmtpTransport::relay(&cfg.host)
        .map_err(|e| format!("连接 SMTP 服务器 {} 失败：{e}", cfg.host))?
        .port(cfg.port)
        .credentials(creds)
        .timeout(Some(Duration::from_secs(30)))
        .build();

    mailer
        .send(&email)
        .map_err(|e| format!("邮件发送失败：{e}"))?;
    Ok(())
}
