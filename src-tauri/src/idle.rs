//! Pause idle sites (off by default): a running site whose web container
//! has had no network traffic for the chosen number of minutes is paused
//! with `ddev pause`, which frees memory and CPU and keeps everything as
//! it was. Starting it again takes a few seconds.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};

use crate::settings::SettingsState;

pub const EVENT_PAUSED: &str = "sites://paused";

/// `name -> net I/O text` from `docker stats` lines like
/// "ddev-blog-web\t1.2kB / 3.4kB".
pub fn parse_stats(out: &str) -> HashMap<String, String> {
    out.lines()
        .filter_map(|l| {
            let (name, io) = l.split_once('\t')?;
            let site = name.trim().strip_prefix("ddev-")?.strip_suffix("-web")?;
            Some((site.to_string(), io.trim().to_string()))
        })
        .collect()
}

/// Tracks when each site's traffic last changed.
#[derive(Default)]
pub struct Watch {
    seen: HashMap<String, (String, Instant)>,
}

impl Watch {
    /// Feed the latest stats; returns the sites idle for at least `limit`.
    pub fn update(
        &mut self,
        now: Instant,
        stats: &HashMap<String, String>,
        limit: Duration,
    ) -> Vec<String> {
        self.seen.retain(|site, _| stats.contains_key(site));
        let mut idle = Vec::new();
        for (site, io) in stats {
            match self.seen.get_mut(site) {
                Some((last, since)) if last == io => {
                    if now.duration_since(*since) >= limit {
                        idle.push(site.clone());
                    }
                }
                Some(entry) => *entry = (io.clone(), now),
                None => {
                    self.seen.insert(site.clone(), (io.clone(), now));
                }
            }
        }
        idle.sort();
        idle
    }

    pub fn forget(&mut self, site: &str) {
        self.seen.remove(site);
    }
}

fn minutes(app: &AppHandle) -> u32 {
    app.state::<SettingsState>()
        .0
        .lock()
        .map(|s| s.pause_idle_minutes)
        .unwrap_or(0)
}

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut watch = Watch::default();
        loop {
            tokio::time::sleep(Duration::from_secs(120)).await;
            let mins = minutes(&app);
            if mins == 0 {
                watch = Watch::default();
                continue;
            }
            let Some(out) = crate::resources::docker(&[
                "stats",
                "--no-stream",
                "--format",
                "{{.Name}}\t{{.NetIO}}",
            ])
            .await
            else {
                continue;
            };
            let stats = parse_stats(&out);
            let idle = watch.update(
                Instant::now(),
                &stats,
                Duration::from_secs(u64::from(mins) * 60),
            );
            if idle.is_empty() {
                continue;
            }
            let ddev_path = app
                .state::<SettingsState>()
                .0
                .lock()
                .map(|s| s.ddev_path.clone())
                .unwrap_or_default();
            let Some(bin) = crate::paths::resolve_ddev(ddev_path.as_deref()) else {
                continue;
            };
            let data = app.path().app_data_dir().ok();
            for site in idle {
                // In the dev sandbox, never touch the owner's own sites.
                if crate::devmode::sandbox_home().is_some()
                    && !data
                        .as_ref()
                        .is_some_and(|d| crate::sites::CreatedSites::new(d).contains(&site))
                {
                    continue;
                }
                if crate::ddev::validate_project_name(&site).is_err() {
                    continue;
                }
                watch.forget(&site);
                match crate::process::capture_ddev(&bin, &["pause", &site]).await {
                    Ok(o) if o.success => {
                        log::info!("{site}: paused after {mins} idle minutes");
                        let _ = app.emit(EVENT_PAUSED, &site);
                    }
                    Ok(o) => log::warn!("{site}: pause failed: {}", o.stderr.trim()),
                    Err(e) => log::warn!("{site}: pause failed: {e}"),
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_web_container_traffic() {
        let s = parse_stats("ddev-blog-web\t1kB / 2kB\nddev-blog-db\t5kB / 1kB\nddev-router\t9kB / 9kB\nredis\t0B / 0B\n");
        assert_eq!(s.len(), 1);
        assert_eq!(s["blog"], "1kB / 2kB");
    }

    #[test]
    fn idle_only_after_the_limit_with_no_traffic() {
        let mut w = Watch::default();
        let t0 = Instant::now();
        let limit = Duration::from_secs(600);
        let mut s = HashMap::new();
        s.insert("blog".to_string(), "1kB / 2kB".to_string());
        assert!(w.update(t0, &s, limit).is_empty());
        assert!(w
            .update(t0 + Duration::from_secs(300), &s, limit)
            .is_empty());
        assert_eq!(
            w.update(t0 + Duration::from_secs(601), &s, limit),
            vec!["blog"]
        );
        // Traffic resets the clock.
        s.insert("blog".to_string(), "2kB / 2kB".to_string());
        assert!(w
            .update(t0 + Duration::from_secs(700), &s, limit)
            .is_empty());
        assert!(w
            .update(t0 + Duration::from_secs(1200), &s, limit)
            .is_empty());
        assert_eq!(
            w.update(t0 + Duration::from_secs(1301), &s, limit),
            vec!["blog"]
        );
    }
}
