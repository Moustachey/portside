//! "Where's my stuff?": where a site's files, database, settings,
//! snapshots and mail live, in plain words.

use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SiteDetails {
    pub name: String,
    /// The site's folder (its files).
    pub folder: String,
    /// The folder the web server serves, inside `folder` ("" = the folder itself).
    pub docroot: String,
    /// The site's DDEV settings file.
    pub config_file: String,
    pub php_version: String,
    pub webserver: String,
    /// For example "MariaDB 10.11"; empty when the site has no database.
    pub database: String,
    /// The Docker volume holding the database, when Portside could tell.
    pub database_volume: String,
    pub snapshots_folder: String,
    /// Snapshot names, newest first.
    pub snapshots: Vec<String>,
    pub snapshots_bytes: u64,
    pub urls: Vec<String>,
    pub mail_url: String,
    /// For database apps on this computer: host 127.0.0.1 and this port
    /// (empty while the site is stopped).
    pub db_port: String,
    pub db_user: String,
    pub db_password: String,
    pub db_name: String,
}

fn text(v: &serde_json::Value, key: &str) -> String {
    match v.get(key) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn db_label(kind: &str) -> &str {
    match kind {
        "mariadb" => "MariaDB",
        "mysql" => "MySQL",
        "postgres" => "PostgreSQL",
        other => other,
    }
}

/// Read `ddev describe -j` output (log lines, one holding `raw`).
pub fn parse_describe(output: &str) -> Option<SiteDetails> {
    let raw = output
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('{'))
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find_map(|v| v.get("raw").cloned())?;
    let db = raw.get("dbinfo").cloned().unwrap_or_default();
    let db_type = [text(&db, "database_type"), text(&raw, "database_type")]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let db_version = [
        text(&db, "database_version"),
        text(&raw, "database_version"),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or_default();
    let database = if db_type.is_empty() {
        String::new()
    } else {
        format!("{} {db_version}", db_label(&db_type))
            .trim()
            .to_string()
    };
    let urls = raw
        .get("urls")
        .and_then(|u| u.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    Some(SiteDetails {
        name: text(&raw, "name"),
        folder: text(&raw, "approot"),
        docroot: text(&raw, "docroot"),
        php_version: text(&raw, "php_version"),
        webserver: text(&raw, "webserver_type"),
        database,
        db_port: text(&db, "published_port"),
        db_user: text(&db, "username"),
        db_password: text(&db, "password"),
        db_name: text(&db, "dbname"),
        urls,
        mail_url: [text(&raw, "mailpit_https_url"), text(&raw, "mailpit_url")]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or_default(),
        ..Default::default()
    })
}

fn size_of(path: &Path) -> u64 {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => std::fs::read_dir(path)
            .map(|rd| rd.filter_map(|e| e.ok()).map(|e| size_of(&e.path())).sum())
            .unwrap_or(0),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

/// Snapshot names in a site's `.ddev/db_snapshots`, newest first, and
/// their total size. DDEV adds the database type to each name
/// (`name-mariadb_10.11.gz`); that part is dropped.
pub fn snapshots(folder: &Path) -> (Vec<String>, u64) {
    let dir = folder.join(".ddev").join("db_snapshots");
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return (Vec::new(), 0);
    };
    let mut items: Vec<(std::time::SystemTime, String, u64)> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if name.starts_with('.') {
                return None;
            }
            let modified = e.metadata().and_then(|m| m.modified()).ok()?;
            Some((modified, snapshot_name(&name), size_of(&e.path())))
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.0));
    let total = items.iter().map(|i| i.2).sum();
    (items.into_iter().map(|i| i.1).collect(), total)
}

pub fn snapshot_name(file: &str) -> String {
    for db in ["-mariadb_", "-mysql_", "-postgres_"] {
        if let Some(i) = file.rfind(db) {
            return file[..i].to_string();
        }
    }
    file.trim_end_matches(".gz")
        .trim_end_matches(".zst")
        .to_string()
}

/// Fill in what comes from the site's folder.
pub fn add_local(d: &mut SiteDetails, folder: &Path) {
    d.config_file = folder
        .join(".ddev")
        .join("config.yaml")
        .display()
        .to_string();
    d.snapshots_folder = folder
        .join(".ddev")
        .join("db_snapshots")
        .display()
        .to_string();
    let (names, bytes) = snapshots(folder);
    d.snapshots = names;
    d.snapshots_bytes = bytes;
}

/// The database volume DDEV made for `name`, from `docker volume ls -q`.
pub fn pick_volume(volumes: &str, name: &str) -> Option<String> {
    volumes
        .lines()
        .map(str::trim)
        .find(|v| {
            v.strip_prefix(name)
                .and_then(|r| r.strip_prefix('-'))
                .is_some_and(|r| ["mariadb", "mysql", "postgres"].contains(&r))
        })
        .map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_describe_output() {
        let out = r#"{"level":"info","msg":"x"}
{"level":"info","msg":"","raw":{"name":"blog","approot":"/sites/blog","docroot":"web","php_version":"8.3","webserver_type":"nginx-fpm","dbinfo":{"database_type":"mariadb","database_version":"10.11","published_port":32768,"username":"db","password":"db","dbname":"db"},"urls":["https://blog.ddev.site"],"mailpit_https_url":"https://blog.ddev.site:8026"}}"#;
        let d = parse_describe(out).unwrap();
        assert_eq!(d.name, "blog");
        assert_eq!(d.docroot, "web");
        assert_eq!(d.database, "MariaDB 10.11");
        assert_eq!(d.db_port, "32768");
        assert_eq!(d.db_user, "db");
        assert_eq!(d.urls, vec!["https://blog.ddev.site"]);
        assert_eq!(d.mail_url, "https://blog.ddev.site:8026");
        assert!(parse_describe("not json").is_none());
    }

    #[test]
    fn snapshot_and_volume_names() {
        assert_eq!(
            snapshot_name("blog-before-rename-1-mariadb_10.11.gz"),
            "blog-before-rename-1"
        );
        assert_eq!(snapshot_name("plain.gz"), "plain");
        assert_eq!(
            pick_volume("blog-mariadb\nblog-web-cache\nblogger-mariadb\n", "blog").as_deref(),
            Some("blog-mariadb")
        );
        assert_eq!(pick_volume("other-mariadb\n", "blog"), None);
    }

    #[test]
    fn snapshots_are_listed_newest_first() {
        let root = std::env::temp_dir().join(format!("ps-snaps-{}", std::process::id()));
        let dir = root.join(".ddev").join("db_snapshots");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("old-mariadb_10.11.gz"), "12345").unwrap();
        std::fs::write(dir.join("new-mariadb_10.11.gz"), "123").unwrap();
        let earlier = std::time::SystemTime::now() - std::time::Duration::from_secs(100);
        std::fs::File::options()
            .write(true)
            .open(dir.join("old-mariadb_10.11.gz"))
            .unwrap()
            .set_modified(earlier)
            .unwrap();
        let (names, bytes) = snapshots(&root);
        assert_eq!(names, vec!["new", "old"]);
        assert_eq!(bytes, 8);
        std::fs::remove_dir_all(&root).ok();
    }
}
