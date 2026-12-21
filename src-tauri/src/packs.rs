//! Packs: optional features that sit on top of the small core.
//!
//! Stage 0 only reads and checks `pack.json` manifests and records which
//! Packs are switched on. Every Pack is off by default. Running Pack code
//! (UI panels, DDEV add-on installs) comes in a later stage.

use serde::{Deserialize, Serialize};
use std::path::Path;

pub const SCHEMA_VERSION: u32 = 1;

/// Permissions a Pack may ask for. Shown to the person before switching on.
pub const KNOWN_PERMISSIONS: &[&str] = &[
    "run-ddev",
    "read-project-files",
    "write-project-files",
    "network",
];

/// Packs compiled into the app, from the repo's `packs/` folder.
const BUILT_IN: &[(&str, &str)] = &[
    ("hello", include_str!("../../packs/hello/pack.json")),
    ("wordpress", include_str!("../../packs/wordpress/pack.json")),
];

/// True when a built-in Pack is switched on and valid.
pub fn is_enabled(id: &str, enabled: &[String]) -> bool {
    list(None, enabled)
        .iter()
        .any(|p| p.folder == id && p.enabled)
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub stacks: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub ddev_addons: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    BuiltIn,
    User,
}

/// One entry in the Packs list. A broken manifest is still listed, with
/// its problems, so the person can see why it won't switch on.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackEntry {
    /// Folder name for user Packs, or the built-in id.
    pub folder: String,
    pub source: Source,
    pub manifest: Option<Manifest>,
    pub problems: Vec<String>,
    pub enabled: bool,
}

fn valid_id(id: &str) -> bool {
    let len_ok = (2..=40).contains(&id.len());
    let first_ok = id.chars().next().is_some_and(|c| c.is_ascii_lowercase());
    let chars_ok = id
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    len_ok && first_ok && chars_ok && !id.ends_with('-')
}

fn valid_version(v: &str) -> bool {
    let core = v
        .split_once('-')
        .map_or(v, |(core, pre)| if pre.is_empty() { "" } else { core });
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// Parse and check one manifest. Returns the manifest (if it parsed) and a
/// list of plain-English problems (empty when valid).
pub fn check(text: &str, folder: &str) -> (Option<Manifest>, Vec<String>) {
    let manifest: Manifest = match serde_json::from_str(text) {
        Ok(m) => m,
        Err(e) => return (None, vec![format!("pack.json couldn't be read: {e}")]),
    };
    let mut problems = Vec::new();
    if manifest.schema_version != SCHEMA_VERSION {
        problems.push(format!(
            "schemaVersion {} isn't supported by this version of Portside (expected {SCHEMA_VERSION}).",
            manifest.schema_version
        ));
    }
    if !valid_id(&manifest.id) {
        problems.push(format!(
            "id \"{}\" must be 2 to 40 lower case letters, digits or dashes, starting with a letter.",
            manifest.id
        ));
    }
    if manifest.id != folder {
        problems.push(format!(
            "id \"{}\" must match its folder name \"{folder}\".",
            manifest.id
        ));
    }
    let name_len = manifest.name.trim().chars().count();
    if name_len == 0 || name_len > 60 {
        problems.push("name must be 1 to 60 characters.".into());
    }
    if !valid_version(&manifest.version) {
        problems.push(format!(
            "version \"{}\" must look like 1.2.3 or 1.2.3-beta.1.",
            manifest.version
        ));
    }
    if manifest.description.chars().count() > 300 {
        problems.push("description must be 300 characters or fewer.".into());
    }
    for p in &manifest.permissions {
        if !KNOWN_PERMISSIONS.contains(&p.as_str()) {
            problems.push(format!("permission \"{p}\" isn't one Portside knows."));
        }
    }
    if let Some(url) = &manifest.homepage {
        if !url.starts_with("https://") {
            problems.push("homepage must start with https://.".into());
        }
    }
    (Some(manifest), problems)
}

/// List built-in Packs, then user Packs found in `user_dir`.
/// A user Pack can't take a built-in Pack's id.
pub fn list(user_dir: Option<&Path>, enabled: &[String]) -> Vec<PackEntry> {
    let mut entries: Vec<PackEntry> = BUILT_IN
        .iter()
        .map(|(folder, text)| entry(folder, Source::BuiltIn, text, enabled))
        .collect();

    if let Some(dir) = user_dir {
        let mut folders: Vec<_> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir())
            .collect();
        folders.sort_by_key(|e| e.file_name());
        for item in folders {
            let folder = item.file_name().to_string_lossy().into_owned();
            let path = item.path().join("pack.json");
            let mut e = match std::fs::read_to_string(&path) {
                Ok(text) => entry(&folder, Source::User, &text, enabled),
                Err(_) => PackEntry {
                    folder: folder.clone(),
                    source: Source::User,
                    manifest: None,
                    problems: vec!["No pack.json in this folder.".into()],
                    enabled: false,
                },
            };
            if BUILT_IN.iter().any(|(id, _)| *id == folder) {
                e.problems
                    .push(format!("\"{folder}\" is already used by a built-in Pack."));
                e.enabled = false;
            }
            entries.push(e);
        }
    }
    entries
}

