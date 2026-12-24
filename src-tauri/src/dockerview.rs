//! The optional Docker page: every container and volume in the engine
//! Portside uses, which site each belongs to, and a few safe actions.
//! Nothing here prunes: each change is one item the person picked.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    /// running, exited, created, paused, restarting, dead
    pub state: String,
    /// Docker's own words, e.g. "Up 2 hours".
    pub status: String,
    pub ports: String,
    pub volumes: Vec<String>,
    /// The DDEV site it belongs to, if any.
    pub site: Option<String>,
    /// Made by DDEV (a site's or DDEV's shared parts).
    pub ddev: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Volume {
    pub name: String,
    pub driver: String,
    /// Containers using it now (running or stopped).
    pub used_by: Vec<String>,
    pub site: Option<String>,
    pub ddev: bool,
    /// Plain words on what it holds, when Portside can tell.
    pub holds: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub available: bool,
    pub containers: Vec<Container>,
    pub volumes: Vec<Volume>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PsLine {
    #[serde(rename = "ID")]
    id: String,
    names: String,
    image: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    labels: String,
    #[serde(default)]
    ports: String,
    #[serde(default)]
    mounts: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct VolumeLine {
    name: String,
    #[serde(default)]
    driver: String,
    #[serde(default)]
    labels: String,
}

fn labels(text: &str) -> BTreeMap<String, String> {
    text.split(',')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

/// The site a volume name belongs to: the longest site name it starts
/// with, followed by "-" or "_" (DDEV's own naming).
fn site_for_volume(name: &str, sites: &[String]) -> Option<String> {
    sites
        .iter()
        .filter(|s| {
            let n = name.strip_prefix("ddev-").unwrap_or(name);
            n == s.as_str() || n.starts_with(&format!("{s}-")) || n.starts_with(&format!("{s}_"))
        })
        .max_by_key(|s| s.len())
        .cloned()
}

fn holds(name: &str, site: Option<&str>) -> String {
    let n = name.to_lowercase();
    if n == "ddev-global-cache" {
        "DDEV's shared download cache (used by every site)".into()
    } else if n.contains("mariadb") || n.contains("mysql") || n.contains("postgres") {
        match site {
            Some(s) => format!("{s}'s database"),
            None => "A database".into(),
        }
    } else if n.contains("mutagen") {
        "A copy of the site's files for faster syncing".into()
    } else if n.contains("snapshots") {
        "Database snapshots".into()
    } else if n.ends_with("ddev-config") || n.contains("ddev-ssh-agent") {
        "DDEV's own settings".into()
    } else {
        String::new()
    }
}

/// Build the overview from `docker ps -a` and `docker volume ls` JSON lines.
pub fn parse(ps: &str, vols: &str, sites: &[String]) -> Overview {
    let containers: Vec<Container> = ps
        .lines()
        .filter_map(|l| serde_json::from_str::<PsLine>(l.trim()).ok())
        .map(|p| {
            let lab = labels(&p.labels);
            let ddev =
                lab.keys().any(|k| k.starts_with("com.ddev.")) || p.names.starts_with("ddev-");
            let site = lab
                .get("com.ddev.site-name")
                .filter(|s| !s.is_empty())
                .cloned();
            Container {
                id: p.id.chars().take(12).collect(),
                name: p.names,
                image: p.image,
                state: p.state,
                status: p.status,
                ports: p.ports,
                volumes: p
                    .mounts
                    .split(',')
                    .map(str::trim)
                    .filter(|m| !m.is_empty() && !m.starts_with('/'))
                    .map(String::from)
                    .collect(),
                site,
                ddev,
            }
        })
        .collect();
    let volumes = vols
        .lines()
        .filter_map(|l| serde_json::from_str::<VolumeLine>(l.trim()).ok())
        .map(|v| {
            let lab = labels(&v.labels);
            let used_by: Vec<String> = containers
                .iter()
                .filter(|c| c.volumes.iter().any(|m| m == &v.name))
                .map(|c| c.name.clone())
                .collect();
            let site = lab
                .get("com.ddev.site-name")
                .filter(|s| !s.is_empty())
                .cloned()
                .or_else(|| site_for_volume(&v.name, sites))
                .or_else(|| {
                    containers
                        .iter()
                        .filter(|c| used_by.contains(&c.name))
                        .find_map(|c| c.site.clone())
                });
            let ddev = site.is_some()
                || v.name.starts_with("ddev-")
                || lab.keys().any(|k| k.starts_with("com.ddev."));
            Volume {
                holds: holds(&v.name, site.as_deref()),
                name: v.name,
                driver: v.driver,
                used_by,
                site,
                ddev,
            }
        })
        .collect();
    Overview {
        available: true,
        containers,
        volumes,
    }
}

pub async fn overview(sites: &[String]) -> Overview {
    let Some(ps) =
        crate::resources::docker(&["ps", "-a", "--no-trunc", "--format", "{{json .}}"]).await
    else {
        return Overview::default();
    };
    let vols = crate::resources::docker(&["volume", "ls", "--format", "{{json .}}"])
        .await
        .unwrap_or_default();
    parse(&ps, &vols, sites)
}

fn plain_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.starts_with('-')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// Check a container change: only containers DDEV doesn't manage (DDEV's
/// own are changed from the Sites page so DDEV stays in step).
pub fn check_container(c: &Container, action: &str, sandbox: bool) -> AppResult<()> {
    if c.ddev {
        return Err(AppError::InvalidSettings(
            "DDEV manages this container. Start, stop or remove its site on the Sites page instead, so DDEV stays in step."
                .into(),
        ));
    }
    if sandbox {
        return Err(AppError::InvalidSettings(
            "In the dev sandbox, Portside doesn't change containers it didn't make.".into(),
        ));
    }
    match action {
        "start" | "stop" => Ok(()),
        "remove" if c.state != "running" => Ok(()),
        "remove" => Err(AppError::InvalidSettings(
            "Stop the container before removing it.".into(),
        )),
        _ => Err(AppError::InvalidSettings("Portside can't do that.".into())),
    }
}

/// Check a volume removal: never one in use, never one of a site DDEV
/// still has, never DDEV's shared cache.
pub fn check_volume(
    v: &Volume,
    sites: &BTreeSet<String>,
    portside_sites: &BTreeSet<String>,
    sandbox: bool,
) -> AppResult<()> {
    if !plain_name(&v.name) {
        return Err(AppError::InvalidSettings(
            "Portside can't remove that volume.".into(),
        ));
    }
    if !v.used_by.is_empty() {
        return Err(AppError::InvalidSettings(format!(
            "{} uses this volume. Remove that first.",
            v.used_by.join(", ")
        )));
    }
    if v.name == "ddev-global-cache" {
        return Err(AppError::InvalidSettings(
            "Every DDEV site uses this cache, so Portside keeps it.".into(),
        ));
    }
    if let Some(site) = &v.site {
        if sites.contains(site) {
            return Err(AppError::InvalidSettings(format!(
                "This belongs to {site}, which is still a site. Remove the site instead if you want this gone."
            )));
        }
    }
    if sandbox && !v.site.as_ref().is_some_and(|s| portside_sites.contains(s)) {
        return Err(AppError::InvalidSettings(
            "In the dev sandbox, Portside only removes volumes of sites it made.".into(),
        ));
    }
    Ok(())
}

pub async fn container_action(id: &str, action: &str) -> AppResult<()> {
    if !id.chars().all(|c| c.is_ascii_hexdigit()) || id.is_empty() {
        return Err(AppError::InvalidSettings(
            "Portside can't find that container.".into(),
        ));
    }
    let args: Vec<&str> = match action {
        "start" => vec!["start", id],
        "stop" => vec!["stop", id],
        "remove" => vec!["rm", id],
        _ => return Err(AppError::InvalidSettings("Portside can't do that.".into())),
    };
    log::info!("docker {}", args.join(" "));
    crate::resources::docker(&args)
        .await
        .map(|_| ())
        .ok_or_else(|| {
            AppError::InvalidSettings("Docker couldn't do that. Refresh and try again.".into())
        })
}

pub async fn remove_volume(name: &str) -> AppResult<()> {
    log::info!("docker volume rm {name}");
    crate::resources::docker(&["volume", "rm", name])
        .await
        .map(|_| ())
        .ok_or_else(|| {
            AppError::InvalidSettings(
                "Docker couldn't remove that volume. It may be in use again: refresh and try again.".into(),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PS: &str = r#"{"ID":"aaaaaaaaaaaaaaaa","Names":"ddev-blog-web","Image":"ddev/ddev-webserver","State":"running","Status":"Up 2 hours","Labels":"com.ddev.site-name=blog,com.ddev.platform=ddev","Ports":"80/tcp","Mounts":"ddev-global-cache,/Users/me/Sites/blog"}
{"ID":"bbbbbbbbbbbbbbbb","Names":"ddev-blog-db","Image":"ddev/ddev-dbserver","State":"running","Status":"Up","Labels":"com.ddev.site-name=blog","Ports":"","Mounts":"blog-mariadb"}
{"ID":"cccccccccccccccc","Names":"redis","Image":"redis:7","State":"exited","Status":"Exited (0)","Labels":"","Ports":"","Mounts":""}"#;
    const VOLS: &str = r#"{"Name":"blog-mariadb","Driver":"local","Labels":""}
{"Name":"oldshop-mariadb","Driver":"local","Labels":"com.ddev.site-name=oldshop"}
{"Name":"ddev-global-cache","Driver":"local","Labels":""}
{"Name":"random","Driver":"local","Labels":""}"#;

    fn ov() -> Overview {
        parse(PS, VOLS, &["blog".into(), "blog-shop".into()])
    }

    #[test]
    fn links_containers_and_volumes_to_sites() {
        let o = ov();
        assert_eq!(o.containers[0].site.as_deref(), Some("blog"));
        assert!(o.containers[0].ddev && !o.containers[2].ddev);
        assert_eq!(o.containers[0].volumes, vec!["ddev-global-cache"]);
        let db = &o.volumes[0];
        assert_eq!(db.site.as_deref(), Some("blog"));
        assert_eq!(db.used_by, vec!["ddev-blog-db"]);
        assert_eq!(db.holds, "blog's database");
        assert_eq!(o.volumes[1].site.as_deref(), Some("oldshop"));
        assert_eq!(o.volumes[3].site, None);
        assert_eq!(
            site_for_volume("blog-shop-mariadb", &["blog".into(), "blog-shop".into()]).as_deref(),
            Some("blog-shop")
        );
    }

    #[test]
    fn only_safe_changes_are_allowed() {
        let o = ov();
        let sites: BTreeSet<String> = ["blog".to_string()].into();
        let none = BTreeSet::new();
        assert!(check_container(&o.containers[0], "stop", false).is_err());
        assert!(check_container(&o.containers[2], "remove", false).is_ok());
        assert!(check_container(&o.containers[2], "remove", true).is_err());
        // In use, still a site, shared cache: kept.
        assert!(check_volume(&o.volumes[0], &sites, &none, false).is_err());
        assert!(check_volume(&o.volumes[2], &sites, &none, false).is_err());
        // A removed site's database volume: allowed outside the sandbox.
        assert!(check_volume(&o.volumes[1], &sites, &none, false).is_ok());
        assert!(check_volume(&o.volumes[1], &sites, &none, true).is_err());
        let mine: BTreeSet<String> = ["oldshop".to_string()].into();
        assert!(check_volume(&o.volumes[1], &sites, &mine, true).is_ok());
    }
}
