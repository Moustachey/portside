//! Scratch sites (made for trying something out, deleted with their files
//! after a few days unless kept) and SSH servers a site's files can be
//! uploaded to. Both are kept in Portside's data folder, never in the site.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::error::{AppError, AppResult};

fn read_json<T: Default + for<'de> Deserialize<'de>>(path: &Path) -> T {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> AppResult<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(value)?)?;
    Ok(())
}

/// Scratch sites: site name to when it's deleted (seconds since 1970).
pub struct Scratch {
    path: PathBuf,
}

impl Scratch {
    pub fn new(data: &Path) -> Self {
        Self {
            path: data.join("scratch-sites.json"),
        }
    }
    pub fn all(&self) -> BTreeMap<String, u64> {
        read_json(&self.path)
    }
    pub fn mark(&self, site: &str, days: u32) -> AppResult<()> {
        let mut all = self.all();
        all.insert(
            site.to_string(),
            crate::dbtools::now_secs() + u64::from(days.clamp(1, 30)) * 86_400,
        );
        write_json(&self.path, &all)
    }
    pub fn keep(&self, site: &str) -> AppResult<()> {
        let mut all = self.all();
        all.remove(site);
        write_json(&self.path, &all)
    }
}

/// Delete expired scratch sites: DDEV's record and database, then the
/// folder, but only the folder Portside made for that site.
pub async fn clean_up(app: &AppHandle) {
    let Some(state) = app.try_state::<crate::settings::SettingsState>() else {
        return;
    };
    let settings = state.0.lock().map(|s| s.clone()).unwrap_or_default();
    let Some(bin) = crate::paths::resolve_ddev(settings.ddev_path.as_deref()) else {
        return;
    };
    let Ok(data) = app.path().app_data_dir() else {
        return;
    };
    let scratch = Scratch::new(&data);
    let created = crate::sites::CreatedSites::new(&data).all();
    let now = crate::dbtools::now_secs();
    for (site, when) in scratch.all() {
        if when > now {
            continue;
        }
        let Some(made) = created.iter().find(|c| c.name == site) else {
            // Not one Portside made: never delete it.
            let _ = scratch.keep(&site);
            continue;
        };
        let out =
            crate::process::capture_ddev(&bin, &["delete", "--omit-snapshot", "--yes", &site])
                .await;
        if !out.is_ok_and(|o| o.success) {
            log::warn!("scratch site {site}: DDEV couldn't delete it; trying again later");
            continue;
        }
        let folder = PathBuf::from(&made.approot);
        if folder.join(".ddev").is_dir() && folder.file_name().is_some_and(|n| n == site.as_str()) {
            match std::fs::remove_dir_all(&folder) {
                Ok(()) => log::info!("scratch site {site} deleted with {}", folder.display()),
                Err(e) => log::warn!("scratch site {site}: folder not removed: {e}"),
            }
        }
        let _ = scratch.keep(&site);
    }
}

/// Check for expired scratch sites a minute after launch, then hourly.
pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(60)).await;
        loop {
            clean_up(&app).await;
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    });
}

/// An SSH server to upload a site's files to.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub name: String,
    pub host: String,
    pub user: String,
    pub port: u16,
    /// The folder on the server, e.g. /home/me/public_html.
    pub path: String,
    /// The live site's address, for speed comparisons (optional).
    #[serde(default)]
    pub url: String,
}

fn plain(s: &str, extra: &[char]) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') || extra.contains(&c)
        })
}

impl Server {
    /// A plain-English problem, if any part isn't safe or valid.
    pub fn problem(&self) -> Option<&'static str> {
        if !plain(&self.name, &[]) || self.name.len() > 40 {
            return Some("Give the server a short name: letters, numbers, dots and dashes.");
        }
        if !plain(&self.host, &[]) || self.host.len() > 253 {
            return Some("Use the server's address, for example example.com or 203.0.113.5.");
        }
        if !plain(&self.user, &[]) || self.user.len() > 64 {
            return Some("Use your SSH user name on the server.");
        }
        if self.port == 0 {
            return Some("Use the SSH port, usually 22.");
        }
        let path_ok = self.path.starts_with('/')
            && self.path.len() <= 300
            && !self.path.split('/').any(|p| p == "..")
            && self
                .path
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '-' | '_' | '~'));
        if !path_ok || self.path == "/" {
            return Some(
                "Use the full folder path on the server, for example /home/you/public_html.",
            );
        }
        if !self.url.is_empty()
            && !(self.url.len() <= 300
                && (self.url.starts_with("https://") || self.url.starts_with("http://"))
                && !self.url.chars().any(|c| c.is_whitespace() || c == '\''))
        {
            return Some("Use the live site's full address, for example https://example.com.");
        }
        None
    }

    /// The upload command, run in the site's web container (it has rsync
    /// and the SSH keys DDEV was given). Never deletes files on the server.
    pub fn rsync(&self, dry_run: bool, skip: &[String]) -> String {
        let check = if dry_run { " --dry-run" } else { "" };
        let check = format!("{check}{}", excludes(skip));
        let path = self.path.trim_end_matches('/');
        format!(
            "rsync -rlptz --itemize-changes{check} --exclude=.ddev --exclude=.git --exclude=node_modules --exclude=.portside-library -e 'ssh -p {} -o BatchMode=yes -o StrictHostKeyChecking=accept-new' /var/www/html/ '{}@{}:{path}/'",
            self.port, self.user, self.host
        )
    }
}