fn entry(folder: &str, source: Source, text: &str, enabled: &[String]) -> PackEntry {
    let (manifest, problems) = check(text, folder);
    PackEntry {
        folder: folder.to_string(),
        source,
        enabled: problems.is_empty() && enabled.iter().any(|id| id == folder),
        manifest,
        problems,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{"schemaVersion":1,"id":"demo","name":"Demo","version":"1.0.0"}"#;

    #[test]
    fn built_in_packs_are_valid_and_off_by_default() {
        let packs = list(None, &[]);
        assert!(!packs.is_empty());
        for p in &packs {
            assert!(p.problems.is_empty(), "{}: {:?}", p.folder, p.problems);
            assert!(!p.enabled);
        }
    }

    #[test]
    fn is_enabled_checks_built_ins() {
        assert!(!is_enabled("wordpress", &[]));
        assert!(is_enabled("wordpress", &["wordpress".into()]));
        assert!(!is_enabled("missing", &["missing".into()]));
    }

    #[test]
    fn enabled_list_switches_on() {
        let packs = list(None, &["hello".into()]);
        assert!(packs.iter().find(|p| p.folder == "hello").unwrap().enabled);
    }

    #[test]
    fn good_manifest_passes() {
        let (m, problems) = check(GOOD, "demo");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(m.unwrap().name, "Demo");
    }

    #[test]
    fn bad_manifests_explain_why() {
        let (_, p) = check(GOOD, "other");
        assert!(p.iter().any(|s| s.contains("folder name")));

        let bad = r#"{"schemaVersion":2,"id":"Bad_ID","name":"","version":"1.0","permissions":["root"],"homepage":"http://x"}"#;
        let (_, p) = check(bad, "Bad_ID");
        assert_eq!(p.len(), 6, "{p:?}");

        let (m, p) = check("{not json", "x");
        assert!(m.is_none());
        assert_eq!(p.len(), 1);

        let (_, p) = check(
            r#"{"schemaVersion":1,"id":"demo","name":"D","version":"1.0.0","extra":1}"#,
            "demo",
        );
        assert!(p[0].contains("couldn't be read"), "unknown fields rejected");
    }

    #[test]
    fn versions() {
        for ok in ["0.1.0", "10.20.30", "1.0.0-beta.1"] {
            assert!(valid_version(ok), "{ok}");
        }
        for bad in ["1.0", "1.0.0-", "v1.0.0", "1..0", "1.0.0.0"] {
            assert!(!valid_version(bad), "{bad}");
        }
    }

    #[test]
    fn ids() {
        assert!(valid_id("wordpress"));
        assert!(valid_id("a1-b2"));
        for bad in ["a", "1abc", "-abc", "abc-", "ABC", "a_b", &"a".repeat(41)] {
            assert!(!valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn user_packs_are_read_and_cannot_shadow_built_ins() {
        let dir = std::env::temp_dir().join(format!("portside-packs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("demo")).unwrap();
        std::fs::create_dir_all(dir.join("hello")).unwrap();
        std::fs::create_dir_all(dir.join("empty")).unwrap();
        std::fs::write(dir.join("demo/pack.json"), GOOD).unwrap();
        std::fs::write(dir.join("hello/pack.json"), GOOD.replace("demo", "hello")).unwrap();

        let packs = list(Some(&dir), &["demo".into(), "hello".into()]);
        let users: Vec<_> = packs.iter().filter(|p| p.source == Source::User).collect();
        assert_eq!(users.len(), 3);
        let demo = users.iter().find(|p| p.folder == "demo").unwrap();
        assert!(demo.enabled && demo.problems.is_empty());
        let empty = users.iter().find(|p| p.folder == "empty").unwrap();
        assert!(!empty.problems.is_empty());
        let shadow = users.iter().find(|p| p.folder == "hello").unwrap();
        assert!(!shadow.enabled);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
