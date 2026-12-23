//! DDEV add-ons (extra services such as Redis or Solr) and DDEV's own
//! global settings, read from DDEV's JSON and text output.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AddOn {
    /// What `ddev add-on remove` takes (installed) or a short name.
    pub name: String,
    /// owner/repo, what `ddev add-on get` takes.
    pub repo: String,
    pub description: String,
    pub version: String,
    pub official: bool,
    pub stars: u64,
}

fn s(v: &serde_json::Value, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|k| {
            v.as_object()?
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(k))
                .and_then(|(_, x)| match x {
                    serde_json::Value::String(t) => Some(t.clone()),
                    serde_json::Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
        })
        .filter(|t| !t.is_empty())
        .unwrap_or_default()
}

/// The `raw` value from DDEV's JSON log lines.
fn raw(output: &str) -> Option<serde_json::Value> {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(output.trim()) {
        if let Some(r) = v.get("raw") {
            return Some(r.clone());
        }
    }
    output
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('{'))
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find_map(|v| v.get("raw").cloned())
}

/// `owner/repo` from a repository field or a GitHub address.
pub fn repo_of(text: &str) -> String {
    let t = text
        .trim()
        .trim_start_matches("https://github.com/")
        .trim_end_matches(".git")
        .trim_matches('/');
    let parts: Vec<&str> = t.split('/').collect();
    if parts.len() >= 2 {
        format!("{}/{}", parts[0], parts[1])
    } else {
        String::new()
    }
}

/// `ddev add-on list -j` and `ddev add-on list --installed -j`.
pub fn parse_list(output: &str) -> Vec<AddOn> {
    let Some(serde_json::Value::Array(items)) = raw(output) else {
        return Vec::new();
    };
    let mut out: Vec<AddOn> = items
        .iter()
        .map(|v| {
            let repo = repo_of(&s(
                v,
                &["full_name", "Repository", "repo", "html_url", "github_url"],
            ));
            let name = {
                let n = s(v, &["Name", "addon_name", "name", "title"]);
                if n.is_empty() {
                    repo.rsplit('/').next().unwrap_or_default().to_string()
                } else {
                    n.rsplit('/').next().unwrap_or(&n).to_string()
                }
            };
            let owner = repo.split('/').next().unwrap_or_default();
            let kind = s(v, &["type"]);
            AddOn {
                official: owner.eq_ignore_ascii_case("ddev")
                    || kind.eq_ignore_ascii_case("official"),
                stars: s(v, &["stargazers_count", "stars"]).parse().unwrap_or(0),
                version: s(v, &["Version", "version", "tag_name"]),
                description: s(v, &["description", "Description"]),
                name,
                repo,
            }
        })
        .filter(|a| !a.name.is_empty())
        .collect();
    out.sort_by(|a, b| {
        b.official
            .cmp(&a.official)
            .then(b.stars.cmp(&a.stars))
            .then(a.name.cmp(&b.name))
    });
    out
}

/// owner/repo with GitHub's allowed characters only.
pub fn valid_repo(repo: &str) -> bool {
    let ok = |p: &str| {
        (1..=100).contains(&p.len())
            && !p.starts_with('.')
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    matches!(repo.split_once('/'), Some((o, r)) if ok(o) && ok(r) && !r.contains('/'))
}

/// An installed add-on's name, as `ddev add-on remove` takes it.
pub fn valid_name(name: &str) -> bool {
    (1..=100).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// DDEV's global settings that Portside shows.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct GlobalSettings {
    pub router_http_port: String,
    pub router_https_port: String,
    /// "mutagen" or "none" (macOS and Windows speed-up for file sync).
    pub performance_mode: String,
    /// Send anonymous usage data to DDEV.
    pub instrumentation: bool,
}

/// `ddev config global` with no flags prints `key=value` lines.
pub fn parse_global(output: &str) -> GlobalSettings {
    let get = |key: &str| {
        output
            .lines()
            .filter_map(|l| l.trim().split_once('='))
            .find(|(k, _)| k.trim() == key)
            .map(|(_, v)| v.trim().to_string())
            .unwrap_or_default()
    };
    let or = |v: String, d: &str| if v.is_empty() { d.to_string() } else { v };
    GlobalSettings {
        router_http_port: or(get("router-http-port"), "80"),
        router_https_port: or(get("router-https-port"), "443"),
        performance_mode: or(get("performance-mode"), "none"),
        instrumentation: get("instrumentation-opt-in") == "true",
    }
}

pub fn valid_port(p: &str) -> bool {
    p.parse::<u16>().is_ok_and(|n| n > 0)
}

/// `ddev config global` flags for what changed.
pub fn global_args(now: &GlobalSettings, next: &GlobalSettings) -> Vec<String> {
    let mut args = Vec::new();
    if next.router_http_port != now.router_http_port {
        args.push(format!("--router-http-port={}", next.router_http_port));
    }
    if next.router_https_port != now.router_https_port {
        args.push(format!("--router-https-port={}", next.router_https_port));
    }
    if next.performance_mode != now.performance_mode {
        args.push(format!("--performance-mode={}", next.performance_mode));
    }
    if next.instrumentation != now.instrumentation {
        args.push(format!("--instrumentation-opt-in={}", next.instrumentation));
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_registry_and_installed_lists() {
        let reg = r#"{"level":"info","raw":[{"full_name":"someone/ddev-thing","description":"A thing","stargazers_count":3},
            {"full_name":"ddev/ddev-redis","description":"Redis","stargazers_count":90,"html_url":"https://github.com/ddev/ddev-redis"}]}"#;
        let list = parse_list(reg);
        assert_eq!(list[0].repo, "ddev/ddev-redis");
        assert!(list[0].official);
        assert_eq!(list[0].name, "ddev-redis");
        assert!(!list[1].official);
        let installed =
            r#"{"raw":[{"Name":"redis","Repository":"ddev/ddev-redis","Version":"v2.1.0"}]}"#;
        let i = parse_list(installed);
        assert_eq!(i[0].name, "redis");
        assert_eq!(i[0].version, "v2.1.0");
        assert!(parse_list("nothing").is_empty());
        assert_eq!(
            repo_of("https://github.com/ddev/ddev-solr.git"),
            "ddev/ddev-solr"
        );
        assert!(valid_repo("ddev/ddev-redis"));
        assert!(!valid_repo("ddev/ddev-redis;rm"));
        assert!(!valid_repo("../x"));
    }

    #[test]
    fn global_settings_round_trip() {
        let out = "Global configuration:\ninstrumentation-opt-in=false\nrouter-http-port=8080\nperformance-mode=mutagen\n";
        let now = parse_global(out);
        assert_eq!(now.router_http_port, "8080");
        assert_eq!(now.router_https_port, "443");
        assert_eq!(now.performance_mode, "mutagen");
        let next = GlobalSettings {
            router_https_port: "8443".into(),
            ..now.clone()
        };
        assert_eq!(global_args(&now, &next), vec!["--router-https-port=8443"]);
        assert!(valid_port("8443"));
        assert!(!valid_port("0"));
        assert!(!valid_port("99999"));
    }
}
