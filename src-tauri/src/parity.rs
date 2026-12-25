//! Parity check: compare a local site with its server (PHP, database, web
//! server, PHP extensions) so "works here, breaks there" shows up early.
//! The server is only read: one SSH command that prints versions.

use serde::Serialize;

/// The SSH probe, run on the server. Sections are split by `=====`.
pub const PROBE: &str = "php -v 2>/dev/null | head -1; echo =====; (mariadb --version || mysql --version) 2>/dev/null | head -1; echo =====; php -m 2>/dev/null; echo =====; (nginx -v 2>&1; apache2 -v 2>/dev/null; httpd -v 2>/dev/null; lshttpd -v 2>/dev/null) | head -3";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Remote {
    /// "8.2"
    pub php: Option<String>,
    /// "mariadb:10.11"
    pub database: Option<String>,
    /// "nginx", "apache" or "litespeed"
    pub web: Option<String>,
    pub extensions: Vec<String>,
}

/// "8.2" from "PHP 8.2.15 (cli) ...".
fn php_version(line: &str) -> Option<String> {
    let v = line
        .trim()
        .strip_prefix("PHP ")?
        .split_whitespace()
        .next()?;
    let mut parts = v.split('.');
    let (a, b) = (parts.next()?, parts.next()?);
    (a.chars().all(|c| c.is_ascii_digit()) && b.chars().all(|c| c.is_ascii_digit()))
        .then(|| format!("{a}.{b}"))
}

/// "mariadb:10.11" or "mysql:8.0" from a `mysql --version` line.
pub fn db_version(line: &str) -> Option<String> {
    let l = line.to_lowercase();
    let maria = l.contains("mariadb");
    // The server version: after "distrib " (older clients), or after
    // "from " (MariaDB 11), else after "ver ".
    let after = ["distrib ", "from ", "ver "]
        .iter()
        .find_map(|k| l.split_once(k).map(|(_, r)| r))?;
    let v: String = after
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let mut parts = v.split('.');
    let (a, b) = (parts.next()?, parts.next()?);
    if a.is_empty() || b.is_empty() {
        return None;
    }
    // A MariaDB client says "Ver 15.1 Distrib 10.11.6-MariaDB": handled by
    // "distrib " first.
    Some(format!(
        "{}:{a}.{b}",
        if maria { "mariadb" } else { "mysql" }
    ))
}

fn web_server(text: &str) -> Option<String> {
    let l = text.to_lowercase();
    if l.contains("nginx") {
        Some("nginx".into())
    } else if l.contains("litespeed") {
        Some("litespeed".into())
    } else if l.contains("apache") {
        Some("apache".into())
    } else {
        None
    }
}

pub fn extensions(text: &str) -> Vec<String> {
    let mut v: Vec<String> = text
        .lines()
        .map(|l| l.trim().to_lowercase())
        .filter(|l| !l.is_empty() && !l.starts_with('['))
        .collect();
    v.sort();
    v.dedup();
    v
}

