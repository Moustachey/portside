//! Creating new sites and adding existing folders.
//!
//! The core knows two simple kinds of site (PHP and static HTML). Every
//! platform-specific starter comes from a Pack manifest: the core only runs
//! the `ddev` steps the Pack describes, so no platform is built in.
//!
//! Plans are pure functions, so they can be tested without DDEV. Folder
//! setup happens before the job starts, so mistakes (bad name, folder
//! already used) are reported straight away.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};

use crate::ddev::Step;
use crate::error::{AppError, AppResult};
use crate::packs::StarterDef;

/// The two kinds of site the core can make on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BasicKind {
    /// A plain PHP site with an index.php.
    Php,
    /// Plain HTML files.
    Static,
}

/// Admin login details for a new site, where the platform has one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteLogin {
    pub user: String,
    pub password: String,
}

pub const ADMIN_USER: &str = "admin";

/// New site names become web addresses (name.ddev.site), so they follow
/// hostname rules: lower case letters, digits and hyphens.
pub fn validate_new_name(name: &str) -> AppResult<()> {
    let ok = (1..=63).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-')
        && !name.ends_with('-');
    if ok {
        Ok(())
    } else {
        Err(AppError::InvalidSettings(
            "Use lower case letters, numbers and dashes only (for example \"my-site\"). The name can't start or end with a dash.".into(),
        ))
    }
}

/// A random password for a local site's admin. Not for production use:
/// it only protects a site on this computer.
pub fn generate_password() -> String {
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut out = String::with_capacity(20);
    while out.len() < 20 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default(),
        );
        h.write_usize(out.len());
        let mut v = h.finish();
        for _ in 0..8 {
            out.push(CHARS[(v % CHARS.len() as u64) as usize] as char);
            v /= CHARS.len() as u64;
            if out.len() == 20 {
                break;
            }
        }
    }
    out
}

/// Starter page for a basic site, written before DDEV runs.
pub fn starter_file(kind: BasicKind, name: &str) -> (&'static str, String) {
    match kind {
        BasicKind::Php => (
            "index.php",
            format!(
                "<?php\n// {name}: made with Portside. Replace this file with your site.\necho '<h1>{name} is running</h1><p>PHP ' . PHP_VERSION . '</p>';\n"
            ),
        ),
        BasicKind::Static => (
            "index.html",
            format!(
                "<!doctype html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><title>{name}</title></head>\n<body>\n  <h1>{name} is running</h1>\n  <p>Made with Portside. Replace this file with your site.</p>\n</body>\n</html>\n"
            ),
        ),
    }
}

/// Steps for a basic site.
pub fn plan_basic(name: &str, dir: &Path) -> Vec<Step> {
    let project = format!("--project-name={name}");
    vec![
        Step::new(&["config", &project, "--project-type=php", "--docroot=."])
            .in_dir(dir)
            .done_when(".ddev/config.yaml"),
        Step::new(&["start", "-y"]).in_dir(dir),
    ]
}

/// Give a new site its own domain: `--project-tld` on its first
/// `ddev config` step (or a config step of its own before anything else).
pub fn with_domain(mut steps: Vec<Step>, tld: &str, dir: &Path) -> Vec<Step> {
    let flag = format!("--project-tld={tld}");
    if let Some(step) = steps
        .iter_mut()
        .find(|s| s.args.first().map(String::as_str) == Some("config"))
    {
        step.args.push(flag);
    } else {
        steps.insert(0, Step::new(&["config", &flag]).in_dir(dir));
    }
    steps
}

/// Steps for a starter from a Pack, with `{name}`, `{user}` and
/// `{password}` filled in.
pub fn plan_starter(
    starter: &StarterDef,
    name: &str,
    dir: &Path,
    login: Option<&SiteLogin>,
    extra: &std::collections::BTreeMap<String, String>,
) -> Vec<Step> {
    let fill = |arg: &str| {
        let mut a = arg.replace("{name}", name);
        if let Some(l) = login {
            a = a
                .replace("{user}", &l.user)
                .replace("{password}", &l.password);
        }
        // {email} and {option:<id>}, already checked.
        for (k, v) in extra {
            a = a.replace(&format!("{{{k}}}"), v);
        }
        a
    };
    starter
        .steps
        .iter()
        .map(|def| {
            let args: Vec<String> = def.args.iter().map(|a| fill(a)).collect();
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let mut step = Step::new(&refs).in_dir(dir);
            if let Some(m) = &def.done_when {
                step = step.done_when(m);
            }
            step
        })
        .collect()
}

/// Admin email used when the person doesn't give one.
pub const DEFAULT_EMAIL: &str = "admin@example.test";

/// Values for `{email}` and `{option:<id>}` in a starter's steps: the
/// person's choices (each must be one of the option's choices), else the
/// defaults.
pub fn starter_values(
    st: &StarterDef,
    chosen: &std::collections::BTreeMap<String, String>,
    email: &str,
) -> AppResult<std::collections::BTreeMap<String, String>> {
    let mut out = std::collections::BTreeMap::new();
    out.insert("email".to_string(), email.to_string());
    for o in &st.options {
        let v = chosen
            .get(&o.id)
            .cloned()
            .unwrap_or_else(|| o.default.clone());
        if !o.choices.contains(&v) {
            return Err(AppError::InvalidSettings(format!(
                "Pick {} from the list.",
                o.label.to_lowercase()
            )));
        }
        out.insert(format!("option:{}", o.id), v);
    }
    Ok(out)
}

/// Check an admin login the person typed. An empty password means
/// Portside makes one.
pub fn check_admin(user: &str, email: &str, password: &str) -> AppResult<()> {
    let user_ok = (1..=60).contains(&user.len())
        && user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'));
    if !user_ok {
        return Err(AppError::InvalidSettings(
            "Use letters, numbers and . _ - @ for the user name.".into(),
        ));
    }
    let email_ok = email.len() <= 100
        && !email.contains(char::is_whitespace)
        && email
            .split_once('@')
            .is_some_and(|(a, d)| !a.is_empty() && d.contains('.') && !d.starts_with('.'));
    if !email_ok {
        return Err(AppError::InvalidSettings(
            "That email address doesn't look right.".into(),
        ));
    }
    if !password.is_empty() && (password.chars().count() < 8 || password.contains(['\n', '\r'])) {
        return Err(AppError::InvalidSettings(
            "Use at least 8 characters for the password, or leave it empty for a strong one."
                .into(),
        ));
    }
    Ok(())
}

