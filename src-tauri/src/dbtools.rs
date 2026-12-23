//! Snapshots, database import/export and PHP/web server settings.
//! Every change runs as plain DDEV commands, so "Copy as DDEV command"
//! shows exactly what happens.

use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::ddev::Step;
use crate::error::{AppError, AppResult};

/// PHP versions offered in the site settings.
pub const PHP_VERSIONS: &[&str] = &[
    "5.6", "7.0", "7.1", "7.2", "7.3", "7.4", "8.0", "8.1", "8.2", "8.3", "8.4", "8.5",
];
/// Web servers offered in the site settings.
pub const WEBSERVERS: &[&str] = &["apache-fpm", "nginx-fpm"];
/// Node.js versions offered in the site settings.
pub const NODE_VERSIONS: &[&str] = &["18", "20", "22", "24"];

/// The settings Portside can change without anyone editing files.
#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SiteConfig {
    pub php: String,
    pub webserver: String,
    /// Empty: DDEV's default.
    pub nodejs: String,
    /// Extra full addresses, e.g. "shop.local".
    pub fqdns: Vec<String>,
    /// Environment variables for the web container, as KEY=value.
    pub env: Vec<String>,
}

fn unquote(v: &str) -> String {
    let v = v.split(" #").next().unwrap_or(v).trim();
    v.trim_matches(['"', '\'']).to_string()
}

/// A top-level `key: value` from DDEV's config.yaml.
pub fn yaml_scalar(yaml: &str, key: &str) -> String {
    let prefix = format!("{key}:");
    yaml.lines()
        .find_map(|l| l.strip_prefix(&prefix).map(unquote))
        .unwrap_or_default()
}

/// A top-level list from DDEV's config.yaml, inline (`[a, b]`) or one
/// `- item` per line.
pub fn yaml_list(yaml: &str, key: &str) -> Vec<String> {
    let prefix = format!("{key}:");
    let mut lines = yaml.lines();
    while let Some(l) = lines.next() {
        let Some(rest) = l.strip_prefix(&prefix) else {
            continue;
        };
        let rest = rest.split(" #").next().unwrap_or(rest).trim();
        if let Some(inner) = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            return inner
                .split(',')
                .map(unquote)
                .filter(|v| !v.is_empty())
                .collect();
        }
        if !rest.is_empty() {
            return vec![unquote(rest)];
        }
        let mut out = Vec::new();
        for item in lines.by_ref() {
            let t = item.trim();
            if let Some(v) = t.strip_prefix("- ") {
                out.push(unquote(v));
            } else if t.is_empty() || t.starts_with('#') {
                continue;
            } else {
                break;
            }
        }
        return out;
    }
    Vec::new()
}

/// Node, extra addresses and environment from a site's config.yaml.
pub fn read_config(yaml: &str) -> SiteConfig {
    SiteConfig {
        nodejs: yaml_scalar(yaml, "nodejs_version"),
        fqdns: yaml_list(yaml, "additional_fqdns"),
        env: yaml_list(yaml, "web_environment"),
        ..Default::default()
    }
}

/// KEY=value, with a key DDEV and shells accept and no commas or line
/// breaks in the value (DDEV's flag uses commas between variables).
pub fn valid_env(entry: &str) -> bool {
    let Some((k, v)) = entry.split_once('=') else {
        return false;
    };
    let mut chars = k.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !v.contains([',', '\n', '\r'])
}

/// Check a change. Returns a plain-English problem, if any.
pub fn check_change(c: &SiteConfig) -> Option<String> {
    if !c.php.is_empty() && !PHP_VERSIONS.contains(&c.php.as_str()) {
        return Some("Pick a PHP version from the list.".into());
    }
    if !c.webserver.is_empty() && !WEBSERVERS.contains(&c.webserver.as_str()) {
        return Some("Pick a web server from the list.".into());
    }
    if !c.nodejs.is_empty() && !NODE_VERSIONS.contains(&c.nodejs.as_str()) {
        return Some("Pick a Node.js version from the list.".into());
    }
    if let Some(bad) = c
        .fqdns
        .iter()
        .find(|h| !crate::hosts::valid_host(h) || !h.contains('.'))
    {
        return Some(format!(
            "\"{bad}\" isn't a full site address, like shop.local."
        ));
    }
    if let Some(bad) = c.env.iter().find(|e| !valid_env(e)) {
        return Some(format!(
            "\"{bad}\" should look like NAME=value (letters, numbers and _ in the name, no commas in the value)."
        ));
    }
    None
}

