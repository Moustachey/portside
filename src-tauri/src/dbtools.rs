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

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub name: String,
    /// Seconds since 1970.
    pub created: u64,
    pub bytes: u64,
    pub note: String,
}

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

/// Change PHP version and web server, then restart if the site is running.
pub fn config_steps(dir: &Path, php: &str, webserver: &str, running: bool) -> Vec<Step> {
    let mut steps = vec![Step::new(&[
        "config",
        &format!("--php-version={php}"),
        &format!("--webserver-type={webserver}"),
    ])
    .in_dir(dir)];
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
    fn names_and_slugs() {
        assert_eq!(slug("  Before theme update! "), "before-theme-update");
        assert_eq!(slug("***"), "");
        assert!(valid_snapshot_name("blog_1766000000"));
        assert!(!valid_snapshot_name("../x"));
        assert!(!valid_snapshot_name("-x"));
        assert!(!valid_snapshot_name(""));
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
        assert_eq!(
            args(&config_steps(d, "8.3", "nginx-fpm", true)),
            vec![
                "config --php-version=8.3 --webserver-type=nginx-fpm",
                "restart"
            ]
        );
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
