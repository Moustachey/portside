//! Development sandbox and diagnostics.
//!
//! **Sandbox:** DDEV keeps one global settings folder (normally `~/.ddev`)
//! with its list of projects and global config. When the sandbox is on,
//! Portside points DDEV at its own folder instead (via
//! `DDEV_XDG_CONFIG_HOME`, DDEV 1.25.3 and later). Portside's test sites,
//! global config changes and "stop all" then never touch the developer's
//! own DDEV projects. It's on by default in development builds and can be
//! forced with `PORTSIDE_SANDBOX=1` or `0`.
//!
//! **Diagnostics:** a plain-text report (versions, health, settings, recent
//! log lines) the person can copy and send for help.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The DDEV global folder used while the sandbox is on.
static SANDBOX_HOME: OnceLock<PathBuf> = OnceLock::new();

/// DDEV adds `/ddev` to this variable to find its global folder.
pub const ENV_DDEV_HOME: &str = "DDEV_XDG_CONFIG_HOME";

/// Lowest DDEV version that reads `DDEV_XDG_CONFIG_HOME`.
pub const MIN_SANDBOX_DDEV: (u32, u32, u32) = (1, 25, 3);

/// Should the sandbox be on? Order: environment variable, then the saved
/// setting, then on for development builds only.
pub fn sandbox_wanted(setting: Option<bool>) -> bool {
    match std::env::var("PORTSIDE_SANDBOX").ok().as_deref() {
        Some("1") | Some("true") => return true,
        Some("0") | Some("false") => return false,
        _ => {}
    }
    setting.unwrap_or(cfg!(debug_assertions))
}

/// Turn the sandbox on for this run (set once at startup).
pub fn enable_sandbox(dir: PathBuf) {
    let _ = std::fs::create_dir_all(dir.join("ddev"));
    let _ = SANDBOX_HOME.set(dir);
}

pub fn sandbox_home() -> Option<&'static Path> {
    SANDBOX_HOME.get().map(PathBuf::as_path)
}

/// The folder DDEV should report as its global folder in the sandbox.
pub fn sandbox_ddev_dir() -> Option<PathBuf> {
    let home = sandbox_home()?;
    if crate::wsl::active() {
        // Built-in engine: DDEV's sandbox lives inside Portside's WSL system.
        return Some(crate::wsl::unc(crate::wsl::SANDBOX).join("ddev"));
    }
    Some(home.join("ddev"))
}

/// Parse "v1.25.6" (or "1.25.6-alpha") into numbers.
pub fn parse_version(v: &str) -> Option<(u32, u32, u32)> {
    let v = v.trim().trim_start_matches('v');
    let core = v.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u32>().ok());
    Some((
        parts.next()??,
        parts.next()??,
        parts.next().flatten().unwrap_or(0),
    ))
}

pub fn supports_sandbox(ddev_version: &str) -> bool {
    parse_version(ddev_version).is_some_and(|v| v >= MIN_SANDBOX_DDEV)
}

/// Does DDEV's reported global folder match the sandbox folder? Paths are
/// compared loosely: DDEV may print `~` for the home folder.
pub fn same_dir(reported: &str, expected: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_lowercase()
    };
    norm(&ddev_dir_path(reported)) == norm(expected)
}

/// A folder as DDEV reports it, as a real path: expands `~`, and turns
/// "/c/Users/..." (how DDEV can write Windows paths) into "C:/Users/...".
pub fn ddev_dir_path(reported: &str) -> PathBuf {
    let reported = reported.trim();
    if let Some(rest) = reported.strip_prefix('~') {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .unwrap_or_default();
        return home.join(rest.trim_start_matches(['/', '\\']));
    }
    if crate::wsl::active() && reported.starts_with('/') && !reported.starts_with("//") {
        return crate::wsl::to_windows(reported);
    }
    let b = reported.as_bytes();
    if cfg!(windows) && b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b'/' {
        return PathBuf::from(format!("{}:{}", b[1] as char, &reported[2..]));
    }
    PathBuf::from(reported)
}