impl Server {
    fn ssh_opts(&self) -> String {
        format!(
            "ssh -p {} -o BatchMode=yes -o StrictHostKeyChecking=accept-new",
            self.port
        )
    }

    fn target(&self) -> String {
        format!("{}@{}", self.user, self.host)
    }

    /// Download the server's files into the site (`dry_run` only lists
    /// them). Local files with the same names are replaced; nothing local
    /// is deleted.
    pub fn rsync_pull(&self, dry_run: bool, skip: &[String]) -> String {
        let check = if dry_run { " --dry-run" } else { "" };
        let check = format!("{check}{}", excludes(skip));
        let path = self.path.trim_end_matches('/');
        format!(
            "rsync -rlptz --itemize-changes{check} --exclude=.ddev --exclude=.git --exclude=node_modules -e '{}' '{}:{path}/' /var/www/html/",
            self.ssh_opts(),
            self.target()
        )
    }

    /// Files on the server that are newer than this site's copies (a dry
    /// run): an upload would replace changes made on the server.
    pub fn rsync_newer_on_server(&self, skip: &[String]) -> String {
        self.rsync_pull(true, skip)
            .replacen("--itemize-changes", "--update --itemize-changes", 1)
    }

    /// Run `remote` on the server (`remote` must not hold single quotes).
    pub fn ssh(&self, remote: &str) -> String {
        format!("{} {} '{remote}'", self.ssh_opts(), self.target())
    }

    /// Back up the server's folder into ~/portside-backups before an upload.
    pub fn backup(&self, site: &str, stamp: &str) -> String {
        let path = self.path.trim_end_matches('/');
        self.ssh(&format!(
            "mkdir -p ~/portside-backups && tar czf ~/portside-backups/{site}-{stamp}.tar.gz -C {path} ."
        ))
    }

    /// Put a backup's files back (files added since stay).
    pub fn restore(&self, site: &str, stamp: &str) -> String {
        let path = self.path.trim_end_matches('/');
        self.ssh(&format!(
            "tar xzf ~/portside-backups/{site}-{stamp}.tar.gz -C {path}"
        ))
    }
}

/// `--exclude='/<file>'` for each file a Pack says never to sync (already
/// checked to be plain relative paths).
fn excludes(skip: &[String]) -> String {
    skip.iter().map(|f| format!(" --exclude='/{f}'")).collect()
}

/// What an upload or download would change, from rsync's itemised list.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct FlightPlan {
    pub new_files: usize,
    pub changed_files: usize,
    pub new_folders: usize,
    /// Up to 500 entries: ("new" | "changed" | "folder", path).
    pub items: Vec<(String, String)>,
    /// For uploads: files changed on the server since this site's copy
    /// (the upload would replace them).
    #[serde(default)]
    pub newer_on_server: Vec<String>,
}

pub fn parse_itemize(out: &str) -> FlightPlan {
    let mut plan = FlightPlan::default();
    for line in out.lines() {
        let Some((code, path)) = line.split_once(' ') else {
            continue;
        };
        if code.len() != 11 || !matches!(code.as_bytes()[0], b'<' | b'>' | b'c' | b'.') {
            continue;
        }
        let kind = match (code.as_bytes()[1], code.contains("+++")) {
            (b'd', true) => {
                plan.new_folders += 1;
                "folder"
            }
            (b'f', true) => {
                plan.new_files += 1;
                "new"
            }
            (b'f', false) if code.starts_with('<') || code.starts_with('>') => {
                plan.changed_files += 1;
                "changed"
            }
            _ => continue,
        };
        if plan.items.len() < 500 {
            plan.items.push((kind.to_string(), path.trim().to_string()));
        }
    }
    plan
}

