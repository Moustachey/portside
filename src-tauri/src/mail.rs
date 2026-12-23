//! The mail inbox: reads a site's Mailpit (DDEV catches every email a
//! site sends) through Mailpit's own web API.

use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::error::{AppError, AppResult};

/// One email in the list.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MailSummary {
    pub id: String,
    pub from: String,
    pub to: String,
    pub subject: String,
    pub snippet: String,
    pub created: String,
    pub read: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Inbox {
    pub total: u64,
    pub messages: Vec<MailSummary>,
}

/// One email, opened.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MailMessage {
    pub id: String,
    pub from: String,
    pub to: String,
    pub subject: String,
    pub date: String,
    pub text: String,
    pub html: String,
    pub attachments: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Address {
    name: String,
    address: String,
}

impl Address {
    fn show(&self) -> String {
        match (self.name.trim(), self.address.trim()) {
            ("", a) => a.to_string(),
            (n, "") => n.to_string(),
            (n, a) => format!("{n} <{a}>"),
        }
    }
}

fn join(list: &[Address]) -> String {
    list.iter()
        .map(Address::show)
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct RawSummary {
    #[serde(rename = "ID")]
    id: String,
    from: Option<Address>,
    to: Option<Vec<Address>>,
    subject: String,
    snippet: String,
    created: String,
    read: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawList {
    total: u64,
    messages: Option<Vec<RawSummary>>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct RawAttachment {
    file_name: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct RawMessage {
    #[serde(rename = "ID")]
    id: String,
    from: Option<Address>,
    to: Option<Vec<Address>>,
    subject: String,
    date: String,
    text: String,
    #[serde(rename = "HTML")]
    html: String,
    attachments: Option<Vec<RawAttachment>>,
}

pub fn parse_list(json: &str) -> AppResult<Inbox> {
    let raw: RawList = serde_json::from_str(json)
        .map_err(|_| AppError::UnexpectedOutput("the mail inbox's message list".into()))?;
    Ok(Inbox {
        total: raw.total,
        messages: raw
            .messages
            .unwrap_or_default()
            .into_iter()
            .map(|m| MailSummary {
                from: m.from.as_ref().map(Address::show).unwrap_or_default(),
                to: join(m.to.as_deref().unwrap_or_default()),
                id: m.id,
                subject: m.subject,
                snippet: m.snippet,
                created: m.created,
                read: m.read,
            })
            .collect(),
    })
}

pub fn parse_message(json: &str) -> AppResult<MailMessage> {
    let m: RawMessage = serde_json::from_str(json)
        .map_err(|_| AppError::UnexpectedOutput("an email from the mail inbox".into()))?;
    Ok(MailMessage {
        from: m.from.as_ref().map(Address::show).unwrap_or_default(),
        to: join(m.to.as_deref().unwrap_or_default()),
        id: m.id,
        subject: m.subject,
        date: m.date,
        text: m.text,
        html: m.html,
        attachments: m
            .attachments
            .unwrap_or_default()
            .into_iter()
            .map(|a| a.file_name)
            .collect(),
    })
}

/// Mailpit message ids are short letters, digits and dashes.
pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The plain-http Mailpit address for a site, as DDEV reports it.
pub fn base_url(mailpit_url: &str, mailpit_https_url: &str) -> Option<String> {
    let url = if mailpit_url.starts_with("http://") {
        mailpit_url.to_string()
    } else {
        // The http port is the one DDEV uses for plain Mailpit.
        let rest = mailpit_https_url.strip_prefix("https://")?;
        let host = rest.split(['/', ':']).next().unwrap_or_default();
        format!("http://{host}:8025")
    };
    Some(url.trim_end_matches('/').to_string())
}

/// The host name in an http address.
pub fn host_of(url: &str) -> &str {
    url.trim_start_matches("http://")
        .split(['/', ':'])
        .next()
        .unwrap_or_default()
}

/// True when `host` points at this computer. Sites can use any domain
/// (for example `.local`), so the address is checked, not the name: the
/// inbox never talks to anything but this computer.
pub async fn is_local(host: &str) -> bool {
    if host.is_empty() {
        return false;
    }
    match tokio::net::lookup_host((host, 80)).await {
        Ok(addrs) => {
            let addrs: Vec<_> = addrs.collect();
            !addrs.is_empty() && addrs.iter().all(|a| a.ip().is_loopback())
        }
        Err(_) => false,
    }
}

fn client() -> AppResult<reqwest::Client> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    // Local only: never send the site's mail through a proxy.
    reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| AppError::Fix("Portside couldn't open the mail inbox.".into()))
}

fn unreachable() -> AppError {
    AppError::Fix(
        "Portside can't reach this site's mail inbox. Make sure the site is running, then try again."
            .into(),
    )
}

async fn send(req: reqwest::RequestBuilder) -> AppResult<String> {
    let resp = req.send().await.map_err(|e| {
        log::warn!("mail inbox request failed: {e}");
        unreachable()
    })?;
    if !resp.status().is_success() {
        log::warn!("mail inbox replied {}", resp.status());
        return Err(unreachable());
    }
    resp.text().await.map_err(|_| unreachable())
}

pub async fn list(base: &str) -> AppResult<Inbox> {
    let body = send(client()?.get(format!("{base}/api/v1/messages?limit=200"))).await?;
    parse_list(&body)
}

pub async fn message(base: &str, id: &str) -> AppResult<MailMessage> {
    if !valid_id(id) {
        return Err(AppError::Fix("That email couldn't be found.".into()));
    }
    let body = send(client()?.get(format!("{base}/api/v1/message/{id}"))).await?;
    parse_message(&body)
}

pub async fn clear(base: &str) -> AppResult<()> {
    send(client()?.delete(format!("{base}/api/v1/messages"))).await?;
    Ok(())
}

/// The HTTP status of each site address (only addresses that point at
/// this computer; others are skipped). Certificates aren't checked: these
/// are local development sites and only the status code is read.
pub async fn statuses(urls: Vec<String>) -> std::collections::BTreeMap<String, u16> {
    let mut out = std::collections::BTreeMap::new();
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    let Ok(http) = reqwest::Client::builder()
        .no_proxy()
        .danger_accept_invalid_certs(true)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(8))
        .build()
    else {
        return out;
    };
    let mut set = tokio::task::JoinSet::new();
    for url in urls.into_iter().take(50) {
        let Ok(parsed) = reqwest::Url::parse(&url) else {
            continue;
        };
        if !matches!(parsed.scheme(), "http" | "https") {
            continue;
        }
        let host = parsed.host_str().unwrap_or("").to_string();
        let http = http.clone();
        set.spawn(async move {
            if !is_local(&host).await {
                return None;
            }
            let code = http.get(parsed).send().await.ok()?.status().as_u16();
            Some((url, code))
        });
    }
    while let Some(r) = set.join_next().await {
        if let Ok(Some((url, code))) = r {
            out.insert(url, code);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mailpit_list() {
        let json = r#"{"total":2,"unread":1,"messages":[
            {"ID":"abc123","From":{"Name":"Site","Address":"hello@demo.ddev.site"},
             "To":[{"Name":"","Address":"admin@example.test"}],"Subject":"Welcome",
             "Snippet":"Hello there","Created":"2026-12-23T04:00:00Z","Read":false,"Size":900}]}"#;
        let inbox = parse_list(json).unwrap();
        assert_eq!(inbox.total, 2);
        assert_eq!(inbox.messages[0].from, "Site <hello@demo.ddev.site>");
        assert_eq!(inbox.messages[0].to, "admin@example.test");
        assert!(!inbox.messages[0].read);
        assert!(parse_list(r#"{"total":0,"messages":null}"#)
            .unwrap()
            .messages
            .is_empty());
    }

    #[test]
    fn reads_mailpit_message() {
        let json = r#"{"ID":"abc123","From":{"Name":"","Address":"a@b.test"},"To":null,
            "Subject":"Hi","Date":"2026-12-23T04:00:00Z","Text":"plain","HTML":"<p>rich</p>",
            "Attachments":[{"FileName":"invoice.pdf"}]}"#;
        let m = parse_message(json).unwrap();
        assert_eq!(m.from, "a@b.test");
        assert_eq!(m.to, "");
        assert_eq!(m.html, "<p>rich</p>");
        assert_eq!(m.attachments, vec!["invoice.pdf"]);
    }

    #[test]
    fn mailpit_addresses() {
        assert_eq!(
            base_url("http://demo.ddev.site:8025", "").as_deref(),
            Some("http://demo.ddev.site:8025")
        );
        assert_eq!(
            base_url("", "https://demo.local:8026").as_deref(),
            Some("http://demo.local:8025")
        );
        assert_eq!(base_url("", ""), None);
        assert_eq!(host_of("http://demo.local:8025"), "demo.local");
        assert!(valid_id("Xk3-9a"));
        assert!(!valid_id("../x"));
    }

    #[tokio::test]
    async fn only_this_computer_counts_as_local() {
        assert!(is_local("127.0.0.1").await);
        assert!(!is_local("192.0.2.1").await);
        assert!(!is_local("").await);
    }
}