/// Project names in a DDEV `project_list.yaml`: the top-level keys.
pub fn parse_project_list(yaml: &str) -> Vec<String> {
    yaml.lines()
        .filter(|l| !l.starts_with([' ', '\t', '#', '-']) && l.trim_end().ends_with(':'))
        .map(|l| {
            l.trim_end()
                .trim_end_matches(':')
                .trim_matches(['"', '\''])
                .to_string()
        })
        .filter(|n| !n.is_empty())
        .collect()
}

/// Sites that belong to the sandbox, or `None` when the sandbox is off.
/// DDEV also lists every *running* project it finds in Docker, including
/// the developer's own, so the sandbox must filter by this list.
pub fn sandbox_projects() -> Option<Vec<String>> {
    let dir = sandbox_ddev_dir()?;
    let yaml = std::fs::read_to_string(dir.join("project_list.yaml")).unwrap_or_default();
    Some(parse_project_list(&yaml))
}

/// Where the developer's own DDEV keeps its global settings (outside the
/// sandbox), most likely first. Read only: Portside never writes there.
fn own_global_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_default();
    let xdg = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    vec![home.join(".ddev"), xdg.join("ddev")]
}

/// Global settings that decide a site's web addresses and router ports.
/// The sandbox copies them from the developer's own DDEV, so sites keep
/// the addresses they really have (for example a custom `project_tld`)
/// and share the one DDEV router without a clash.
pub const INHERITED_KEYS: &[&str] = &[
    "project_tld",
    "router_http_port",
    "router_https_port",
    "mailpit_http_port",
    "mailpit_https_port",
    "router_bind_all_interfaces",
];

/// Top-level `key: value` lines for `keys` in a DDEV global config.
pub fn top_level_values(yaml: &str, keys: &[&str]) -> Vec<(String, String)> {
    yaml.lines()
        .filter(|l| !l.starts_with([' ', '\t', '#', '-']))
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            let k = k.trim();
            let v = v.split(" #").next().unwrap_or(v).trim();
            (keys.contains(&k) && !v.is_empty()).then(|| (k.to_string(), v.to_string()))
        })
        .collect()
}