/// The config.yaml keys a change touches, for the override check.
pub fn changed_keys(now: &SiteConfig, next: &SiteConfig) -> Vec<&'static str> {
    let mut keys = Vec::new();
    if !next.php.is_empty() && next.php != now.php {
        keys.push("php_version");
    }
    if !next.webserver.is_empty() && next.webserver != now.webserver {
        keys.push("webserver_type");
    }
    if next.nodejs != now.nodejs && !next.nodejs.is_empty() {
        keys.push("nodejs_version");
    }
    if next.fqdns != now.fqdns {
        keys.push("additional_fqdns");
    }
    if next.env != now.env {
        keys.push("web_environment");
    }
    keys
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub name: String,
    /// Seconds since 1970.
    pub created: u64,
    pub bytes: u64,
    pub note: String,
}

/// The VS Code debug configuration for Xdebug in DDEV (port 9003, files
/// served from /var/www/html in the web container).
pub const LAUNCH_CONFIG: &str = r#"{
  "name": "Listen for Xdebug (DDEV)",
  "type": "php",
  "request": "launch",
  "port": 9003,
  "hostname": "0.0.0.0",
  "pathMappings": {
    "/var/www/html": "${workspaceFolder}"
  }
}"#;

/// A whole launch.json with that configuration.
pub const LAUNCH_FILE: &str = r#"{
  "version": "0.2.0",
  "configurations": [
    {
      "name": "Listen for Xdebug (DDEV)",
      "type": "php",
      "request": "launch",
      "port": 9003,
      "hostname": "0.0.0.0",
      "pathMappings": {
        "/var/www/html": "${workspaceFolder}"
      }
    }
  ]
}
"#;

/// Snapshot names: letters, digits, dash, underscore and dot.
pub fn valid_snapshot_name(name: &str) -> bool {
    (1..=80).contains(&name.len())
        && !name.starts_with(['.', '-'])
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// A snapshot name from a label the person typed ("Before theme update"
/// becomes "before-theme-update").
pub fn slug(label: &str) -> String {
    let mut out = String::new();
    for c in label.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').chars().take(60).collect()
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Snapshots in a site's folder, newest first.
pub fn list(folder: &Path, notes: &Notes) -> Vec<Snapshot> {
    let dir = folder.join(".ddev").join("db_snapshots");
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<Snapshot> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let file = e.file_name().into_string().ok()?;
            if file.starts_with('.') {
                return None;
            }
            let created = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_secs();
            let name = crate::details::snapshot_name(&file);
            Some(Snapshot {
                note: notes.get(folder, &name),
                bytes: crate::resources::folder_size(&e.path()),
                name,
                created,
            })
        })
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.created));
    out
}

/// Delete a snapshot's files. Returns how many entries were removed.
pub fn delete(folder: &Path, snapshot: &str) -> AppResult<usize> {
    if !valid_snapshot_name(snapshot) {
        return Err(AppError::InvalidSettings(
            "That snapshot name isn't valid.".into(),
        ));
    }
    let dir = folder.join(".ddev").join("db_snapshots");
    let mut removed = 0;
    for e in std::fs::read_dir(&dir)?.filter_map(|e| e.ok()) {
        let Ok(file) = e.file_name().into_string() else {
            continue;
        };
        if crate::details::snapshot_name(&file) != snapshot {
            continue;
        }
        let path = e.path();
        if path.is_dir() {
            std::fs::remove_dir_all(&path)?;
        } else {
            std::fs::remove_file(&path)?;
        }
        removed += 1;
    }
    Ok(removed)
}

pub fn take_steps(dir: &Path, snapshot: &str) -> Vec<Step> {
    vec![
        Step::new(&["start", "-y"]).in_dir(dir),
        Step::new(&["snapshot", &format!("--name={snapshot}")]).in_dir(dir),
    ]
}

/// Restore a snapshot, saving the current database first if asked.
pub fn restore_steps(dir: &Path, snapshot: &str, save_first: Option<&str>) -> Vec<Step> {
    let mut steps = vec![Step::new(&["start", "-y"]).in_dir(dir)];
    if let Some(first) = save_first {
        steps.push(Step::new(&["snapshot", &format!("--name={first}")]).in_dir(dir));
    }
    steps.push(Step::new(&["snapshot", "restore", snapshot]).in_dir(dir));
    steps
}

