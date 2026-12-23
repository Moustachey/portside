//! Optional automatic backups (off by default): every few days, each
//! running site's files and database are saved to a folder the person
//! chose, and older automatic backups there are removed. Sites that are
//! stopped are left alone (nothing is started for a backup).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::settings::SettingsState;

/// "YYYYMMDD-HHMM".
pub fn valid_stamp(s: &str) -> bool {
    s.len() == 13
        && s.chars()
            .enumerate()
            .all(|(i, c)| if i == 8 { c == '-' } else { c.is_ascii_digit() })
}

/// When each site was last backed up automatically (seconds since 1970).
struct Record {
    path: PathBuf,
}

impl Record {
    fn new(data: &Path) -> Self {
        Self {
            path: data.join("auto-backups.json"),
        }
    }
    fn all(&self) -> BTreeMap<String, u64> {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }
    fn set(&self, site: &str, at: u64) {
        let mut all = self.all();
        all.insert(site.to_string(), at);
        if let Ok(text) = serde_json::to_string_pretty(&all) {
            let _ = std::fs::write(&self.path, text);
        }
    }
}

/// Backup stamps for `site` in `folder`, oldest first. Only names that
/// match what Portside writes count.
pub fn stamps(folder: &Path, site: &str) -> Vec<String> {
    let prefix = format!("{site}-");
    let mut out: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| {
            let rest = n.strip_prefix(&prefix)?;
            let stamp = rest
                .strip_suffix("-files.tar.gz")
                .or_else(|| rest.strip_suffix("-database.sql.gz"))?;
            valid_stamp(stamp).then(|| stamp.to_string())
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Remove all but the newest `keep` automatic backups of `site`.
pub fn prune(folder: &Path, site: &str, keep: usize) {
    let all = stamps(folder, site);
    for stamp in all.iter().take(all.len().saturating_sub(keep)) {
        for end in ["files.tar.gz", "database.sql.gz"] {
            let f = folder.join(format!("{site}-{stamp}-{end}"));
            if f.is_file() {
                match std::fs::remove_file(&f) {
                    Ok(()) => log::info!("removed old automatic backup {}", f.display()),
                    Err(e) => log::warn!("couldn't remove {}: {e}", f.display()),
                }
            }
        }
    }
}

/// The time as a stamp (UTC: the background check has no reliable local
/// time zone).
fn stamp_now() -> String {
    crate::dbtools::date_stamp(crate::dbtools::now_secs())
}

/// Check once: back up running sites whose last automatic backup is due
/// (or all running sites with `force`). Returns how many were backed up.
pub async fn run_once(app: &AppHandle, force: bool) -> usize {
    use std::sync::atomic::{AtomicBool, Ordering};
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if RUNNING.swap(true, Ordering::SeqCst) {
        return 0;
    }
    let done = back_up_due(app, force).await;
    RUNNING.store(false, Ordering::SeqCst);
    done
}

async fn back_up_due(app: &AppHandle, force: bool) -> usize {
    let settings = match app.try_state::<SettingsState>() {
        Some(s) => s.0.lock().map(|s| s.clone()).unwrap_or_default(),
        None => return 0,
    };
    let Some(folder) = settings
        .auto_backup_folder
        .clone()
        .filter(|f| !f.is_empty())
    else {
        return 0;
    };
    let folder = PathBuf::from(folder);
    if !folder.is_dir() {
        log::warn!("automatic backups: folder {} isn't there", folder.display());
        return 0;
    }
    let Some(bin) = crate::paths::resolve_ddev(settings.ddev_path.as_deref()) else {
        return 0;
    };
    let Ok(data) = app.path().app_data_dir() else {
        return 0;
    };
    let record = Record::new(&data);
    let last = record.all();
    let due_after = u64::from(settings.auto_backup_days) * 86_400;
    let Ok(projects) = crate::ddev::list(&bin).await else {
        return 0;
    };
    let mut done = 0;
    for p in projects
        .iter()
        .filter(|p| p.status.to_lowercase().starts_with("running"))
    {
        let now = crate::dbtools::now_secs();
        if !force
            && last
                .get(&p.name)
                .is_some_and(|t| now.saturating_sub(*t) < due_after)
        {
            continue;
        }
        let src = PathBuf::from(&p.approot);
        let plan =
            match crate::commands::plan_backup(&bin, &p.name, &src, &folder, &stamp_now()).await {
                Ok(plan) => plan,
                Err(e) => {
                    log::warn!("automatic backup of {} failed: {e}", p.name);
                    continue;
                }
            };
        let mut ok = true;
        for step in &plan.steps {
            let mut cmd = crate::process::ddev_command(&bin, step.cwd.as_deref());
            cmd.args(&step.args);
            match tokio::time::timeout(Duration::from_secs(1800), cmd.output()).await {
                Ok(Ok(o)) if o.status.success() => {}
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            record.set(&p.name, now);
            prune(&folder, &p.name, settings.auto_backup_keep as usize);
            log::info!("automatic backup of {} done", p.name);
            done += 1;
        } else {
            log::warn!(
                "automatic backup of {}: the database couldn't be saved",
                p.name
            );
            let _ = std::fs::remove_file(&plan.files);
        }
    }
    done
}

/// Start the background check: a few minutes after launch, then hourly.
pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(300)).await;
        loop {
            run_once(&app, false).await;
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_portside_backups_are_pruned() {
        let dir = std::env::temp_dir().join(format!("ps-autobackup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for s in ["20261201-0100", "20261208-0100", "20261215-0100"] {
            std::fs::write(dir.join(format!("blog-{s}-files.tar.gz")), "x").unwrap();
            std::fs::write(dir.join(format!("blog-{s}-database.sql.gz")), "x").unwrap();
        }
        std::fs::write(dir.join("blog-notes.txt"), "keep").unwrap();
        std::fs::write(
            dir.join("blog-shop-20261201-0100-files.tar.gz"),
            "other site",
        )
        .unwrap();
        assert_eq!(stamps(&dir, "blog").len(), 3);
        prune(&dir, "blog", 2);
        assert_eq!(stamps(&dir, "blog"), vec!["20261208-0100", "20261215-0100"]);
        assert!(dir.join("blog-notes.txt").exists());
        assert!(dir.join("blog-shop-20261201-0100-files.tar.gz").exists());
        std::fs::remove_dir_all(&dir).ok();
        assert!(valid_stamp("20261224-0950"));
        assert!(!valid_stamp("2026122-40950"));
    }
}