/// Drop the steps whose results are already on disk, so an interrupted
/// setup picks up where it stopped. Safe to run more than once.
pub fn resume(steps: Vec<Step>, dir: &Path) -> Vec<Step> {
    steps
        .into_iter()
        .filter(|s| !s.done_marker.as_ref().is_some_and(|m| dir.join(m).exists()))
        .collect()
}

/// Steps to add a folder that isn't a DDEV site yet, or is one DDEV
/// doesn't know about.
pub fn plan_existing(dir: &Path) -> Vec<Step> {
    if dir.join(".ddev").join("config.yaml").exists() {
        vec![Step::new(&["start", "-y"]).in_dir(dir)]
    } else {
        // --auto picks the project type and name from the folder.
        vec![
            Step::new(&["config", "--auto"]).in_dir(dir),
            Step::new(&["start", "-y"]).in_dir(dir),
        ]
    }
}

/// The terminal equivalent, for "Copy as DDEV command". The password, if
/// any, is replaced so it never ends up on the clipboard by accident.
pub fn preview(steps: &[Step], secret: Option<&str>) -> String {
    preview_hiding(steps, secret, "YOUR_PASSWORD")
}

/// `preview`, with the secret shown as `placeholder`.
pub fn preview_hiding(steps: &[Step], secret: Option<&str>, placeholder: &str) -> String {
    let dir = steps.iter().find_map(|s| s.cwd.as_ref());
    let cmds: Vec<String> = steps
        .iter()
        .map(|s| {
            let args: Vec<String> = s
                .args
                .iter()
                .map(|a| {
                    let a = match secret {
                        Some(sec) if !sec.is_empty() => a.replace(sec, placeholder),
                        _ => a.clone(),
                    };
                    if a.contains(' ') || a.contains('$') {
                        format!("'{a}'")
                    } else {
                        a
                    }
                })
                .collect();
            format!("ddev {}", args.join(" "))
        })
        .collect();
    match dir {
        Some(d) => format!("cd \"{}\" && {}", d.display(), cmds.join(" && ")),
        None => cmds.join(" && "),
    }
}

/// Make the folder for a new site. It may exist only if it's empty.
pub fn prepare_folder(parent: &Path, name: &str) -> AppResult<PathBuf> {
    if !parent.is_dir() {
        std::fs::create_dir_all(parent)?;
    }
    let dir = parent.join(name);
    if dir.exists() {
        let empty = std::fs::read_dir(&dir)?.next().is_none();
        if !empty {
            return Err(AppError::InvalidSettings(format!(
                "There's already a folder called \"{name}\" in {} with files in it. Pick another name.",
                parent.display()
            )));
        }
    } else {
        std::fs::create_dir(&dir)?;
    }
    Ok(dir)
}

/// Where new sites go unless the person picks somewhere else.
pub fn default_sites_folder() -> PathBuf {
    // Built-in engine: sites inside Portside's Linux system run much faster
    // than sites in a Windows folder (no cross-system file sharing).
    if crate::wsl::active() {
        return crate::wsl::unc("/home/portside/Sites");
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Sites")
}

/// Saved admin logins, kept in Portside's own data folder on this
/// computer only (readable by this user only on macOS and Linux).
pub struct Logins {
    path: PathBuf,
}

/// What `site-logins.json` keeps per site. With `keychain`, the password
/// itself is in the system keychain, not in the file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredLogin {
    user: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    keychain: bool,
}

/// The system keychain, where there is one Portside can use.
mod keychain {
    #[cfg(any(target_os = "macos", windows))]
    const SERVICE: &str = "app.getportside.portside";

    #[cfg(any(target_os = "macos", windows))]
    pub fn set(site: &str, password: &str) -> Result<(), String> {
        keyring::Entry::new(SERVICE, site)
            .and_then(|e| e.set_password(password))
            .map_err(|e| e.to_string())
    }

    #[cfg(any(target_os = "macos", windows))]
    pub fn get(site: &str) -> Option<String> {
        keyring::Entry::new(SERVICE, site)
            .and_then(|e| e.get_password())
            .ok()
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    pub fn set(_site: &str, _password: &str) -> Result<(), String> {
        Err("no system keychain on this platform".into())
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    pub fn get(_site: &str) -> Option<String> {
        None
    }

    #[cfg(any(target_os = "macos", windows))]
    pub fn delete(name: &str) {
        let _ = keyring::Entry::new(SERVICE, name).and_then(|e| e.delete_credential());
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    pub fn delete(_name: &str) {}
}

impl Logins {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("site-logins.json"),
        }
    }

    /// Licence keys from Packs, kept the same way as logins (system
    /// keychain where there is one), under names like "licence:acf-pro".
    pub fn licences(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("licence-keys.json"),
        }
    }

    /// Forget a saved entry (and its keychain item).
    pub fn forget(&self, key: &str) -> AppResult<()> {
        let mut all = self.read();
        if let Some(stored) = all.remove(key) {
            if stored.keychain {
                keychain::delete(key);
            }
            std::fs::write(&self.path, serde_json::to_string_pretty(&all)?)?;
        }
        Ok(())
    }

    /// Whether an entry is saved (no keychain access).
    pub fn has(&self, key: &str) -> bool {
        self.read().contains_key(key)
    }