pub fn parse_remote(out: &str) -> Remote {
    let parts: Vec<&str> = out.split("=====").collect();
    let get = |i: usize| parts.get(i).copied().unwrap_or("");
    Remote {
        php: get(0).lines().find_map(php_version),
        database: get(1).lines().find_map(db_version),
        extensions: extensions(get(2)),
        web: web_server(get(3)),
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub what: String,
    pub local: String,
    pub live: String,
    pub same: bool,
    /// "php", "database" or "webserver", with `value` to set locally.
    pub fix: Option<String>,
    pub value: Option<String>,
    /// Plain words when they differ.
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Parity {
    pub rows: Vec<Row>,
    /// On the server, missing here.
    pub missing_here: Vec<String>,
    /// Here, missing on the server: code using them breaks on the server.
    pub missing_live: Vec<String>,
}

fn label_db(v: &str) -> String {
    match v.split_once(':') {
        Some(("mariadb", ver)) => format!("MariaDB {ver}"),
        Some(("mysql", ver)) => format!("MySQL {ver}"),
        Some(("postgres", ver)) => format!("PostgreSQL {ver}"),
        _ => v.to_string(),
    }
}

/// Extensions DDEV's image has that hosts often leave out on purpose,
/// and that don't matter for whether code runs.
const DEV_ONLY: &[&str] = &[
    "xdebug",
    "xhprof",
    "blackfire",
    "pcov",
    "ldap",
    "apcu",
    "uploadprogress",
];

pub fn compare(
    local_php: &str,
    local_db: &str,
    local_web: &str,
    local_ext: &[String],
    remote: &Remote,
    php_choices: &[&str],
    db_choices: &[&str],
) -> Parity {
    let mut rows = Vec::new();
    let unknown = "Couldn't tell".to_string();

    let live_php = remote.php.clone();
    let php_same = live_php.as_deref() == Some(local_php);
    rows.push(Row {
        what: "PHP".into(),
        local: local_php.into(),
        live: live_php.clone().unwrap_or_else(|| unknown.clone()),
        same: php_same || live_php.is_none(),
        fix: live_php
            .as_deref()
            .filter(|v| !php_same && php_choices.contains(v))
            .map(|_| "php".into()),
        value: live_php.clone().filter(|_| !php_same),
        note: match &live_php {
            Some(v) if !php_same => format!("Code that works on PHP {local_php} may not on {v}."),
            _ => String::new(),
        },
    });

    let live_db = remote.database.clone();
    let db_same = live_db.as_deref() == Some(local_db);
    rows.push(Row {
        what: "Database".into(),
        local: label_db(local_db),
        live: live_db.as_deref().map(label_db).unwrap_or_else(|| unknown.clone()),
        same: db_same || live_db.is_none(),
        fix: live_db
            .as_deref()
            .filter(|v| !db_same && db_choices.contains(v))
            .map(|_| "database".into()),
        value: live_db.clone().filter(|_| !db_same),
        note: if !db_same && live_db.is_some() {
            "A database copied between different versions can fail to import, or sort text differently.".into()
        } else {
            String::new()
        },
    });

    let local_kind = if local_web.starts_with("apache") {
        "apache"
    } else {
        "nginx"
    };
    let live_web = remote.web.clone();
    // LiteSpeed reads .htaccess files like Apache does.
    let live_kind = live_web
        .as_deref()
        .map(|w| if w == "litespeed" { "apache" } else { w });
    let web_same = live_kind == Some(local_kind);
    rows.push(Row {
        what: "Web server".into(),
        local: if local_kind == "apache" {
            "Apache".into()
        } else {
            "nginx".into()
        },
        live: match live_web.as_deref() {
            Some("nginx") => "nginx".into(),
            Some("apache") => "Apache".into(),
            Some("litespeed") => "LiteSpeed (works like Apache)".into(),
            _ => unknown,
        },
        same: web_same || live_web.is_none(),
        fix: live_kind.filter(|_| !web_same).map(|_| "webserver".into()),
        value: live_kind.filter(|_| !web_same).map(|k| format!("{k}-fpm")),
        note: if !web_same && live_web.is_some() {
            "Rewrite rules (.htaccess) only work on Apache and LiteSpeed.".into()
        } else {
            String::new()
        },
    });

    let (missing_here, missing_live) = if remote.extensions.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        let here: std::collections::BTreeSet<&String> = local_ext.iter().collect();
        let live: std::collections::BTreeSet<&String> = remote.extensions.iter().collect();
        (
            live.difference(&here).map(|s| s.to_string()).collect(),
            here.difference(&live)
                .filter(|s| !DEV_ONLY.contains(&s.as_str()))
                .map(|s| s.to_string())
                .collect(),
        )
    };
    Parity {
        rows,
        missing_here,
        missing_live,
    }
}

/// A Markdown section with a table of `columns` (field, label) from rows.
pub fn markdown_table(
    title: &str,
    columns: &[(String, String)],
    rows: &[serde_json::Value],
) -> String {
    let cell = |v: Option<&serde_json::Value>| -> String {
        let t = match v {
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(serde_json::Value::Null) | None => String::new(),
            Some(other) => other.to_string(),
        };
        t.replace('|', "\\|").replace(['\n', '\r'], " ")
    };
    let mut md = format!("\n## {title}\n\n");
    if rows.is_empty() {
        md.push_str("None.\n");
        return md;
    }
    md.push_str(&format!(
        "| {} |\n",
        columns
            .iter()
            .map(|c| c.1.as_str())
            .collect::<Vec<_>>()
            .join(" | ")
    ));
    md.push_str(&format!("|{}\n", " --- |".repeat(columns.len())));
    for r in rows.iter().take(300) {
        md.push_str(&format!(
            "| {} |\n",
            columns
                .iter()
                .map(|(f, _)| cell(r.get(f)))
                .collect::<Vec<_>>()
                .join(" | ")
        ));
    }
    md
}

#[cfg(test)]
mod tests {
    #[test]
    fn markdown_tables() {
        let rows = vec![serde_json::json!({"name": "a|b", "version": "1.0", "extra": 1})];
        let t = super::markdown_table(
            "Plugins",
            &[
                ("name".into(), "Name".into()),
                ("version".into(), "Version".into()),
            ],
            &rows,
        );
        assert!(t.contains("| Name | Version |"));
        assert!(t.contains("| a\\|b | 1.0 |"));
        assert!(super::markdown_table("X", &[], &[]).contains("None."));
    }

    use super::*;

    #[test]
    fn reads_server_versions() {
        let out = "PHP 8.2.15 (cli) (built: Jan 20 2024)\n=====\nmysql  Ver 15.1 Distrib 10.11.6-MariaDB, for debian-linux-gnu\n=====\n[PHP Modules]\nCore\nmbstring\nimagick\n\n[Zend Modules]\nZend OPcache\n=====\nServer version: Apache/2.4.58 (Ubuntu)\n";
        let r = parse_remote(out);
        assert_eq!(r.php.as_deref(), Some("8.2"));
        assert_eq!(r.database.as_deref(), Some("mariadb:10.11"));
        assert_eq!(r.web.as_deref(), Some("apache"));
        assert!(r.extensions.contains(&"imagick".to_string()));
        assert!(!r.extensions.iter().any(|e| e.starts_with('[')));
    }

    #[test]
    fn reads_database_lines() {
        assert_eq!(
            db_version("mysql  Ver 8.0.36-0ubuntu0.22.04.1 for Linux on x86_64").as_deref(),
            Some("mysql:8.0")
        );
        assert_eq!(
            db_version("mariadb from 11.4.2-MariaDB, client 15.2 for Linux").as_deref(),
            Some("mariadb:11.4")
        );
        assert_eq!(db_version("nothing here"), None);
    }

    #[test]
    fn compares_and_offers_fixes() {
        let remote = Remote {
            php: Some("8.1".into()),
            database: Some("mysql:8.0".into()),
            web: Some("litespeed".into()),
            extensions: vec!["core".into(), "imagick".into()],
        };
        let p = compare(
            "8.3",
            "mariadb:10.11",
            "nginx-fpm",
            &["core".into(), "xdebug".into(), "intl".into()],
            &remote,
            &["8.1", "8.3"],
            &["mariadb:10.11", "mysql:8.0"],
        );
        assert_eq!(p.rows[0].fix.as_deref(), Some("php"));
        assert_eq!(p.rows[0].value.as_deref(), Some("8.1"));
        assert_eq!(p.rows[1].value.as_deref(), Some("mysql:8.0"));
        assert_eq!(p.rows[2].value.as_deref(), Some("apache-fpm"));
        assert_eq!(p.missing_here, vec!["imagick"]);
        assert_eq!(p.missing_live, vec!["intl"]);
        let same = compare(
            "8.1",
            "mysql:8.0",
            "apache-fpm",
            &[],
            &remote,
            &["8.1"],
            &["mysql:8.0"],
        );
        assert!(same.rows.iter().all(|r| r.same && r.fix.is_none()));
    }

    #[test]
    fn unknown_values_are_not_flagged() {
        let p = compare(
            "8.3",
            "mariadb:10.11",
            "nginx-fpm",
            &[],
            &Remote::default(),
            &[],
            &[],
        );
        assert!(p.rows.iter().all(|r| r.same && r.fix.is_none()));
        assert_eq!(p.rows[0].live, "Couldn't tell");
    }
}
