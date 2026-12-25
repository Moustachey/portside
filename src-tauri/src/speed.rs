//! Local vs live speed: the same pages timed on this computer and on the
//! live site, side by side, with plain reasons for big differences.
//! Only GET requests; each page three times, the middle time kept.

use std::time::{Duration, Instant};

use serde::Serialize;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Timing {
    pub path: String,
    /// Milliseconds to the whole page; None when it didn't load.
    pub local_ms: Option<u32>,
    pub live_ms: Option<u32>,
    pub local_status: Option<u16>,
    pub live_status: Option<u16>,
    pub verdict: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedReport {
    pub rows: Vec<Timing>,
    /// One plain sentence on the overall picture.
    pub summary: String,
}

/// Paths to time: each starts with "/", no spaces; at most 5.
pub fn clean_paths(paths: &[String]) -> AppResult<Vec<String>> {
    let out: Vec<String> = paths
        .iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .take(5)
        .collect();
    if out.is_empty() {
        return Ok(vec!["/".into()]);
    }
    for p in &out {
        if !p.starts_with('/')
            || p.len() > 200
            || p.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(AppError::InvalidSettings(
                "Write each page as a path starting with /, for example /about.".into(),
            ));
        }
    }
    Ok(out)
}

pub fn verdict(local: Option<u32>, live: Option<u32>) -> String {
    match (local, live) {
        (Some(l), Some(r)) => {
            let (l, r) = (l.max(1) as f64, r.max(1) as f64);
            if r > l * 1.5 {
                format!("{:.1}× slower live", r / l)
            } else if l > r * 1.5 {
                format!("{:.1}× slower here", l / r)
            } else {
                "About the same".into()
            }
        }
        (None, Some(_)) => "Didn't load here".into(),
        (Some(_), None) => "Didn't load live".into(),
        (None, None) => "Didn't load".into(),
    }
}

pub fn summary(rows: &[Timing]) -> String {
    let both: Vec<(u32, u32)> = rows
        .iter()
        .filter_map(|t| Some((t.local_ms?, t.live_ms?)))
        .collect();
    if both.is_empty() {
        return "Portside couldn't time both versions. Check that the site is running and the live address is right.".into();
    }
    let local: u32 = both.iter().map(|b| b.0).sum();
    let live: u32 = both.iter().map(|b| b.1).sum();
    if live as f64 > local as f64 * 1.5 {
        "The live site is slower. The usual reasons are the hosting plan, missing page caching on the server, or the distance between you and the server.".into()
    } else if local as f64 > live as f64 * 1.5 {
        "This computer is slower. On Mac and Windows, files reaching Docker can slow PHP down: try the built-in engine or Mutagen (Site settings), and close what you don't need. The live site may also cache pages that aren't cached here.".into()
    } else {
        "Both are about as fast as each other.".into()
    }
}

fn join(base: &str, path: &str) -> String {
    format!("{}{path}", base.trim_end_matches('/'))
}

async fn time_once(client: &reqwest::Client, url: &str) -> Option<(u32, u16)> {
    let start = Instant::now();
    let resp = client.get(url).send().await.ok()?;
    let status = resp.status().as_u16();
    resp.bytes().await.ok()?;
    Some((
        start.elapsed().as_millis().min(u32::MAX as u128) as u32,
        status,
    ))
}

/// Three tries, the middle time (the first try warms caches on both sides).
async fn time_page(client: &reqwest::Client, url: &str) -> (Option<u32>, Option<u16>) {
    let mut times = Vec::new();
    let mut status = None;
    for _ in 0..3 {
        if let Some((ms, code)) = time_once(client, url).await {
            times.push(ms);
            status = Some(code);
        }
    }
    times.sort_unstable();
    (times.get(times.len() / 2).copied(), status)
}

fn build(local: bool) -> AppResult<reqwest::Client> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    let mut b = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(30))
        .user_agent("Portside speed check");
    if local {
        // Local development certificates; only this computer's sites.
        b = b.no_proxy().danger_accept_invalid_certs(true);
    }
    b.build().map_err(|e| {
        AppError::InvalidSettings(format!("Portside couldn't make a web request: {e}"))
    })
}

pub async fn compare(
    local_base: &str,
    live_base: &str,
    paths: &[String],
) -> AppResult<SpeedReport> {
    let host = reqwest::Url::parse(local_base)
        .ok()
        .and_then(|u| u.host_str().map(String::from))
        .unwrap_or_default();
    if !crate::mail::is_local(&host).await {
        return Err(AppError::InvalidSettings(
            "This site's address doesn't point at this computer.".into(),
        ));
    }
    let (lc, rc) = (build(true)?, build(false)?);
    let mut rows = Vec::new();
    for p in paths {
        let (local_ms, local_status) = time_page(&lc, &join(local_base, p)).await;
        let (live_ms, live_status) = time_page(&rc, &join(live_base, p)).await;
        rows.push(Timing {
            path: p.clone(),
            verdict: verdict(local_ms, live_ms),
            local_ms,
            live_ms,
            local_status,
            live_status,
        });
    }
    Ok(SpeedReport {
        summary: summary(&rows),
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_checked() {
        assert_eq!(clean_paths(&[]).unwrap(), vec!["/"]);
        assert_eq!(
            clean_paths(&[" /about ".into(), "".into()]).unwrap(),
            vec!["/about"]
        );
        assert!(clean_paths(&["about".into()]).is_err());
        assert!(clean_paths(&["/a b".into()]).is_err());
    }

    #[test]
    fn verdicts_and_summary() {
        assert_eq!(verdict(Some(100), Some(400)), "4.0× slower live");
        assert_eq!(verdict(Some(300), Some(100)), "3.0× slower here");
        assert_eq!(verdict(Some(100), Some(120)), "About the same");
        let rows = vec![Timing {
            path: "/".into(),
            local_ms: Some(900),
            live_ms: Some(200),
            local_status: Some(200),
            live_status: Some(200),
            verdict: String::new(),
        }];
        assert!(summary(&rows).starts_with("This computer is slower"));
        assert!(summary(&[]).contains("couldn't"));
    }

    #[test]
    fn joins_addresses() {
        assert_eq!(join("https://a.test/", "/x"), "https://a.test/x");
    }
}