    fn read(&self) -> BTreeMap<String, StoredLogin> {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Development builds keep logins in their own sandbox file: each new
    /// build is a different, unsigned app to macOS and Windows, which would
    /// ask for the keychain password again and again.
    fn use_keychain() -> bool {
        crate::devmode::sandbox_home().is_none()
    }

    /// The user name only, from Portside's own file: no keychain access, so
    /// no password prompt just for showing the site list.
    pub fn user(&self, site: &str) -> Option<String> {
        self.read().remove(site).map(|s| s.user)
    }

    pub fn get(&self, site: &str) -> Option<SiteLogin> {
        let stored = self.read().remove(site)?;
        if stored.keychain {
            let login = SiteLogin {
                user: stored.user,
                password: keychain::get(site)?,
            };
            if !Self::use_keychain() {
                // Saved by an earlier build: move it into the sandbox file once.
                let _ = self.save(site, &login);
            }
            return Some(login);
        }
        Some(SiteLogin {
            user: stored.user,
            password: stored.password,
        })
    }

    pub fn save(&self, site: &str, login: &SiteLogin) -> AppResult<()> {
        let mut all = self.read();
        let saved = if Self::use_keychain() {
            keychain::set(site, &login.password)
        } else {
            Err("development build: kept in the sandbox file".into())
        };
        let stored = match saved {
            Ok(()) => StoredLogin {
                user: login.user.clone(),
                password: String::new(),
                keychain: true,
            },
            Err(e) => {
                if cfg!(any(target_os = "macos", windows)) && Self::use_keychain() {
                    log::warn!(
                        "keychain unavailable, keeping the login in Portside's data folder: {e}"
                    );
                }
                StoredLogin {
                    user: login.user.clone(),
                    password: login.password.clone(),
                    keychain: false,
                }
            }
        };
        all.insert(site.to_string(), stored);
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(&all)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    /// Save a site's login under a new name too (for a rename).
    pub fn copy(&self, old: &str, new: &str) -> AppResult<()> {
        if self.get(new).is_none() {
            if let Some(login) = self.get(old) {
                self.save(new, &login)?;
            }
        }
        Ok(())
    }

    /// Move passwords saved in the file by older versions into the keychain.
    pub fn migrate(&self) {
        if !Self::use_keychain() {
            return;
        }
        let all = self.read();
        for (site, stored) in &all {
            if !stored.keychain
                && !stored.password.is_empty()
                && keychain::set(site, &stored.password).is_ok()
            {
                let login = SiteLogin {
                    user: stored.user.clone(),
                    password: stored.password.clone(),
                };
                if self.save(site, &login).is_ok() {
                    log::info!("moved the admin login for {site} into the system keychain");
                }
            }
        }
    }
}

/// A DDEV site found on disk by `scan`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundSite {
    pub name: String,
    pub approot: String,
    /// DDEV already knows this site (it's in the site list).
    #[serde(default)]
    pub known: bool,
}

/// Folders never worth looking inside for sites.
const SKIP_DIRS: &[&str] = &["node_modules", "vendor"];
const SCAN_DEPTH: usize = 4;
const SCAN_LIMIT: usize = 20_000;

/// The site name in a `.ddev/config.yaml` (top-level `name:`), if set.
pub fn config_name(yaml: &str) -> Option<String> {
    yaml.lines().find_map(|l| {
        let v = l.strip_prefix("name:")?.trim();
        let v = v
            .split(" #")
            .next()
            .unwrap_or(v)
            .trim()
            .trim_matches(['"', '\'']);
        (!v.is_empty()).then(|| v.to_string())
    })
}

/// A site's DDEV name the way DDEV works it out: `config.yaml`, then any
/// `config.*.yaml` overrides in name order (a later one wins), then the
/// folder name.
pub fn site_name(dir: &Path) -> String {
    let ddev = dir.join(".ddev");
    let mut name = std::fs::read_to_string(ddev.join("config.yaml"))
        .ok()
        .and_then(|y| config_name(&y));
    let mut extra: Vec<PathBuf> = std::fs::read_dir(&ddev)
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                        n.starts_with("config.") && n.ends_with(".yaml") && n != "config.yaml"
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    extra.sort();
    for file in extra {
        if let Some(n) = std::fs::read_to_string(&file)
            .ok()
            .and_then(|y| config_name(&y))
        {
            name = Some(n);
        }
    }
    name.unwrap_or_else(|| name_from_folder(dir))
}

/// DDEV's own fallback when config.yaml has no name: the folder name,
/// lower case, with anything but letters, digits and dashes made a dash.
pub fn name_from_folder(dir: &Path) -> String {
    // DDEV names a site without `name:` after its folder, as it is.
    let base = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if crate::ddev::validate_project_name(&base).is_ok() {
        return base;
    }
    let raw = base.to_lowercase();
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// Find DDEV sites in `root` and its subfolders (a few levels deep). Never
/// looks inside a site once found, or inside dependency folders.
pub fn scan(root: &Path) -> Vec<FoundSite> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut visited = 0;
    while let Some((dir, depth)) = stack.pop() {
        visited += 1;
        if visited > SCAN_LIMIT {
            log::warn!(
                "site scan stopped after {SCAN_LIMIT} folders in {}",
                root.display()
            );
            break;
        }
        let config = dir.join(".ddev").join("config.yaml");
        if config.is_file() {
            out.push(FoundSite {
                name: site_name(&dir),
                approot: dir.display().to_string(),
                known: false,
            });
            // A site inside a site is rare, so stop here. The chosen folder
            // itself is the exception: it can be a parent folder that also
            // has DDEV settings of its own, with the real sites below it.
            if depth > 0 {
                continue;
            }
        }
        if depth >= SCAN_DEPTH {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir && !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_str()) {
                stack.push((e.path(), depth + 1));
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Registered sites in a DDEV `project_list.yaml`: (name, approot).
pub fn parse_registered(yaml: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in yaml.lines() {
        if !line.starts_with([' ', '\t', '#', '-']) && line.trim_end().ends_with(':') {
            let name = line
                .trim_end()
                .trim_end_matches(':')
                .trim_matches(['"', '\''])
                .to_string();
            out.push((name, String::new()));
        } else if let Some(rest) = line.trim_start().strip_prefix("approot:") {
            if let Some(last) = out.last_mut() {
                last.1 = rest.trim().trim_matches(['"', '\'']).to_string();
            }
        }
    }
    out
}

/// Names added, and names skipped with the reason.
pub type Registered = (Vec<String>, Vec<(String, String)>);

/// Add sites to a DDEV `project_list.yaml` without starting or changing
/// them (DDEV's own commands would rewrite each site's config.yaml).
/// Returns (added names, skipped names with a reason).
pub fn register(list_path: &Path, sites: &[FoundSite]) -> AppResult<Registered> {
    let mut yaml = std::fs::read_to_string(list_path).unwrap_or_default();
    if yaml.trim() == "{}" {
        yaml.clear();
    }
    let same =
        |a: &str, b: &str| a.trim_end_matches(['/', '\\']) == b.trim_end_matches(['/', '\\']);
    // The same folder listed under another name (an older, wrong guess at
    // its name) makes DDEV refuse to start it: drop that entry first.
    let mut removed_stale = false;
    for (name, root) in parse_registered(&yaml) {
        let root = root.replace("''", "'");
        if sites
            .iter()
            .any(|s| s.name != name && same(&root, &s.approot))
        {
            yaml = remove_entry(&yaml, &name);
            removed_stale = true;
        }
    }
    let existing = parse_registered(&yaml);
    let mut added = Vec::new();
    let mut skipped = Vec::new();
    for site in sites {
        if crate::ddev::validate_project_name(&site.name).is_err() {
            skipped.push((site.name.clone(), "its name isn't one DDEV accepts".into()));
        } else if let Some((_, root)) = existing.iter().find(|(n, _)| n == &site.name) {
            if same(root, &site.approot) {
                skipped.push((site.name.clone(), "it's already in the list".into()));
            } else {
                skipped.push((
                    site.name.clone(),
                    format!("another site called \"{}\" is at {root}", site.name),
                ));
            }
        } else if added.contains(&site.name) {
            skipped.push((site.name.clone(), "two folders use this name".into()));
        } else {
            if !yaml.is_empty() && !yaml.ends_with('\n') {
                yaml.push('\n');
            }
            yaml.push_str(&format!(
                "{}:\n    approot: '{}'\n",
                site.name,
                site.approot.replace('\'', "''")
            ));
            added.push(site.name.clone());
        }
    }
    if !added.is_empty() || removed_stale {
        if let Some(dir) = list_path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = list_path.with_extension("yaml.portside-tmp");
        std::fs::write(&tmp, &yaml)?;
        std::fs::rename(&tmp, list_path)?;
    }
    Ok((added, skipped))
}

/// Take a site off a DDEV `project_list.yaml` (its files, settings and
/// database are left alone). Returns true if it was there.
/// What syncing watched folders changed.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResult {
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

/// Keep a site list in step with watched folders: add sites found in them,
/// and take off sites inside them whose DDEV settings are gone. Only the
/// list changes: no site is started, changed or deleted.
pub fn sync_folders(list_path: &Path, folders: &[PathBuf]) -> AppResult<SyncResult> {
    let mut result = SyncResult::default();
    let yaml = std::fs::read_to_string(list_path).unwrap_or_default();
    let registered = parse_registered(&yaml);
    let norm = |p: &str| p.trim_end_matches(['/', '\\']).to_lowercase();
    for folder in folders {
        if !folder.is_dir() || too_broad(folder) {
            continue;
        }
        let found: Vec<FoundSite> = scan(folder)
            .into_iter()
            // New sites, and listed sites whose name has changed (register
            // swaps the old name for the new one).
            .filter(|f| {
                !registered
                    .iter()
                    .any(|(n, r)| n == &f.name && norm(&r.replace("''", "'")) == norm(&f.approot))
            })
            .collect();
        if !found.is_empty() {
            let (added, _) = register(list_path, &found)?;
            result.added.extend(added);
        }
        let inside = norm(&folder.to_string_lossy());
        for (name, root) in &registered {
            let root = root.replace("''", "'");
            let gone = !Path::new(&root).join(".ddev").join("config.yaml").is_file();
            if gone && norm(&root).starts_with(&inside) && unregister(list_path, name)? {
                result.removed.push(name.clone());
            }
        }
    }
    Ok(result)
}

pub fn unregister(list_path: &Path, name: &str) -> AppResult<bool> {
    let yaml = std::fs::read_to_string(list_path).unwrap_or_default();
    let out = remove_entry(&yaml, name);
    let found = out != yaml && out.trim_end() != yaml.trim_end();
    if found {
        let tmp = list_path.with_extension("yaml.portside-tmp");
        std::fs::write(&tmp, out)?;
        std::fs::rename(&tmp, list_path)?;
    }
    Ok(found)
}

/// `project_list.yaml` text without the entry called `name`.
fn remove_entry(yaml: &str, name: &str) -> String {
    let mut out = String::new();
    let mut skipping = false;
    for line in yaml.lines() {
        let top = !line.starts_with([' ', '\t']) && !line.trim().is_empty();
        if top {
            let key = line
                .trim_end()
                .trim_end_matches(':')
                .trim_matches(['"', '\'']);
            skipping = key == name && line.trim_end().ends_with(':');
        }
        if !skipping {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The `config.*.yaml` override that sets the site's name, if one does.
/// Renaming such a site would be undone by that file, so Portside asks the
/// person to edit it instead.
pub fn name_override(dir: &Path) -> Option<String> {
    let ddev = dir.join(".ddev");
    let mut files: Vec<String> = std::fs::read_dir(&ddev)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("config.") && n.ends_with(".yaml") && n != "config.yaml")
        .collect();
    files.sort();
    files.into_iter().rev().find(|f| {
        std::fs::read_to_string(ddev.join(f))
            .ok()
            .and_then(|y| config_name(&y))
            .is_some()
    })
}

/// False when the site's config leaves out the database container.
pub fn uses_database(yaml: &str) -> bool {
    let mut in_list = false;
    for line in yaml.lines() {
        if let Some(rest) = line.strip_prefix("omit_containers:") {
            let rest = rest.split(" #").next().unwrap_or(rest);
            if rest
                .trim()
                .trim_matches(['[', ']'])
                .split(',')
                .any(|v| v.trim().trim_matches(['"', '\'']) == "db")
            {
                return false;
            }
            in_list = rest.trim().is_empty();
        } else if in_list {
            let t = line.trim();
            if let Some(item) = t.strip_prefix('-') {
                if item.trim().trim_matches(['"', '\'']) == "db" {
                    return false;
                }
            } else if !t.is_empty() && !t.starts_with('#') {
                in_list = false;
            }
        }
    }
    true
}

/// True when a DDEV snapshot called `snapshot` is in the site's folder.
pub fn snapshot_exists(dir: &Path, snapshot: &str) -> bool {
    let prefix = format!("{snapshot}-");
    std::fs::read_dir(dir.join(".ddev").join("db_snapshots"))
        .map(|rd| {
            rd.filter_map(|e| e.ok()?.file_name().into_string().ok())
                .any(|n| n == snapshot || n.starts_with(&prefix))
        })
        .unwrap_or(false)
}

/// Where a rename has got to, so Try again carries on from there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenameState {
    /// DDEV still knows the site by its old name.
    pub old_listed: bool,
    /// The site has a database to carry over.
    pub database: bool,
    /// The safety snapshot has already been taken.
    pub snapshot_taken: bool,
}

/// Steps to rename a site. DDEV keeps a site's database under its name, so
/// the database is saved in a snapshot, the old site is removed from DDEV
/// (files stay), the new name is set, and the snapshot is restored.
pub fn plan_rename(old: &str, new: &str, dir: &Path, snapshot: &str, st: RenameState) -> Vec<Step> {
    let mut steps = Vec::new();
    if st.old_listed {
        if st.database && !st.snapshot_taken {
            steps.push(Step::new(&["start", "-y", old]).in_dir(dir));
            steps.push(Step::new(&["snapshot", &format!("--name={snapshot}"), old]).in_dir(dir));
        }
        steps.push(Step::new(&["delete", "--omit-snapshot", "--yes", old]).in_dir(dir));
    }
    steps.push(Step::new(&["config", &format!("--project-name={new}")]).in_dir(dir));
    steps.push(Step::new(&["start", "-y"]).in_dir(dir));
    if st.database {
        steps.push(Step::new(&["snapshot", "restore", snapshot]).in_dir(dir));
    }
    steps
}

/// A snapshot name for a rename: the old name and the time.
pub fn rename_snapshot_name(old: &str) -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    format!("{old}-before-rename-{secs}")
}

/// Snapshot names Portside makes, the only ones a rename will restore.
pub fn valid_rename_snapshot(name: &str, old: &str) -> bool {
    name.strip_prefix(&format!("{old}-before-rename-"))
        .is_some_and(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()))
}

/// Sites Portside created itself (so it may delete them), kept in its own
/// data folder. Sites added from disk are never in here.
/// A button the person made: one command, run inside a site's web
/// container with `ddev exec`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomAction {
    pub id: String,
    pub label: String,
    pub command: String,
    /// Empty: every site. Otherwise a DDEV project type, e.g. "laravel".
    #[serde(default)]
    pub project_type: String,
}

impl CustomAction {
    pub fn problem(&self) -> Option<&'static str> {
        if self.label.trim().is_empty() || self.label.len() > 40 {
            return Some("Give each action a short name.");
        }
        if self.command.trim().is_empty() || self.command.len() > 500 {
            return Some("Give each action a command.");
        }
        if self.command.contains('\n') || self.command.contains('\r') {
            return Some("Put each action's command on one line (join steps with &&).");
        }
        if self.id.is_empty()
            || self.id.len() > 40
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Some("That action can't be saved. Remove it and add it again.");
        }
        if !self
            .project_type
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Some("Pick a site type from the list.");
        }
        None
    }

    pub fn applies_to(&self, project_type: &str) -> bool {
        self.project_type.is_empty() || self.project_type.eq_ignore_ascii_case(project_type)
    }
}