/// `yaml` with each top-level key in `values` set (replaced or added) and
/// the inherited keys the developer doesn't set removed, so DDEV's
/// defaults apply as they do for them.
pub fn merge_values(yaml: &str, values: &[(String, String)]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut done: Vec<&str> = Vec::new();
    for line in yaml.lines() {
        let key = (!line.starts_with([' ', '\t', '#', '-']))
            .then(|| line.split_once(':').map(|(k, _)| k.trim()))
            .flatten();
        match key {
            Some(k) if INHERITED_KEYS.contains(&k) => {
                if let Some((k, v)) = values.iter().find(|(vk, _)| vk == k) {
                    if !done.contains(&k.as_str()) {
                        out.push(format!("{k}: {v}"));
                        done.push(k);
                    }
                }
            }
            _ => out.push(line.to_string()),
        }
    }
    for (k, v) in values {
        if !done.contains(&k.as_str()) {
            out.push(format!("{k}: {v}"));
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// Copy the address and router settings from the developer's own DDEV
/// into the sandbox's global config. Their own config is only read.
pub fn inherit_global_settings() {
    let Some(home) = sandbox_home() else { return };
    if crate::wsl::active() {
        // The built-in engine's DDEV has no settings of the developer's own.
        return;
    }
    let values = own_global_dirs()
        .into_iter()
        .find_map(|d| std::fs::read_to_string(d.join("global_config.yaml")).ok())
        .map(|y| top_level_values(&y, INHERITED_KEYS))
        .unwrap_or_default();
    let path = home.join("ddev").join("global_config.yaml");
    let current = std::fs::read_to_string(&path).unwrap_or_default();
    let merged = merge_values(&current, &values);
    if merged.trim() != current.trim() {
        match std::fs::write(&path, merged) {
            Ok(()) => log::info!(
                "sandbox: copied {} address setting(s) from your own DDEV: {}",
                values.len(),
                values
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Err(e) => log::warn!("sandbox: couldn't update its global config: {e}"),
        }
    }
}

/// Names of the developer's own DDEV sites (outside the sandbox). DDEV
/// keeps a site's database in a Docker volume named after the site, so a
/// sandbox site must never take one of these names.
pub fn own_project_names() -> Vec<String> {
    let mut out = Vec::new();
    for dir in own_global_dirs() {
        if let Ok(yaml) = std::fs::read_to_string(dir.join("project_list.yaml")) {
            out.extend(parse_project_list(&yaml));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Folders of the sites in the sandbox's own `project_list.yaml`.
pub fn sandbox_approots() -> Vec<String> {
    let Some(dir) = sandbox_ddev_dir() else {
        return Vec::new();
    };
    let yaml = std::fs::read_to_string(dir.join("project_list.yaml")).unwrap_or_default();
    crate::sites::parse_registered(&yaml)
        .into_iter()
        .map(|(_, root)| root.replace("''", "'"))
        .collect()
}

/// The last `n` lines of a text file, for diagnostics.
pub fn tail(path: &Path, n: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandbox_takes_the_developers_address_settings() {
        let own = "# DDEV global config\nproject_tld: local\nrouter_https_port: \"8443\"\nomit_containers: []\nweb_environment: []\n";
        let values = top_level_values(own, INHERITED_KEYS);
        assert_eq!(
            values,
            vec![
                ("project_tld".to_string(), "local".to_string()),
                ("router_https_port".to_string(), "\"8443\"".to_string())
            ]
        );
        let sandbox =
            "instrumentation_opt_in: false\nproject_tld: ddev.site\nrouter_http_port: \"8080\"\n";
        let merged = merge_values(sandbox, &values);
        assert_eq!(
            merged,
            "instrumentation_opt_in: false\nproject_tld: local\nrouter_https_port: \"8443\"\n"
        );
        // Run again: nothing changes.
        assert_eq!(merge_values(&merged, &values), merged);
        assert_eq!(merge_values("", &[]), "\n");
    }

    #[test]
    fn versions() {
        assert_eq!(parse_version("v1.25.6"), Some((1, 25, 6)));
        assert_eq!(parse_version("1.26.0-alpha1"), Some((1, 26, 0)));
        assert_eq!(parse_version("v1.25"), Some((1, 25, 0)));
        assert_eq!(parse_version("nonsense"), None);
        assert!(supports_sandbox("v1.25.3") && supports_sandbox("v1.26.0"));
        assert!(!supports_sandbox("v1.25.2") && !supports_sandbox("v1.24.9"));
    }

    #[test]
    fn dirs_compare_loosely() {
        let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        let home = std::env::var(var).unwrap_or_default();
        let expected = PathBuf::from(format!("{home}/x/ddev"));
        assert!(same_dir("~/x/ddev", &expected));
        assert!(same_dir(&format!("{home}/x/ddev/"), &expected));
        assert!(!same_dir("~/.ddev", &expected));
        if cfg!(windows) {
            let win = PathBuf::from(r"C:\Users\Luke\AppData\Roaming\x\ddev");
            assert!(same_dir("/c/Users/Luke/AppData/Roaming/x/ddev", &win));
            assert!(same_dir(r"C:\Users\Luke\AppData\Roaming\x\ddev\", &win));
            assert!(!same_dir("/d/Users/Luke/AppData/Roaming/x/ddev", &win));
            assert_eq!(ddev_dir_path("/c/Users/x"), PathBuf::from("c:/Users/x"));
        } else {
            assert_eq!(ddev_dir_path("/c/Users/x"), PathBuf::from("/c/Users/x"));
        }
    }

    #[test]
    fn project_list_keys() {
        let yaml = "fmt-a:\n    approot: /home/x/a\nshop:\n    approot: /home/x/shop\n# note:\n";
        assert_eq!(parse_project_list(yaml), vec!["fmt-a", "shop"]);
        assert!(parse_project_list("").is_empty());
        assert!(parse_project_list("{}\n").is_empty());
    }

    #[test]
    fn tail_reads_last_lines() {
        let p = std::env::temp_dir().join(format!("portside-tail-{}", std::process::id()));
        std::fs::write(&p, "a\nb\nc\nd\n").unwrap();
        assert_eq!(tail(&p, 2), "c\nd");
        assert_eq!(tail(&p, 10), "a\nb\nc\nd");
        std::fs::remove_file(&p).unwrap();
        assert_eq!(tail(&p, 3), "");
    }
}