/// Export the database to `file` (a path DDEV can reach). Gzipped unless
/// the file name ends in `.sql`.
pub fn export_steps(dir: &Path, file: &str) -> Vec<Step> {
    let mut args = vec!["export-db".to_string(), format!("--file={file}")];
    if file.to_ascii_lowercase().ends_with(".sql") {
        args.push("--gzip=false".into());
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    vec![
        Step::new(&["start", "-y"]).in_dir(dir),
        Step::new(&refs).in_dir(dir),
    ]
}

/// Replace the database with `file`, after a snapshot if asked.
pub fn import_steps(dir: &Path, file: &str, save_first: Option<&str>) -> Vec<Step> {
    let mut steps = vec![Step::new(&["start", "-y"]).in_dir(dir)];
    if let Some(first) = save_first {
        steps.push(Step::new(&["snapshot", &format!("--name={first}")]).in_dir(dir));
    }
    steps.push(Step::new(&["import-db", &format!("--file={file}")]).in_dir(dir));
    steps
}

/// Database files DDEV can import.
pub fn importable(file: &str) -> bool {
    let f = file.to_ascii_lowercase();
    [
        ".sql", ".sql.gz", ".gz", ".zip", ".tar", ".tar.gz", ".tgz", ".bz2", ".xz",
    ]
    .iter()
    .any(|ext| f.ends_with(ext))
}

/// One `ddev config` with only what changed, then a restart if running.
pub fn config_steps(dir: &Path, now: &SiteConfig, next: &SiteConfig, running: bool) -> Vec<Step> {
    let mut args = vec!["config".to_string()];
    for key in changed_keys(now, next) {
        args.push(match key {
            "php_version" => format!("--php-version={}", next.php),
            "webserver_type" => format!("--webserver-type={}", next.webserver),
            "nodejs_version" => format!("--nodejs-version={}", next.nodejs),
            "additional_fqdns" => format!("--additional-fqdns={}", next.fqdns.join(",")),
            _ => format!("--web-environment={}", next.env.join(",")),
        });
    }
    if args.len() == 1 {
        return Vec::new();
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut steps = vec![Step::new(&refs).in_dir(dir)];
    if running {
        steps.push(Step::new(&["restart"]).in_dir(dir));
    }
    steps
}

/// The `config.*.yaml` override that sets `key`, if one does: a change in
/// config.yaml would be undone by it.
pub fn override_for(dir: &Path, key: &str) -> Option<String> {
    let ddev = dir.join(".ddev");
    let mut files: Vec<String> = std::fs::read_dir(&ddev)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("config.") && n.ends_with(".yaml") && n != "config.yaml")
        .collect();
    files.sort();
    let prefix = format!("{key}:");
    files.into_iter().rev().find(|f| {
        std::fs::read_to_string(ddev.join(f))
            .map(|y| y.lines().any(|l| l.starts_with(&prefix)))
            .unwrap_or(false)
    })
}

/// Notes on snapshots, kept by Portside (DDEV has no place for them).
pub struct Notes {
    path: PathBuf,
}

impl Notes {
    pub fn new(app_data: &Path) -> Self {
        Self {
            path: app_data.join("snapshot-notes.json"),
        }
    }
    fn key(folder: &Path, name: &str) -> String {
        format!("{}|{name}", folder.display())
    }
    fn all(&self) -> BTreeMap<String, String> {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }
    pub fn get(&self, folder: &Path, name: &str) -> String {
        self.all()
            .remove(&Self::key(folder, name))
            .unwrap_or_default()
    }
    pub fn set(&self, folder: &Path, name: &str, note: &str) -> AppResult<()> {
        let mut all = self.all();
        let note: String = note.trim().chars().take(500).collect();
        if note.is_empty() {
            all.remove(&Self::key(folder, name));
        } else {
            all.insert(Self::key(folder, name), note);
        }
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&self.path, serde_json::to_string_pretty(&all)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(steps: &[Step]) -> Vec<String> {
        steps.iter().map(|s| s.args.join(" ")).collect()
    }

    #[test]
    fn launch_file_is_json() {
        let v: serde_json::Value = serde_json::from_str(LAUNCH_FILE).unwrap();
        assert_eq!(v["configurations"][0]["port"], 9003);
        let _: serde_json::Value = serde_json::from_str(LAUNCH_CONFIG).unwrap();
    }

    #[test]
    fn names_and_slugs() {
        assert_eq!(slug("  Before theme update! "), "before-theme-update");
        assert_eq!(slug("***"), "");
        assert!(valid_snapshot_name("blog_1766000000"));
        assert!(!valid_snapshot_name("../x"));
        assert!(!valid_snapshot_name("-x"));
        assert!(!valid_snapshot_name(""));
    }

    #[test]
    fn reads_and_checks_site_config() {
        let yaml = "name: blog\nnodejs_version: \"22\"\nadditional_fqdns:\n  - shop.local\n  - \"blog.test\"\nweb_environment: [APP_ENV=local, DEBUG=1]\n";
        let c = read_config(yaml);
        assert_eq!(c.nodejs, "22");
        assert_eq!(c.fqdns, vec!["shop.local", "blog.test"]);
        assert_eq!(c.env, vec!["APP_ENV=local", "DEBUG=1"]);
        assert!(read_config("name: x\n").fqdns.is_empty());
        assert!(valid_env("APP_ENV=local"));
        assert!(!valid_env("1X=a"));
        assert!(!valid_env("A=b,c"));
        assert!(!valid_env("noequals"));
        let bad = SiteConfig {
            fqdns: vec!["shop".into()],
            ..Default::default()
        };
        assert!(check_change(&bad).is_some());
        assert!(check_change(&c).is_none());
    }

    #[test]
    fn plans() {
        let d = Path::new("/s/blog");
        assert_eq!(
            args(&restore_steps(d, "old", Some("blog_before-restore"))),
            vec![
                "start -y",
                "snapshot --name=blog_before-restore",
                "snapshot restore old"
            ]
        );
        assert_eq!(
            args(&export_steps(d, "/tmp/blog.sql")),
            vec!["start -y", "export-db --file=/tmp/blog.sql --gzip=false"]
        );
        assert_eq!(
            args(&export_steps(d, "/tmp/blog.sql.gz"))[1],
            "export-db --file=/tmp/blog.sql.gz"
        );
        assert_eq!(
            args(&import_steps(d, "/tmp/x.sql", None)),
            vec!["start -y", "import-db --file=/tmp/x.sql"]
        );
        let now = SiteConfig {
            php: "8.2".into(),
            webserver: "nginx-fpm".into(),
            ..Default::default()
        };
        let next = SiteConfig {
            php: "8.3".into(),
            webserver: "nginx-fpm".into(),
            fqdns: vec!["shop.local".into(), "blog.test".into()],
            env: vec!["APP_ENV=local".into()],
            ..Default::default()
        };
        assert_eq!(
            args(&config_steps(d, &now, &next, true)),
            vec![
                "config --php-version=8.3 --additional-fqdns=shop.local,blog.test --web-environment=APP_ENV=local",
                "restart"
            ]
        );
        assert!(config_steps(d, &now, &now, true).is_empty());
        assert!(importable("dump.SQL.gz"));
        assert!(!importable("photo.png"));
    }

    #[test]
    fn snapshots_notes_and_delete() {
        let root = std::env::temp_dir().join(format!("ps-db-{}", std::process::id()));
        let snaps = root.join(".ddev").join("db_snapshots");
        std::fs::create_dir_all(snaps.join("dir-snap-mariadb_10.11")).unwrap();
        std::fs::write(snaps.join("file-snap-mariadb_10.11.gz"), "abc").unwrap();
        std::fs::write(
            root.join(".ddev").join("config.local.yaml"),
            "php_version: \"8.1\"\n",
        )
        .unwrap();
        let notes = Notes::new(&root);
        notes
            .set(&root, "file-snap", "Before the big change")
            .unwrap();
        let list = list(&root, &notes);
        assert_eq!(list.len(), 2);
        assert_eq!(
            list.iter().find(|s| s.name == "file-snap").unwrap().note,
            "Before the big change"
        );
        assert_eq!(delete(&root, "dir-snap").unwrap(), 1);
        assert_eq!(delete(&root, "nope").unwrap(), 0);
        assert!(delete(&root, "../x").is_err());
        assert_eq!(
            override_for(&root, "php_version").as_deref(),
            Some("config.local.yaml")
        );
        assert_eq!(override_for(&root, "webserver_type"), None);
        std::fs::remove_dir_all(&root).ok();
    }
}

/// PHP limits Portside can set, kept in `.ddev/php/portside.ini` (DDEV
/// reads every .ini in that folder). Empty means PHP's own default.
#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PhpLimits {
    pub memory_limit: String,
    pub upload_max_filesize: String,
    pub post_max_size: String,
    pub max_execution_time: String,
}

pub const PHP_INI: &str = "portside.ini";
const PHP_INI_HEADER: &str =
    "; Written by Portside (Site settings > PHP limits). Safe to edit or delete.";

impl PhpLimits {
    fn pairs(&self) -> [(&'static str, &String); 4] {
        [
            ("memory_limit", &self.memory_limit),
            ("upload_max_filesize", &self.upload_max_filesize),
            ("post_max_size", &self.post_max_size),
            ("max_execution_time", &self.max_execution_time),
        ]
    }

    /// A plain-English problem, if a value isn't one PHP accepts.
    pub fn problem(&self) -> Option<String> {
        let size = |v: &str| {
            v.is_empty()
                || v == "-1"
                || (v.len() <= 8
                    && v.trim_end_matches(['K', 'M', 'G', 'k', 'm', 'g'])
                        .chars()
                        .all(|c| c.is_ascii_digit())
                    && v.chars().next().is_some_and(|c| c.is_ascii_digit()))
        };
        for (key, v) in self.pairs() {
            let ok = if key == "max_execution_time" {
                v.is_empty() || (v.len() <= 6 && v.chars().all(|c| c.is_ascii_digit()))
            } else {
                size(v)
            };
            if !ok {
                return Some(format!(
                    "{key}: use a number, optionally followed by K, M or G (for example 512M)."
                ));
            }
        }
        None
    }

    pub fn read(dir: &Path) -> Self {
        let text = std::fs::read_to_string(dir.join(".ddev/php").join(PHP_INI)).unwrap_or_default();
        let get = |key: &str| {
            text.lines()
                .filter_map(|l| l.split_once('='))
                .find(|(k, _)| k.trim() == key)
                .map(|(_, v)| unquote(v))
                .unwrap_or_default()
        };
        Self {
            memory_limit: get("memory_limit"),
            upload_max_filesize: get("upload_max_filesize"),
            post_max_size: get("post_max_size"),
            max_execution_time: get("max_execution_time"),
        }
    }

    pub fn to_ini(&self) -> String {
        let mut out = format!("{PHP_INI_HEADER}\n[PHP]\n");
        for (key, v) in self.pairs() {
            if !v.is_empty() {
                out.push_str(&format!("{key} = {v}\n"));
            }
        }
        out
    }

    /// Write the file (or remove it when nothing is set).
    pub fn write(&self, dir: &Path) -> AppResult<()> {
        let folder = dir.join(".ddev/php");
        let file = folder.join(PHP_INI);
        if self.pairs().iter().all(|(_, v)| v.is_empty()) {
            if file.exists() {
                std::fs::remove_file(file)?;
            }
            return Ok(());
        }
        std::fs::create_dir_all(&folder)?;
        std::fs::write(file, self.to_ini())?;
        Ok(())
    }
}

/// Portside's automatic snapshots (taken before a restore, import, rename
/// or Pack change) of one site, oldest first, beyond the newest `keep`.
pub fn auto_to_prune(snapshots: &[Snapshot], keep: usize) -> Vec<String> {
    let mut auto: Vec<&Snapshot> = snapshots
        .iter()
        .filter(|s| s.name.contains("_before-"))
        .collect();
    auto.sort_by_key(|s| s.created);
    let extra = auto.len().saturating_sub(keep);
    auto.into_iter()
        .take(extra)
        .map(|s| s.name.clone())
        .collect()
}

#[cfg(test)]
mod limits_tests {
    use super::*;

    struct ProjectDir(PathBuf);
    impl ProjectDir {
        fn path(&self) -> &Path {
            &self.0
        }
    }

    #[test]
    fn php_limits_round_trip_and_check() {
        let root = std::env::temp_dir().join(format!("ps-limits-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let dir = ProjectDir(root);
        let l = PhpLimits {
            memory_limit: "512M".into(),
            max_execution_time: "300".into(),
            ..Default::default()
        };
        assert!(l.problem().is_none());
        l.write(dir.path()).unwrap();
        assert_eq!(PhpLimits::read(dir.path()), l);
        PhpLimits::default().write(dir.path()).unwrap();
        assert!(!dir.path().join(".ddev/php/portside.ini").exists());
        let bad = PhpLimits {
            memory_limit: "512M\nauto_prepend_file=x".into(),
            ..Default::default()
        };
        assert!(bad.problem().is_some());
        std::fs::remove_dir_all(&dir.0).ok();
        assert!(PhpLimits {
            post_max_size: "M".into(),
            ..Default::default()
        }
        .problem()
        .is_some());
    }

    #[test]
    fn only_old_automatic_snapshots_are_pruned() {
        let snap = |name: &str, created| Snapshot {
            name: name.into(),
            created,
            bytes: 0,
            note: String::new(),
        };
        let list = vec![
            snap("blog_before-import_1", 1),
            snap("blog_mine", 2),
            snap("blog_before-restore_3", 3),
            snap("blog_before-import_4", 4),
        ];
        assert_eq!(
            auto_to_prune(&list, 2),
            vec!["blog_before-import_1".to_string()]
        );
        assert!(auto_to_prune(&list, 5).is_empty());
    }
}

/// Database servers DDEV can move a site's database to (MariaDB and MySQL;
/// PostgreSQL sites keep theirs).
pub const DATABASES: &[&str] = &[
    "mariadb:10.4",
    "mariadb:10.6",
    "mariadb:10.11",
    "mariadb:11.4",
    "mariadb:11.8",
    "mysql:5.7",
    "mysql:8.0",
    "mysql:8.4",
];

/// The site's database as "type:version", from config.yaml's `database:`
/// block. DDEV's default when it isn't set.
pub fn read_database(yaml: &str) -> String {
    let mut lines = yaml.lines().skip_while(|l| !l.starts_with("database:"));
    lines.next();
    let (mut kind, mut version) = (String::new(), String::new());
    for l in lines.take_while(|l| l.starts_with(' ') || l.starts_with('\t')) {
        let l = l.trim();
        if let Some(v) = l.strip_prefix("type:") {
            kind = unquote(v);
        } else if let Some(v) = l.strip_prefix("version:") {
            version = unquote(v);
        }
    }
    if kind.is_empty() {
        return "mariadb:10.11".into();
    }
    format!("{kind}:{version}")
}

#[cfg(test)]
mod database_tests {
    use super::*;

    #[test]
    fn database_is_read() {
        assert_eq!(
            read_database(
                "name: x\ndatabase:\n  type: mysql\n  version: \"8.0\"\nphp_version: 8.3\n"
            ),
            "mysql:8.0"
        );
        assert_eq!(read_database("name: x\n"), "mariadb:10.11");
        assert!(DATABASES.contains(&"mysql:8.4"));
    }
}

/// A PhpStorm server for a DDEV site: the site's host name, with the site
/// folder mapped to /var/www/html (DDEV tells Xdebug this server name).
pub fn phpstorm_server(host: &str, id: &str) -> String {
    format!(
        r#"    <servers>
      <server host="{host}" id="{id}" name="{host}" port="443" use_path_mappings="true">
        <path_mappings>
          <mapping local-root="$PROJECT_DIR$" remote-root="/var/www/html" />
        </path_mappings>
      </server>
    </servers>"#
    )
}

/// A new .idea/workspace.xml holding only the server.
pub fn phpstorm_workspace(host: &str, id: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<project version=\"4\">\n  <component name=\"PhpServers\">\n{}\n  </component>\n</project>\n",
        phpstorm_server(host, id)
    )
}

/// The host name in a site address ("https://blog.ddev.site" to "blog.ddev.site").
pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    rest.split(['/', ':']).next().unwrap_or("").to_string()
}

#[cfg(test)]
mod phpstorm_tests {
    use super::*;

    #[test]
    fn phpstorm_file_has_mapping() {
        let x = phpstorm_workspace("blog.ddev.site", "abc");
        assert!(x.contains(r#"name="blog.ddev.site""#));
        assert!(x.contains("/var/www/html"));
        assert_eq!(host_of("https://blog.local:8443/x"), "blog.local");
    }
}

/// "YYYYMMDD-HHMM" (UTC) for file names.
pub fn date_stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}",
        rem / 3600,
        (rem % 3600) / 60
    )
}

#[cfg(test)]
mod stamp_tests {
    #[test]
    fn date_stamp_is_right() {
        assert_eq!(super::date_stamp(0), "19700101-0000");
        assert_eq!(super::date_stamp(1_798_065_000), "20261223-2230");
    }
}