pub struct CustomActions {
    path: PathBuf,
}

impl CustomActions {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("custom-actions.json"),
        }
    }

    pub fn all(&self) -> Vec<CustomAction> {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str::<Vec<CustomAction>>(&t).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|a| a.problem().is_none())
            .collect()
    }

    pub fn save(&self, actions: &[CustomAction]) -> AppResult<()> {
        if actions.len() > 50 {
            return Err(AppError::InvalidSettings(
                "Keep it to 50 actions or fewer.".into(),
            ));
        }
        if let Some(p) = actions.iter().find_map(|a| a.problem()) {
            return Err(AppError::InvalidSettings(p.into()));
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&self.path, serde_json::to_string_pretty(actions)?)?;
        Ok(())
    }
}

/// What a new site was made from, kept until every setup step has worked,
/// so a setup that stopped part way (Docker stopped, no network, the app
/// closed) can be finished later. Never holds a password: that stays in
/// `Logins`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unfinished {
    pub template: String,
    pub folder: String,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub options: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub email: String,
}

pub struct UnfinishedSetups {
    path: PathBuf,
}

impl UnfinishedSetups {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("unfinished-setups.json"),
        }
    }

    pub fn all(&self) -> std::collections::BTreeMap<String, Unfinished> {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn get(&self, name: &str) -> Option<Unfinished> {
        self.all().remove(name)
    }

    fn save(&self, all: &std::collections::BTreeMap<String, Unfinished>) -> AppResult<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&self.path, serde_json::to_string_pretty(all)?)?;
        Ok(())
    }

    pub fn add(&self, name: &str, setup: Unfinished) -> AppResult<()> {
        let mut all = self.all();
        all.insert(name.to_string(), setup);
        self.save(&all)
    }

    pub fn finish(&self, name: &str) {
        let mut all = self.all();
        if all.remove(name).is_some() {
            let _ = self.save(&all);
        }
    }
}

