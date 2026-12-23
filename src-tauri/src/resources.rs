//! A basic resource panel: what Docker, each site and Portside itself are
//! using. Read only: Portside never prunes Docker images or volumes, which
//! other projects on this computer may share.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiskUse {
    /// Images, Containers, Local Volumes, Build Cache.
    pub kind: String,
    pub count: String,
    pub active: String,
    pub size: String,
    pub reclaimable: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SiteUse {
    pub name: String,
    pub running: bool,
    /// Memory of the site's containers, in bytes.
    pub memory_bytes: u64,
    /// CPU use of the site's containers, in percent of one core.
    pub cpu_percent: f64,
    pub snapshots_bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Resources {
    pub docker: Vec<DiskUse>,
    pub sites: Vec<SiteUse>,
    /// Portside's own data: settings, tools, and on Windows the built-in engine.
    pub app_bytes: u64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct RawDf {
    #[serde(rename = "Type")]
    kind: String,
    total_count: serde_json::Value,
    active: serde_json::Value,
    size: String,
    reclaimable: String,
}

fn as_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// `docker system df --format '{{json .}}'`: one JSON object per line.
pub fn parse_df(out: &str) -> Vec<DiskUse> {
    out.lines()
        .filter_map(|l| serde_json::from_str::<RawDf>(l.trim()).ok())
        .filter(|r| !r.kind.is_empty())
        .map(|r| DiskUse {
            kind: r.kind,
            count: as_text(&r.total_count),
            active: as_text(&r.active),
            size: r.size,
            reclaimable: r.reclaimable,
        })
        .collect()
}

/// "123.4MiB" or "1.2GB" to bytes.
pub fn parse_size(s: &str) -> Option<u64> {
    let s = s.trim();
    let split = s.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
    let (num, unit) = s.split_at(split);
    let n: f64 = num.parse().ok()?;
    let mult: f64 = match unit.trim() {
        "B" => 1.0,
        "kB" | "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        "KiB" => 1024.0,
        "MiB" => 1024.0 * 1024.0,
        "GiB" => 1024.0 * 1024.0 * 1024.0,
        "TiB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((n * mult) as u64)
}

/// The site a DDEV container (`ddev-<site>-<service>`) belongs to, from
/// the known site names (longest match wins, as names can contain dashes).
pub fn site_of<'a>(container: &str, sites: &'a [String]) -> Option<&'a String> {
    sites
        .iter()
        .filter(|s| container.starts_with(&format!("ddev-{s}-")))
        .max_by_key(|s| s.len())
}

/// Add `docker stats` lines (`name<TAB>cpu%<TAB>used / limit`) to `sites`.
pub fn add_stats(out: &str, sites: &mut [SiteUse]) {
    let names: Vec<String> = sites.iter().map(|s| s.name.clone()).collect();
    for line in out.lines() {
        let mut parts = line.split('\t');
        let (Some(name), Some(cpu), Some(mem)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let Some(site) = site_of(name.trim(), &names) else {
            continue;
        };
        if let Some(s) = sites.iter_mut().find(|s| &s.name == site) {
            s.cpu_percent += cpu
                .trim()
                .trim_end_matches('%')
                .parse::<f64>()
                .unwrap_or(0.0);
            s.memory_bytes += mem.split('/').next().and_then(parse_size).unwrap_or(0);
        }
    }
}

pub fn folder_size(path: &Path) -> u64 {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => std::fs::read_dir(path)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| folder_size(&e.path()))
                    .sum()
            })
            .unwrap_or(0),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

/// Run docker (inside the built-in engine when it's on), with a time limit.
pub async fn docker(args: &[&str]) -> Option<String> {
    if crate::wsl::active() {
        return crate::wsl::docker(args, 30)
            .await
            .filter(|o| o.success)
            .map(|o| o.stdout);
    }
    let bin = crate::paths::find_executable("docker")?;
    match tokio::time::timeout(Duration::from_secs(30), crate::process::capture(&bin, args)).await {
        Ok(Ok(o)) if o.success => Some(o.stdout),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_docker_disk_use() {
        let out = r#"{"Active":"3","Reclaimable":"1.2GB (40%)","Size":"3GB","TotalCount":"10","Type":"Images"}
{"Active":"0","Reclaimable":"0B","Size":"0B","TotalCount":"0","Type":"Build Cache"}
not json"#;
        let df = parse_df(out);
        assert_eq!(df.len(), 2);
        assert_eq!(df[0].kind, "Images");
        assert_eq!(df[0].count, "10");
        assert_eq!(df[0].reclaimable, "1.2GB (40%)");
    }

    #[test]
    fn sizes_and_sites() {
        assert_eq!(parse_size("1.5KiB"), Some(1536));
        assert_eq!(parse_size("2GB"), Some(2_000_000_000));
        assert_eq!(parse_size("0B"), Some(0));
        assert_eq!(parse_size("lots"), None);
        let sites = vec!["blog".to_string(), "blog-shop".to_string()];
        assert_eq!(
            site_of("ddev-blog-shop-web", &sites).map(String::as_str),
            Some("blog-shop")
        );
        assert_eq!(
            site_of("ddev-blog-db", &sites).map(String::as_str),
            Some("blog")
        );
        assert_eq!(site_of("ddev-router", &sites), None);
    }

    #[test]
    fn stats_add_up_per_site() {
        let mut sites = vec![SiteUse {
            name: "blog".into(),
            ..Default::default()
        }];
        add_stats(
            "ddev-blog-web\t1.50%\t100MiB / 7.6GiB\nddev-blog-db\t0.50%\t50MiB / 7.6GiB\nddev-router\t0.1%\t20MiB / 7.6GiB\n",
            &mut sites,
        );
        assert_eq!(sites[0].memory_bytes, 150 * 1024 * 1024);
        assert!((sites[0].cpu_percent - 2.0).abs() < 1e-9);
    }
}