/// Server backups Portside made: site to server name to stamps.
pub struct ServerBackups {
    path: PathBuf,
}

impl ServerBackups {
    pub fn new(data: &Path) -> Self {
        Self {
            path: data.join("server-backups.json"),
        }
    }
    pub fn list(&self, site: &str, server: &str) -> Vec<String> {
        let all: BTreeMap<String, BTreeMap<String, Vec<String>>> = read_json(&self.path);
        all.get(site)
            .and_then(|s| s.get(server))
            .cloned()
            .unwrap_or_default()
    }
    pub fn add(&self, site: &str, server: &str, stamp: &str) -> AppResult<()> {
        let mut all: BTreeMap<String, BTreeMap<String, Vec<String>>> = read_json(&self.path);
        all.entry(site.to_string())
            .or_default()
            .entry(server.to_string())
            .or_default()
            .push(stamp.to_string());
        write_json(&self.path, &all)
    }
}

pub struct Servers {
    path: PathBuf,
}

impl Servers {
    pub fn new(data: &Path) -> Self {
        Self {
            path: data.join("servers.json"),
        }
    }
    pub fn for_site(&self, site: &str) -> Vec<Server> {
        let all: BTreeMap<String, Vec<Server>> = read_json(&self.path);
        all.get(site).cloned().unwrap_or_default()
    }
    pub fn save(&self, site: &str, server: Server) -> AppResult<()> {
        if let Some(p) = server.problem() {
            return Err(AppError::InvalidSettings(p.into()));
        }
        let mut all: BTreeMap<String, Vec<Server>> = read_json(&self.path);
        let list = all.entry(site.to_string()).or_default();
        list.retain(|s| s.name != server.name);
        list.push(server);
        write_json(&self.path, &all)
    }
    pub fn remove(&self, site: &str, name: &str) -> AppResult<()> {
        let mut all: BTreeMap<String, Vec<Server>> = read_json(&self.path);
        if let Some(list) = all.get_mut(site) {
            list.retain(|s| s.name != name);
        }
        write_json(&self.path, &all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server() -> Server {
        Server {
            name: "live".into(),
            host: "example.com".into(),
            user: "me".into(),
            port: 22,
            path: "/home/me/public_html".into(),
            url: String::new(),
        }
    }

    #[test]
    fn servers_are_checked() {
        assert!(server().problem().is_none());
        assert!(Server {
            host: "a;rm -rf /".into(),
            ..server()
        }
        .problem()
        .is_some());
        assert!(Server {
            path: "/".into(),
            ..server()
        }
        .problem()
        .is_some());
        assert!(Server {
            path: "/home/../etc".into(),
            ..server()
        }
        .problem()
        .is_some());
        assert!(Server {
            path: "/x y".into(),
            ..server()
        }
        .problem()
        .is_some());
        assert!(Server {
            user: "-oProxyCommand=x".into(),
            ..server()
        }
        .problem()
        .is_some());
        let cmd = server().rsync(true, &[]);
        assert!(cmd.contains("--dry-run"));
        assert!(cmd.ends_with("'me@example.com:/home/me/public_html/'"));
        assert!(!cmd.contains("--delete"));
    }

    #[test]
    fn flight_plans_and_commands() {
        let out = "cd+++++++++ wp-content/uploads/2026/\n>f+++++++++ wp-content/uploads/2026/a.jpg\n<f.st...... index.php\n.d..t...... ./\nsent 1,234 bytes\n";
        let plan = parse_itemize(out);
        assert_eq!(
            (plan.new_files, plan.changed_files, plan.new_folders),
            (1, 1, 1)
        );
        assert_eq!(
            plan.items[1],
            ("new".into(), "wp-content/uploads/2026/a.jpg".into())
        );
        let s = server();
        assert!(s
            .rsync(false, &["wp-config.php".into()])
            .contains("--exclude='/wp-config.php'"));
        assert!(s
            .rsync_pull(true, &[])
            .contains("'me@example.com:/home/me/public_html/' /var/www/html/"));
        assert!(s.backup("blog", "20261224-1000").contains(
            "tar czf ~/portside-backups/blog-20261224-1000.tar.gz -C /home/me/public_html ."
        ));
        assert!(!s.restore("blog", "x").contains("--delete"));
    }

    #[test]
    fn scratch_marks() {
        let dir = std::env::temp_dir().join(format!("ps-scratch-{}", std::process::id()));
        let s = Scratch::new(&dir);
        s.mark("try", 7).unwrap();
        assert!(s.all()["try"] > crate::dbtools::now_secs());
        s.keep("try").unwrap();
        assert!(s.all().is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }
}