pub struct CreatedSites {
    path: PathBuf,
}

impl CreatedSites {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("created-sites.json"),
        }
    }

    pub fn all(&self) -> Vec<FoundSite> {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn contains(&self, name: &str) -> bool {
        self.all().iter().any(|s| s.name == name)
    }

    /// Keep track of a site under its new name too. The old name stays, so
    /// Try again still works if the rename stops partway.
    pub fn rename(&self, old: &str, new: &str) -> AppResult<()> {
        if let Some(site) = self.all().into_iter().find(|s| s.name == old) {
            self.add(new, Path::new(&site.approot))?;
        }
        Ok(())
    }

    pub fn add(&self, name: &str, approot: &Path) -> AppResult<()> {
        let mut all = self.all();
        all.retain(|s| s.name != name);
        all.push(FoundSite {
            name: name.into(),
            approot: approot.display().to_string(),
            known: true,
        });
        if let Some(d) = self.path.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(&self.path, serde_json::to_string_pretty(&all)?)?;
        Ok(())
    }
}

/// Folders that must never be set up as a single site.
pub fn too_broad(dir: &Path) -> bool {
    let home =
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    dir.parent().is_none() || home.as_deref() == Some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_sites_get_their_domain_on_the_config_step() {
        let d = Path::new("/s/blog");
        let steps = with_domain(plan_basic("blog", d), "local", d);
        assert_eq!(steps.len(), 2);
        assert_eq!(
            steps[0].args.last().map(String::as_str),
            Some("--project-tld=local")
        );
        let bare = with_domain(vec![Step::new(&["start", "-y"])], "test", d);
        assert_eq!(bare[0].args, vec!["config", "--project-tld=test"]);
    }

    #[test]
    fn database_can_be_left_out() {
        assert!(uses_database("name: a\ntype: php\n"));
        assert!(!uses_database("omit_containers: [db, ddev-ssh-agent]\n"));
        assert!(!uses_database(
            "omit_containers:\n  - ddev-ssh-agent\n  - db\nname: a\n"
        ));
        assert!(uses_database("omit_containers: [ddev-ssh-agent]\n"));
        assert!(uses_database(
            "omit_containers:\n  - ddev-ssh-agent\ndb: x\n"
        ));
    }

    #[test]
    fn rename_plans_carry_the_database_over() {
        let dir = Path::new("/sites/blog");
        let full = RenameState {
            old_listed: true,
            database: true,
            snapshot_taken: false,
        };
        let args: Vec<String> = plan_rename("blog", "news", dir, "snap", full)
            .iter()
            .map(|s| s.args.join(" "))
            .collect();
        assert_eq!(
            args,
            vec![
                "start -y blog",
                "snapshot --name=snap blog",
                "delete --omit-snapshot --yes blog",
                "config --project-name=news",
                "start -y",
                "snapshot restore snap",
            ]
        );
        // Try again after the old site was removed: carry on from there.
        let later = RenameState {
            old_listed: false,
            ..full
        };
        assert_eq!(plan_rename("blog", "news", dir, "snap", later).len(), 3);
        // No database: nothing to save or restore.
        let no_db = RenameState {
            database: false,
            ..full
        };
        assert_eq!(plan_rename("blog", "news", dir, "snap", no_db).len(), 3);
        assert!(valid_rename_snapshot(&rename_snapshot_name("blog"), "blog"));
        assert!(!valid_rename_snapshot("blog-before-rename-1;x", "blog"));
    }

    #[test]
    fn name_overrides_are_found() {
        let root = std::env::temp_dir().join(format!("ps-ovr-{}", std::process::id()));
        let ddev = root.join(".ddev");
        std::fs::create_dir_all(&ddev).unwrap();
        std::fs::write(ddev.join("config.yaml"), "name: a\n").unwrap();
        std::fs::write(ddev.join("config.local.yaml"), "php_version: \"8.3\"\n").unwrap();
        assert_eq!(name_override(&root), None);
        std::fs::write(ddev.join("config.zz.yaml"), "name: b\n").unwrap();
        assert_eq!(name_override(&root).as_deref(), Some("config.zz.yaml"));
        std::fs::create_dir_all(ddev.join("db_snapshots")).unwrap();
        std::fs::write(ddev.join("db_snapshots").join("snap-mariadb_10.11.gz"), "").unwrap();
        assert!(snapshot_exists(&root, "snap"));
        assert!(!snapshot_exists(&root, "other"));
        std::fs::remove_dir_all(&root).ok();
    }
    use crate::packs::{self, StepDef};

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("portside-sites-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn demo_starter() -> StarterDef {
        StarterDef {
            id: "demo".into(),
            label: "Demo".into(),
            description: String::new(),
            login: true,
            options: Vec::new(),
            steps: vec![
                StepDef {
                    args: vec!["config".into(), "--project-name={name}".into()],
                    done_when: Some(".ddev/config.yaml".into()),
                },
                StepDef {
                    args: vec!["start".into(), "-y".into()],
                    done_when: None,
                },
                StepDef {
                    args: vec![
                        "exec".into(),
                        "setup --user={user} --pass={password}".into(),
                    ],
                    done_when: Some("installed".into()),
                },
            ],
        }
    }

    #[test]
    fn names() {
        for ok in ["a", "my-site", "site2", "x".repeat(63).as_str()] {
            assert!(validate_new_name(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "-a",
            "a-",
            "My-Site",
            "my_site",
            "my.site",
            "a b",
            "x".repeat(64).as_str(),
            "--all",
        ] {
            assert!(validate_new_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn passwords_are_long_and_differ() {
        let a = generate_password();
        let b = generate_password();
        assert_eq!(a.len(), 20);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(a, b);
    }

    #[test]
    fn basic_plan() {
        let dir = Path::new("/sites/demo");
        let steps = plan_basic("demo", dir);
        assert_eq!(steps.len(), 2);
        assert_eq!(
            steps[0].args,
            vec![
                "config",
                "--project-name=demo",
                "--project-type=php",
                "--docroot=."
            ]
        );
        assert!(steps.iter().all(|s| s.cwd.as_deref() == Some(dir)));
        assert_eq!(starter_file(BasicKind::Php, "demo").0, "index.php");
        assert_eq!(starter_file(BasicKind::Static, "demo").0, "index.html");
    }

    #[test]
    fn starter_plan_fills_placeholders_and_preview_hides_password() {
        let login = SiteLogin {
            user: "admin".into(),
            password: "s3cretPW".into(),
        };
        let steps = plan_starter(
            &demo_starter(),
            "blog",
            Path::new("/sites/blog"),
            Some(&login),
            &Default::default(),
        );
        assert_eq!(steps[0].args[1], "--project-name=blog");
        assert_eq!(steps[2].args[1], "setup --user=admin --pass=s3cretPW");
        let p = preview(&steps, Some("s3cretPW"));
        assert!(!p.contains("s3cretPW"));
        assert!(p.contains("YOUR_PASSWORD"));
        assert!(p.starts_with("cd \"/sites/blog\" && ddev config"));
    }

    #[test]
    fn starter_values_and_admin_checks() {
        let st =
            packs::find_starter(None, &["wordpress".to_string()], "wordpress/wordpress").unwrap();
        let v = starter_values(&st, &Default::default(), DEFAULT_EMAIL).unwrap();
        assert_eq!(v["option:version"], "latest");
        let mut pick = std::collections::BTreeMap::new();
        pick.insert("version".to_string(), "not-a-version".to_string());
        assert!(starter_values(&st, &pick, DEFAULT_EMAIL).is_err());
        assert!(check_admin("luke", "me@example.com", "").is_ok());
        assert!(check_admin("luke smith", "me@example.com", "").is_err());
        assert!(check_admin("luke", "nope", "").is_err());
        assert!(check_admin("luke", "me@example.com", "short").is_err());
    }

    #[test]
    fn resume_skips_finished_steps() {
        let d = tmp("resume");
        std::fs::create_dir_all(d.join(".ddev")).unwrap();
        std::fs::write(d.join(".ddev/config.yaml"), "").unwrap();
        let steps = resume(
            plan_starter(&demo_starter(), "blog", &d, None, &Default::default()),
            &d,
        );
        let first: Vec<&str> = steps.iter().map(|s| s.args[0].as_str()).collect();
        assert_eq!(first, vec!["start", "exec"]);
        std::fs::write(d.join("installed"), "").unwrap();
        assert_eq!(
            resume(
                plan_starter(&demo_starter(), "blog", &d, None, &Default::default()),
                &d
            )
            .len(),
            1
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn built_in_starters_plan_cleanly() {
        let on: Vec<String> = vec!["drupal".into(), "wordpress".into(), "laravel".into()];
        let mut all: Vec<(String, packs::StarterDef)> = packs::starters(None, &on)
            .into_iter()
            .map(|info| {
                (
                    info.key.clone(),
                    packs::find_starter(None, &on, &info.key).unwrap(),
                )
            })
            .collect();
        all.push(("custom".into(), packs::custom_starter()));
        for (key, st) in all {
            let login = SiteLogin {
                user: "admin".into(),
                password: "pw".into(),
            };
            let steps = plan_starter(
                &st,
                "site",
                Path::new("/s/site"),
                st.login.then_some(&login),
                &starter_values(&st, &Default::default(), DEFAULT_EMAIL).unwrap(),
            );
            assert!(!steps.is_empty());
            for s in &steps {
                assert!(
                    s.args.iter().all(|a| !a.contains('{')),
                    "{}: {:?}",
                    key,
                    s.args
                );
            }
        }
    }

    #[test]
    fn custom_actions_are_checked() {
        let d = tmp("actions");
        let store = CustomActions::new(&d);
        let ok = CustomAction {
            id: "a1".into(),
            label: "Build assets".into(),
            command: "npm ci && npm run build".into(),
            project_type: String::new(),
        };
        store.save(std::slice::from_ref(&ok)).unwrap();
        assert_eq!(store.all(), vec![ok.clone()]);
        let bad = CustomAction {
            command: "a\nb".into(),
            ..ok.clone()
        };
        assert!(store.save(&[bad]).is_err());
        let typed = CustomAction {
            project_type: "laravel".into(),
            ..ok
        };
        assert!(typed.applies_to("Laravel") && !typed.applies_to("drupal11"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unfinished_setups_are_kept_until_finished() {
        let d = tmp("unfinished");
        let store = UnfinishedSetups::new(&d);
        store
            .add(
                "blog",
                Unfinished {
                    template: "wordpress:wordpress".into(),
                    folder: "/s/blog".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(store.get("blog").unwrap().folder, "/s/blog");
        let text = std::fs::read_to_string(d.join("unfinished-setups.json")).unwrap();
        assert!(!text.contains("password"));
        store.finish("blog");
        assert!(store.get("blog").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn existing_folder_plans() {
        let d = tmp("existing");
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(plan_existing(&d)[0].args, vec!["config", "--auto"]);
        std::fs::create_dir_all(d.join(".ddev")).unwrap();
        std::fs::write(d.join(".ddev/config.yaml"), "name: x\n").unwrap();
        let steps = plan_existing(&d);
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].args, vec!["start", "-y"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn scan_finds_sites_in_subfolders() {
        let root = tmp("scan");
        for (path, cfg) in [
            ("Personal/blog.local", "name: blog\ntype: php\n"),
            ("Clients/acme/site", "type: php\n"),
            ("Clients/acme/site/inner", "name: nested\n"),
            ("deep/a/b/c/d/too-deep", "name: hidden\n"),
            ("node_modules/pkg", "name: dep\n"),
        ] {
            std::fs::create_dir_all(root.join(path).join(".ddev")).unwrap();
            std::fs::write(root.join(path).join(".ddev/config.yaml"), cfg).unwrap();
        }
        let names: Vec<String> = scan(&root).into_iter().map(|s| s.name).collect();
        assert_eq!(
            names,
            vec!["blog", "site"],
            "nested, too deep and dependency folders skipped"
        );
        // The chosen folder has DDEV settings too: still look below it.
        std::fs::create_dir_all(root.join(".ddev")).unwrap();
        std::fs::write(root.join(".ddev/config.yaml"), "name: Sites\n").unwrap();
        let names: Vec<String> = scan(&root).into_iter().map(|s| s.name).collect();
        assert_eq!(names, vec!["Sites", "blog", "site"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn config_names() {
        assert_eq!(config_name("name: blog\ntype: php"), Some("blog".into()));
        assert_eq!(config_name("name: \"x-1\" # comment"), Some("x-1".into()));
        assert_eq!(config_name("type: php"), None);
        assert_eq!(
            name_from_folder(Path::new("/s/My Site.local")),
            "my-site-local"
        );
        // Same as DDEV: the folder name as it is, when it's a valid name.
        assert_eq!(
            name_from_folder(Path::new("/s/ddev-wordpress.local")),
            "ddev-wordpress.local"
        );
    }

    #[test]
    fn register_appends_without_touching_others() {
        let d = tmp("register");
        std::fs::create_dir_all(&d).unwrap();
        let list = d.join("project_list.yaml");
        std::fs::write(&list, "mine:\n    approot: /home/me/mine\n").unwrap();
        let sites = vec![
            FoundSite {
                name: "blog".into(),
                approot: "/s/it's here".into(),
                known: false,
            },
            FoundSite {
                name: "mine".into(),
                approot: "/home/me/mine".into(),
                known: false,
            },
            FoundSite {
                name: "mine".into(),
                approot: "/other".into(),
                known: false,
            },
            FoundSite {
                name: "-bad".into(),
                approot: "/x".into(),
                known: false,
            },
        ];
        let (added, skipped) = register(&list, &sites).unwrap();
        assert_eq!(added, vec!["blog"]);
        assert_eq!(skipped.len(), 3);
        let text = std::fs::read_to_string(&list).unwrap();
        assert!(text.starts_with("mine:\n    approot: /home/me/mine\n"));
        let reg = parse_registered(&text);
        assert_eq!(reg[1], ("blog".to_string(), "/s/it''s here".to_string()));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn sync_adds_new_and_drops_gone_sites() {
        let root = tmp("sync");
        let watched = root.join("Sites");
        for (path, cfg) in [("a.local", "name: a\n"), ("Work/b", "name: b\n")] {
            std::fs::create_dir_all(watched.join(path).join(".ddev")).unwrap();
            std::fs::write(watched.join(path).join(".ddev/config.yaml"), cfg).unwrap();
        }
        let list = root.join("project_list.yaml");
        std::fs::write(&list, "mine:\n    approot: /elsewhere/mine\n").unwrap();
        let r = sync_folders(&list, std::slice::from_ref(&watched)).unwrap();
        assert_eq!(r.added, vec!["a", "b"]);
        assert!(r.removed.is_empty());
        // Nothing new: nothing changes.
        assert_eq!(
            sync_folders(&list, std::slice::from_ref(&watched)).unwrap(),
            SyncResult::default()
        );
        // A site's DDEV settings are gone: only it leaves the list.
        std::fs::remove_dir_all(watched.join("Work/b/.ddev")).unwrap();
        let r = sync_folders(&list, std::slice::from_ref(&watched)).unwrap();
        assert_eq!(r.removed, vec!["b"]);
        let names: Vec<String> = parse_registered(&std::fs::read_to_string(&list).unwrap())
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        assert_eq!(names, vec!["mine", "a"], "sites outside the folder stay");
        assert!(watched.join("Work/b").is_dir(), "files are never touched");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn site_name_follows_ddev_overrides() {
        let root = tmp("names");
        std::fs::create_dir_all(root.join("x.local/.ddev")).unwrap();
        std::fs::write(root.join("x.local/.ddev/config.yaml"), "type: php\n").unwrap();
        assert_eq!(site_name(&root.join("x.local")), "x.local");
        std::fs::write(root.join("x.local/.ddev/config.local.yaml"), "name: real\n").unwrap();
        assert_eq!(site_name(&root.join("x.local")), "real");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn register_replaces_a_stale_name_for_the_same_folder() {
        let root = tmp("stale");
        std::fs::create_dir_all(&root).unwrap();
        let list = root.join("project_list.yaml");
        std::fs::write(
            &list,
            "old-guess:\n    approot: '/s/site'\nother:\n    approot: '/s/other'\n",
        )
        .unwrap();
        let site = FoundSite {
            name: "real".into(),
            approot: "/s/site".into(),
            known: false,
        };
        let (added, _) = register(&list, &[site]).unwrap();
        assert_eq!(added, vec!["real"]);
        let names: Vec<String> = parse_registered(&std::fs::read_to_string(&list).unwrap())
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        assert_eq!(names, vec!["other", "real"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn unregister_removes_only_that_site() {
        let d = tmp("unregister");
        std::fs::create_dir_all(&d).unwrap();
        let list = d.join("project_list.yaml");
        std::fs::write(
            &list,
            "a:\n    approot: /a\nb:\n    approot: /b\n    extra: 1\nc:\n    approot: /c\n",
        )
        .unwrap();
        assert!(unregister(&list, "b").unwrap());
        assert_eq!(
            std::fs::read_to_string(&list).unwrap(),
            "a:\n    approot: /a\nc:\n    approot: /c\n"
        );
        assert!(!unregister(&list, "zzz").unwrap());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn created_sites_store() {
        let d = tmp("created");
        let store = CreatedSites::new(&d);
        assert!(!store.contains("blog"));
        store.add("blog", Path::new("/s/blog")).unwrap();
        store.add("blog", Path::new("/s/blog")).unwrap();
        assert!(store.contains("blog"));
        assert_eq!(store.all().len(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn broad_folders_refused() {
        let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap();
        assert!(too_broad(Path::new(&home)));
        assert!(too_broad(Path::new("/")));
        assert!(!too_broad(&Path::new(&home).join("Sites/one")));
    }

    #[test]
    fn folders() {
        let parent = tmp("folders");
        let dir = prepare_folder(&parent, "one").unwrap();
        assert!(dir.is_dir(), "creates parent and site folder");
        assert!(
            prepare_folder(&parent, "one").is_ok(),
            "empty folder is fine"
        );
        std::fs::write(dir.join("index.php"), "x").unwrap();
        let err = prepare_folder(&parent, "one").unwrap_err().to_string();
        assert!(err.contains("already a folder"));
        std::fs::remove_dir_all(&parent).unwrap();
    }

    #[test]
    fn logins_round_trip() {
        let d = tmp("logins");
        let store = Logins::new(&d);
        assert_eq!(store.get("blog"), None);
        let login = SiteLogin {
            user: "admin".into(),
            password: "pw".into(),
        };
        store.save("blog", &login).unwrap();
        assert_eq!(store.get("blog"), Some(login));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(d.join("site-logins.json"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
}

/// Short notes the person keeps about their sites (site name to text), in
/// Portside's data folder. Nothing is written into the site.
pub struct SiteNotes {
    path: PathBuf,
}

impl SiteNotes {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("site-notes.json"),
        }
    }

    pub fn all(&self) -> std::collections::BTreeMap<String, String> {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn set(&self, site: &str, note: &str) -> AppResult<()> {
        let mut all = self.all();
        let note: String = note.trim().chars().take(500).collect();
        if note.is_empty() {
            all.remove(site);
        } else {
            all.insert(site.to_string(), note);
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&self.path, serde_json::to_string_pretty(&all)?)?;
        Ok(())
    }
}

/// The checked-out Git branch of a folder, read from .git/HEAD (no Git
/// needed). None when it isn't a repository; "" for a detached HEAD.
pub fn git_branch(folder: &Path) -> Option<String> {
    let head = std::fs::read_to_string(folder.join(".git").join("HEAD")).ok()?;
    Some(
        head.trim()
            .strip_prefix("ref: refs/heads/")
            .unwrap_or("")
            .to_string(),
    )
}

#[cfg(test)]
mod notes_tests {
    use super::*;

    #[test]
    fn notes_and_branch() {
        let root = std::env::temp_dir().join(format!("ps-notes-{}", std::process::id()));
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let notes = SiteNotes::new(&root);
        notes.set("blog", " client: Acme ").unwrap();
        assert_eq!(
            notes.all().get("blog").map(String::as_str),
            Some("client: Acme")
        );
        notes.set("blog", "").unwrap();
        assert!(notes.all().is_empty());
        std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(git_branch(&root).as_deref(), Some("main"));
        std::fs::write(root.join(".git/HEAD"), "abc123\n").unwrap();
        assert_eq!(git_branch(&root).as_deref(), Some(""));
        assert!(git_branch(&root.join("nope")).is_none());
        std::fs::remove_dir_all(&root).ok();
    }
}

#[cfg(test)]
mod environment_tests {
    #[test]
    fn providers_are_found() {
        let root = std::env::temp_dir().join(format!("ps-env-{}", std::process::id()));
        let dir = root.join(".ddev/providers");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("live.yaml"),
            "db_pull_command:\n  command: x\nfiles_pull_command:\n  command: y\n",
        )
        .unwrap();
        std::fs::write(dir.join("rsync.yaml.example"), "db_pull_command:\n").unwrap();
        std::fs::write(dir.join("README.txt"), "notes").unwrap();
        let envs = crate::commands::read_environments(&root);
        assert_eq!(envs.len(), 1);
        assert_eq!(envs[0].name, "live");
        assert_eq!(envs[0].can, vec!["db-pull", "files-pull"]);
        std::fs::remove_dir_all(&root).ok();
    }
}
