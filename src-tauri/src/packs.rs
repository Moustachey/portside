//! Packs: optional features that sit on top of the small core.
//!
//! Stage 0 only reads and checks `pack.json` manifests and records which
//! Packs are switched on. Every Pack is off by default. Running Pack code
//! (UI panels, DDEV add-on installs) comes in a later stage.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const SCHEMA_VERSION: u32 = 1;

/// Permissions a Pack may ask for. Shown to the person before switching on.
pub const KNOWN_PERMISSIONS: &[&str] = &[
    "run-ddev",
    "read-project-files",
    "write-project-files",
    "network",
    "read-other-apps",
];

/// Packs compiled into the app, from the repo's `packs/` folder.
const BUILT_IN: &[(&str, &str)] = &[
    ("drupal", include_str!("../../packs/drupal/pack.json")),
    ("hello", include_str!("../../packs/hello/pack.json")),
    ("laravel", include_str!("../../packs/laravel/pack.json")),
    ("wordpress", include_str!("../../packs/wordpress/pack.json")),
];

/// Extra files that built-in Packs ship next to their manifest.
const BUILT_IN_FILES: &[(&str, &str, &str)] = &[(
    "wordpress",
    "files/portside-login.php",
    include_str!("../../packs/wordpress/files/portside-login.php"),
)];

/// A starter as the New site dialog shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StarterInfo {
    /// "<pack>/<starter>", what the UI sends back to create a site.
    pub key: String,
    pub label: String,
    pub description: String,
    pub pack_id: String,
    pub pack_name: String,
    /// False when its Pack is switched off.
    pub available: bool,
    /// The starter makes an admin login (the person may choose their own).
    pub login: bool,
    pub options: Vec<StarterOption>,
}

/// Starters from every valid Pack, switched on or not, so the person can
/// discover them. Only available ones can be used.
pub fn starters(user_dir: Option<&Path>, enabled: &[String]) -> Vec<StarterInfo> {
    let mut out: Vec<StarterInfo> = list(user_dir, enabled)
        .into_iter()
        .filter(|p| p.problems.is_empty())
        .filter_map(|p| p.manifest.map(|m| (m, p.enabled)))
        .flat_map(|(m, on)| {
            m.starters
                .iter()
                .map(|st| StarterInfo {
                    key: format!("{}/{}", m.id, st.id),
                    label: st.label.clone(),
                    description: st.description.clone(),
                    pack_id: m.id.clone(),
                    pack_name: m.name.clone(),
                    available: on,
                    login: st.login,
                    options: st.options.clone(),
                })
                .collect::<Vec<_>>()
        })
        .collect();
    out.sort_by_key(|s| s.label.to_lowercase());
    out
}

/// Find a starter by key, only if its Pack is switched on and valid.
pub fn find_starter(user_dir: Option<&Path>, enabled: &[String], key: &str) -> Option<StarterDef> {
    let (pack, id) = key.split_once('/')?;
    list(user_dir, enabled)
        .into_iter()
        .find(|p| p.folder == pack && p.enabled)?
        .manifest?
        .starters
        .into_iter()
        .find(|s| s.id == id)
}

/// Admin paths from switched-on Packs, by DDEV project type.
pub fn admin_links(user_dir: Option<&Path>, enabled: &[String]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for p in list(user_dir, enabled).into_iter().filter(|p| p.enabled) {
        if let Some(m) = p.manifest {
            for (k, v) in m.admin_links {
                out.entry(k).or_insert(v);
            }
        }
    }
    out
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
    /// One-click starter sites this Pack adds to the New site dialog.
    #[serde(default)]
    pub starters: Vec<StarterDef>,
    /// Admin area path per DDEV project type, for the site card's Admin
    /// button (e.g. `{"craftcms": "/admin"}`).
    #[serde(default)]
    pub admin_links: BTreeMap<String, String>,
    /// One-click admin login per DDEV project type, for sites Portside
    /// created with a saved login.
    #[serde(default)]
    pub admin_login: BTreeMap<String, AdminLoginDef>,
    /// Settings for existing sites, per DDEV project type.
    #[serde(default)]
    pub site_settings: BTreeMap<String, Vec<SiteSettingDef>>,
    /// Lists with actions for existing sites, per DDEV project type.
    #[serde(default)]
    pub site_tools: BTreeMap<String, Vec<SiteToolDef>>,
    /// Forms with a preview for existing sites, per DDEV project type.
    #[serde(default)]
    pub site_forms: BTreeMap<String, Vec<SiteFormDef>>,
    /// One-click actions for existing sites, per DDEV project type.
    #[serde(default)]
    pub site_actions: BTreeMap<String, Vec<SiteActionDef>>,
    /// Ways to install a file from Portside's Library (for example a
    /// downloaded extension) into a site, per DDEV project type.
    #[serde(default)]
    pub library_install: BTreeMap<String, Vec<LibraryInstallDef>>,
    /// Licence keys the person can save once and add to sites, per DDEV
    /// project type.
    #[serde(default)]
    pub licence_keys: BTreeMap<String, Vec<LicenceKeyDef>>,
    /// How to copy a site's database from an SSH server, per DDEV project
    /// type.
    #[serde(default)]
    pub server_pull: BTreeMap<String, ServerPullDef>,
    /// Other local development apps to copy sites from.
    #[serde(default)]
    pub import_sources: Vec<ImportSourceDef>,
    /// Lines to suggest for a site's .gitignore, per DDEV project type:
    /// each `[pattern, why]`.
    #[serde(default)]
    pub gitignore: BTreeMap<String, Vec<[String; 2]>>,
}

/// Where another local development app keeps its sites, so Portside can
/// make a DDEV copy of one. The original is only read, never changed.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportSourceDef {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub hint: String,
    /// The app's sites folder, starting with "~/" (the home folder).
    pub folder: String,
    /// Each site's files, relative to its folder (copied into the new site).
    pub files: String,
    /// Folder (relative to each site's folder) holding database dumps; the
    /// newest .sql or .sql.gz is imported.
    #[serde(default)]
    pub database_dir: String,
    /// The DDEV project type for the copy.
    pub project_type: String,
    /// Commands run after the database is imported. `{siteUrl}` is the new
    /// site's main address.
    #[serde(default)]
    pub after: Vec<Vec<String>>,
}

/// A one-click action: one or more commands run in order.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SiteActionDef {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub hint: String,
    pub steps: Vec<Vec<String>>,
    #[serde(default)]
    pub confirm: String,
    #[serde(default)]
    pub snapshot_first: bool,
}

/// Install a Library file: `{file}` is its path inside the site's web
/// container.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LibraryInstallDef {
    pub id: String,
    pub label: String,
    pub args: Vec<String>,
    /// File endings this works for, e.g. [".zip"].
    pub extensions: Vec<String>,
}

/// Copy a database from a server: `db_export` runs on the server in the
/// site's folder (`{path}`) and prints a SQL dump; `after` runs locally
/// once it's imported (`{siteUrl}` is the local address).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServerPullDef {
    pub db_export: String,
    #[serde(default)]
    pub after: Vec<Vec<String>>,
    /// Files never uploaded or downloaded (each place keeps its own, such
    /// as a config file with database details).
    #[serde(default)]
    pub never_sync: Vec<String>,
}

pub fn server_pull(
    user_dir: Option<&Path>,
    enabled: &[String],
    kind: &str,
) -> Option<ServerPullDef> {
    list(user_dir, enabled)
        .into_iter()
        .filter(|p| p.enabled && p.problems.is_empty())
        .filter_map(|p| p.manifest)
        .find_map(|mut m| m.server_pull.remove(kind))
}

/// A licence key for an extension: saved once (in the system keychain
/// where there is one), then added to a site with `apply` (`{key}` is the
/// key; it's hidden in commands Portside shows or logs).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LicenceKeyDef {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub hint: String,
    pub apply: Vec<String>,
}

/// Licence key definitions from switched-on Packs for a project type.
pub fn licence_keys(user_dir: Option<&Path>, enabled: &[String], kind: &str) -> Vec<LicenceKeyDef> {
    list(user_dir, enabled)
        .into_iter()
        .filter(|p| p.enabled && p.problems.is_empty())
        .filter_map(|p| p.manifest)
        .flat_map(|mut m| m.licence_keys.remove(kind).unwrap_or_default())
        .collect()
}

/// A licence key as typed: letters, digits and simple punctuation only.
pub fn valid_licence(key: &str) -> bool {
    (4..=200).contains(&key.len())
        && !key.starts_with('-')
        && key.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '=' | '+' | '/' | ':')
        })
}

/// A site found in another app's folder.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FoundSite {
    pub name: String,
    pub folder: String,
    pub database: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSource {
    #[serde(flatten)]
    pub def: ImportSourceDef,
    pub sites: Vec<FoundSite>,
}

impl ImportSourceDef {
    pub fn root(&self, home: &Path) -> Option<std::path::PathBuf> {
        let rest = self.folder.strip_prefix("~/")?;
        safe_relative(rest).then(|| home.join(rest))
    }

    /// The newest database dump in a site's folder, if any.
    pub fn dump(&self, site: &Path) -> Option<std::path::PathBuf> {
        if self.database_dir.is_empty() {
            return None;
        }
        std::fs::read_dir(site.join(&self.database_dir))
            .ok()?
            .filter_map(|e| e.ok())
            .filter(|e| {
                let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                n.ends_with(".sql") || n.ends_with(".sql.gz")
            })
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .max_by_key(|(t, _)| *t)
            .map(|(_, p)| p)
    }

    /// Sites in the app's folder that have the files folder.
    pub fn sites(&self, home: &Path) -> Vec<FoundSite> {
        let Some(root) = self.root(home) else {
            return Vec::new();
        };
        let Ok(entries) = std::fs::read_dir(&root) else {
            return Vec::new();
        };
        let mut out: Vec<FoundSite> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.join(&self.files).is_dir())
            .map(|p| FoundSite {
                name: p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                database: self
                    .dump(&p)
                    .map(|d| d.display().to_string())
                    .unwrap_or_default(),
                folder: p.display().to_string(),
            })
            .collect();
        out.sort_by_key(|a| a.name.to_lowercase());
        out
    }
}

/// Import sources from switched-on Packs.
pub fn import_sources(user_dir: Option<&Path>, enabled: &[String]) -> Vec<ImportSourceDef> {
    list(user_dir, enabled)
        .into_iter()
        .filter(|p| p.enabled && p.problems.is_empty())
        .filter_map(|p| p.manifest)
        .flat_map(|m| m.import_sources)
        .collect()
}

/// How a Pack logs the person in to a site's admin area with one click.
///
/// Portside makes a random single-use token, copies `files` into the site
/// (target path inside the site folder, from a file in the Pack), runs
/// `args` with `{user}` and `{tokenHash}` (SHA-256 of the token, in hex),
/// then opens the site address plus `path` with `{token}` filled in.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AdminLoginDef {
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    pub args: Vec<String>,
    pub path: String,
}

/// A ready-to-use admin login helper: what to write, run and open.
#[derive(Debug, Clone, PartialEq)]
pub struct AdminLogin {
    /// (path inside the site folder, contents)
    pub files: Vec<(String, String)>,
    pub args: Vec<String>,
    pub path: String,
}

/// Project types that have a one-click admin login in switched-on Packs.
pub fn admin_login_types(user_dir: Option<&Path>, enabled: &[String]) -> Vec<String> {
    let mut out: Vec<String> = list(user_dir, enabled)
        .into_iter()
        .filter(|p| p.enabled)
        .filter_map(|p| p.manifest)
        .flat_map(|m| m.admin_login.into_keys())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The one-click admin login for a project type, with the Pack's files
/// read in. None when no switched-on Pack offers one, or its files are
/// missing.
pub fn admin_login(user_dir: Option<&Path>, enabled: &[String], kind: &str) -> Option<AdminLogin> {
    for p in list(user_dir, enabled).into_iter().filter(|p| p.enabled) {
        let Some(def) = p.manifest.and_then(|mut m| m.admin_login.remove(kind)) else {
            continue;
        };
        let mut files = Vec::new();
        for (target, from) in &def.files {
            let contents = match p.source {
                Source::BuiltIn => BUILT_IN_FILES
                    .iter()
                    .find(|(pack, file, _)| *pack == p.folder && file == from)
                    .map(|(_, _, c)| c.to_string()),
                Source::User => user_dir
                    .and_then(|d| std::fs::read_to_string(d.join(&p.folder).join(from)).ok()),
            };
            files.push((target.clone(), contents?));
        }
        return Some(AdminLogin {
            files,
            args: def.args,
            path: def.path,
        });
    }
    None
}

/// A starter site described entirely in a Pack manifest. The core app runs
/// these steps; it has no knowledge of any particular platform.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StarterDef {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    /// Generate an admin login and pass it to the steps as `{user}` and
    /// `{password}`.
    #[serde(default)]
    pub login: bool,
    /// Choices shown in the New site dialog, used in steps as `{option:<id>}`.
    #[serde(default)]
    pub options: Vec<StarterOption>,
    pub steps: Vec<StepDef>,
}

/// A choice for a starter, such as which version to install.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StarterOption {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub hint: String,
    pub choices: Vec<String>,
    pub default: String,
}

/// DDEV project types offered for a custom setup (DDEV's own names).
pub const CUSTOM_TYPES: &[&str] = &[
    "php",
    "backdrop",
    "cakephp",
    "craftcms",
    "drupal11",
    "drupal10",
    "generic",
    "laravel",
    "magento2",
    "shopware6",
    "silverstripe",
    "symfony",
    "typo3",
    "wordpress",
];
pub const CUSTOM_PHP: &[&str] = &["8.4", "8.3", "8.2", "8.1", "8.5"];
pub const CUSTOM_DATABASES: &[&str] = &[
    "mariadb:10.11",
    "mariadb:11.4",
    "mariadb:11.8",
    "mysql:8.0",
    "mysql:8.4",
    "postgres:16",
    "postgres:17",
];
pub const CUSTOM_WEBSERVERS: &[&str] = &["nginx-fpm", "apache-fpm", "generic"];
pub const CUSTOM_DOCROOTS: &[&str] =
    &["", "public", "web", "docroot", "public_html", "pub", "html"];

/// The built-in "custom setup": an empty site configured the way the
/// person chose (project type, PHP, database, web server, web folder),
/// for adding their own code. Uses the same checked options as starters.
pub fn custom_starter() -> StarterDef {
    let opt = |id: &str, label: &str, choices: &[&str], default: &str| StarterOption {
        id: id.into(),
        label: label.into(),
        hint: String::new(),
        choices: choices.iter().map(|c| c.to_string()).collect(),
        default: default.into(),
    };
    let step = |args: &[&str], done: Option<&str>| StepDef {
        args: args.iter().map(|a| a.to_string()).collect(),
        done_when: done.map(String::from),
    };
    StarterDef {
        id: "custom".into(),
        label: "Custom setup".into(),
        description: "Choose the project type, PHP, database, web server and web folder yourself."
            .into(),
        login: false,
        options: vec![
            opt("type", "Project type", CUSTOM_TYPES, "php"),
            opt("php", "PHP version", CUSTOM_PHP, "8.3"),
            opt("database", "Database", CUSTOM_DATABASES, "mariadb:10.11"),
            opt("webserver", "Web server", CUSTOM_WEBSERVERS, "nginx-fpm"),
            opt("docroot", "Web folder", CUSTOM_DOCROOTS, ""),
        ],
        steps: vec![
            step(
                &[
                    "config",
                    "--project-name={name}",
                    "--project-type={option:type}",
                    "--php-version={option:php}",
                    "--database={option:database}",
                    "--webserver-type={option:webserver}",
                    "--docroot={option:docroot}",
                ],
                Some(".ddev/config.yaml"),
            ),
            step(&["start", "-y"], None),
        ],
    }
}

/// A setting a Pack can change on an existing site of its type, such as
/// the installed platform version. `read` prints the current value; `apply`
/// changes it, with `{value}` filled in (`applyLatest` for "latest").
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SiteSettingDef {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub hint: String,
    pub choices: Vec<String>,
    pub read: Vec<String>,
    #[serde(default)]
    pub apply: Vec<String>,
    #[serde(default)]
    pub apply_latest: Vec<String>,
    /// Turn `read`'s output into a choice: the first rule whose text the
    /// output contains wins. Without rules the last output line is used.
    #[serde(default)]
    pub read_match: Vec<ReadMatch>,
    /// Commands per choice, instead of `apply` with `{value}`.
    #[serde(default)]
    pub apply_values: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadMatch {
    pub contains: String,
    pub value: String,
}

impl SiteSettingDef {
    /// The choice `read`'s output stands for.
    pub fn current(&self, output: &str) -> String {
        if self.read_match.is_empty() {
            return output
                .trim()
                .lines()
                .last()
                .unwrap_or("")
                .trim()
                .to_string();
        }
        let out = output.to_lowercase();
        self.read_match
            .iter()
            .find(|m| out.contains(&m.contains.to_lowercase()))
            .map(|m| m.value.clone())
            .unwrap_or_default()
    }

    /// The command for a choice.
    pub fn apply_for(&self, value: &str) -> Vec<String> {
        if let Some(args) = self.apply_values.get(value) {
            return args.clone();
        }
        if value == "latest" && !self.apply_latest.is_empty() {
            return self.apply_latest.clone();
        }
        self.apply
            .iter()
            .map(|a| a.replace("{value}", value))
            .collect()
    }
}

/// A list a Pack can show for a site (for example installed extensions or
/// users), from a command that prints a JSON array, with actions per row.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SiteToolDef {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub hint: String,
    pub list: Vec<String>,
    /// The field that names a row (used in actions as `{row.<field>}`).
    pub key: String,
    pub columns: Vec<ToolColumn>,
    #[serde(default)]
    pub actions: Vec<ToolAction>,
    #[serde(default)]
    pub add: Option<ToolAdd>,
    /// Include this list in the site passport (never lists of people).
    #[serde(default)]
    pub passport: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ToolColumn {
    pub field: String,
    pub label: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ToolAction {
    pub id: String,
    pub label: String,
    /// Run with `{row.<field>}` filled in. Empty with `login`.
    #[serde(default)]
    pub args: Vec<String>,
    /// Only for rows where this field has this value.
    #[serde(default)]
    pub when: Option<ToolWhen>,
    /// Asked before running, if set.
    #[serde(default)]
    pub confirm: String,
    /// Log in to the admin area as this row's user (needs adminLogin).
    #[serde(default)]
    pub login: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ToolWhen {
    pub field: String,
    #[serde(default)]
    pub equals: Option<String>,
    #[serde(default)]
    pub not_equals: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ToolAdd {
    pub label: String,
    #[serde(default)]
    pub placeholder: String,
    /// Run with `{input}` filled in.
    pub args: Vec<String>,
}

/// A small form a Pack can offer for a site, with a preview (a dry run)
/// and a change, such as replacing an old address everywhere.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SiteFormDef {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub hint: String,
    pub inputs: Vec<FormInput>,
    #[serde(default)]
    pub preview: Vec<String>,
    pub apply: Vec<String>,
    /// Take a database snapshot before applying.
    #[serde(default)]
    pub snapshot_first: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FormInput {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub placeholder: String,
}

/// A row value or typed text used in a command: no spaces or line breaks,
/// not starting with "-" (which commands would read as an option).
pub fn safe_arg(v: &str) -> bool {
    (1..=500).contains(&v.len())
        && !v.starts_with('-')
        && !v.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Fill `{row.<field>}`, `{input}` and `{<id>}` placeholders. Every value
/// used must pass `safe_arg`.
pub fn fill_args(
    args: &[String],
    values: &BTreeMap<String, String>,
) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for a in args {
        let mut filled = a.clone();
        for (k, v) in values {
            let ph = format!("{{{k}}}");
            if filled.contains(&ph) {
                if !safe_arg(v) {
                    return Err(format!("\"{v}\" can't be used here."));
                }
                filled = filled.replace(&ph, v);
            }
        }
        if filled.contains('{') && filled.contains('}') && args_has_placeholder(&filled) {
            return Err("Something needed for this command is missing.".into());
        }
        out.push(filled);
    }
    Ok(out)
}

fn args_has_placeholder(a: &str) -> bool {
    let Some(start) = a.find('{') else {
        return false;
    };
    a[start..].find('}').is_some_and(|end| {
        let inner = &a[start + 1..start + end];
        !inner.is_empty()
            && inner
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    })
}

/// Lists, forms (from switched-on Packs) for a DDEV project type.
pub fn site_tools(
    user_dir: Option<&Path>,
    enabled: &[String],
    kind: &str,
) -> (Vec<SiteToolDef>, Vec<SiteFormDef>) {
    let mut tools = Vec::new();
    let mut forms = Vec::new();
    for mut m in list(user_dir, enabled)
        .into_iter()
        .filter(|p| p.enabled && p.problems.is_empty())
        .filter_map(|p| p.manifest)
    {
        tools.extend(m.site_tools.remove(kind).unwrap_or_default());
        forms.extend(m.site_forms.remove(kind).unwrap_or_default());
    }
    (tools, forms)
}

/// One-click actions and Library installs (from switched-on Packs) for a
/// DDEV project type.
pub fn site_actions(
    user_dir: Option<&Path>,
    enabled: &[String],
    kind: &str,
) -> (Vec<SiteActionDef>, Vec<LibraryInstallDef>) {
    let mut actions = Vec::new();
    let mut installs = Vec::new();
    for mut m in list(user_dir, enabled)
        .into_iter()
        .filter(|p| p.enabled && p.problems.is_empty())
        .filter_map(|p| p.manifest)
    {
        actions.extend(m.site_actions.remove(kind).unwrap_or_default());
        installs.extend(m.library_install.remove(kind).unwrap_or_default());
    }
    (actions, installs)
}

/// Settings from switched-on Packs for a DDEV project type.
pub fn site_settings(
    user_dir: Option<&Path>,
    enabled: &[String],
    kind: &str,
) -> Vec<SiteSettingDef> {
    list(user_dir, enabled)
        .into_iter()
        .filter(|p| p.enabled && p.problems.is_empty())
        .filter_map(|p| p.manifest)
        .flat_map(|mut m| m.site_settings.remove(kind).unwrap_or_default())
        .collect()
}

/// A value safe to pass to a command: letters, digits, dots and dashes.
pub fn safe_value(v: &str) -> bool {
    (1..=40).contains(&v.len())
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StepDef {
    /// Arguments for `ddev`. May use `{name}`, `{user}` and `{password}`.
    pub args: Vec<String>,
    /// Path inside the site folder that exists once this step is done.
    #[serde(default)]
    pub done_when: Option<String>,
}

/// `ddev` commands a starter step may run. Anything else is refused.
pub const STARTER_COMMANDS: &[&str] = &[
    "config",
    "start",
    "restart",
    "composer",
    "exec",
    "npm",
    "yarn",
    "php",
    "wp",
    "drush",
    "artisan",
    "craft",
    "magento",
    "typo3",
    "console",
    "import-db",
    "import-files",
    "add-on",
];

const PLACEHOLDERS: &[&str] = &["{name}", "{user}", "{password}", "{email}"];

/// `ddev` commands an admin login may run: platform command-line tools only.
pub const LOGIN_COMMANDS: &[&str] = &[
    "wp", "drush", "artisan", "craft", "magento", "typo3", "console", "php", "exec",
];

/// True when every {placeholder} in `text` is one of `allowed`.
fn placeholders_ok(text: &str, allowed: &[&str]) -> bool {
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let tail = &rest[start..];
        match tail.find('}') {
            Some(end) if allowed.contains(&&tail[..=end]) => rest = &tail[end + 1..],
            _ => return false,
        }
    }
    true
}

fn check_admin_login(kind: &str, def: &AdminLoginDef, m: &Manifest, problems: &mut Vec<String>) {
    let who = format!("adminLogin \"{kind}\"");
    let has = |perm: &str| m.permissions.iter().any(|p| p == perm);
    match def.args.first() {
        None => problems.push(format!("{who}: needs a command.")),
        Some(cmd) if !LOGIN_COMMANDS.contains(&cmd.as_str()) => {
            problems.push(format!("{who}: \"ddev {cmd}\" isn't allowed here."))
        }
        _ => {}
    }
    if !has("run-ddev") {
        problems.push(format!("{who}: needs the \"run-ddev\" permission."));
    }
    if !def.files.is_empty() && !has("write-project-files") {
        problems.push(format!(
            "{who}: needs the \"write-project-files\" permission."
        ));
    }
    for arg in &def.args {
        if !placeholders_ok(arg, &["{user}", "{tokenHash}"]) {
            problems.push(format!("{who}: \"{arg}\" uses an unknown {{placeholder}}."));
        }
    }
    if !def.path.starts_with('/') || def.path.contains("://") || !def.path.contains("{token}") {
        problems.push(format!(
            "{who}: path must start with / and include {{token}}."
        ));
    } else if !placeholders_ok(&def.path, &["{token}"]) {
        problems.push(format!("{who}: path uses an unknown {{placeholder}}."));
    }
    for (target, from) in &def.files {
        if !safe_relative(target) || !safe_relative(from) {
            problems.push(format!("{who}: file paths must stay inside their folders."));
        }
    }
}

fn check_starter(st: &StarterDef, problems: &mut Vec<String>) {
    let who = format!("starter \"{}\"", st.id);
    for o in &st.options {
        if !valid_id(&o.id) || o.choices.is_empty() || !o.choices.contains(&o.default) {
            problems.push(format!(
                "{who}: option \"{}\" needs an id, choices and a default from its choices.",
                o.id
            ));
        }
        if o.choices.iter().any(|c| !safe_value(c)) {
            problems.push(format!(
                "{who}: option \"{}\" choices may only use letters, digits, dots and dashes.",
                o.id
            ));
        }
    }
    if !valid_id(&st.id) {
        problems.push(format!(
            "{who}: id must be lower case letters, digits or dashes."
        ));
    }
    if st.label.trim().is_empty() || st.label.chars().count() > 40 {
        problems.push(format!("{who}: label must be 1 to 40 characters."));
    }
    if st.steps.is_empty() {
        problems.push(format!("{who}: needs at least one step."));
    }
    for step in &st.steps {
        match step.args.first() {
            None => problems.push(format!("{who}: a step has no command.")),
            Some(cmd) if !STARTER_COMMANDS.contains(&cmd.as_str()) => {
                problems.push(format!("{who}: \"ddev {cmd}\" isn't allowed in a starter."))
            }
            _ => {}
        }
        for arg in &step.args {
            let mut rest = arg.as_str();
            while let Some(start) = rest.find('{') {
                let tail = &rest[start..];
                match tail.find('}') {
                    Some(end)
                        if PLACEHOLDERS.contains(&&tail[..=end])
                            || tail[1..end]
                                .strip_prefix("option:")
                                .is_some_and(|id| st.options.iter().any(|o| o.id == id)) =>
                    {
                        rest = &tail[end + 1..]
                    }
                    _ => {
                        problems.push(format!("{who}: \"{arg}\" uses an unknown {{placeholder}}."));
                        break;
                    }
                }
            }
        }
        if let Some(marker) = &step.done_when {
            if !safe_relative(marker) {
                problems.push(format!(
                    "{who}: doneWhen \"{marker}\" must be a path inside the site folder."
                ));
            }
        }
    }
}

/// A relative path that stays inside the folder it's joined to.
pub fn safe_relative(p: &str) -> bool {
    let path = Path::new(p);
    !p.is_empty()
        && !path.is_absolute()
        && !p.starts_with('/')
        && !p.starts_with('\\')
        && !p.contains(':')
        && path
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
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
    if !manifest.starters.is_empty() && !manifest.permissions.iter().any(|p| p == "run-ddev") {
        problems.push("Packs with starters must ask for the \"run-ddev\" permission.".into());
    }
    for st in &manifest.starters {
        check_starter(st, &mut problems);
    }
    for (kind, path) in &manifest.admin_links {
        if kind.is_empty() || !path.starts_with('/') || path.contains("://") {
            problems.push(format!(
                "adminLinks \"{kind}\" must be a path starting with /."
            ));
        }
    }
    for (kind, def) in &manifest.admin_login {
        check_admin_login(kind, def, &manifest, &mut problems);
    }
    let cmd_ok = |args: &[String]| {
        args.first()
            .is_some_and(|c| LOGIN_COMMANDS.contains(&c.as_str()))
    };
    let run_ddev = manifest.permissions.iter().any(|p| p == "run-ddev");
    for (kind, defs) in &manifest.site_tools {
        for t in defs {
            let who = format!("siteTools \"{kind}\" \"{}\"", t.id);
            let action_cmds_ok = t
                .actions
                .iter()
                .all(|a| (a.login && a.args.is_empty()) || cmd_ok(&a.args));
            let add_ok = match &t.add {
                Some(a) => cmd_ok(&a.args),
                None => true,
            };
            if !valid_id(&t.id)
                || t.key.is_empty()
                || t.columns.is_empty()
                || !cmd_ok(&t.list)
                || !action_cmds_ok
                || !add_ok
            {
                problems.push(format!(
                    "{who}: needs an id, a key, columns and allowed commands."
                ));
            }
            if !run_ddev {
                problems.push(format!("{who}: needs the \"run-ddev\" permission."));
            }
        }
    }
    for (kind, defs) in &manifest.site_actions {
        for a in defs {
            if !valid_id(&a.id)
                || a.steps.is_empty()
                || !a.steps.iter().all(|st| cmd_ok(st))
                || !run_ddev
            {
                problems.push(format!("siteActions \"{kind}\" \"{}\": needs an id, steps with allowed commands and \"run-ddev\".", a.id));
            }
        }
    }
    for (kind, d) in &manifest.server_pull {
        let export_ok = !d.db_export.is_empty()
            && d.db_export.len() <= 300
            && !d.db_export.contains(['\'', '\n', '`', ';', '|', '&', '$'])
            && d.db_export.contains("{path}");
        let never_ok = d
            .never_sync
            .iter()
            .all(|f| safe_relative(f) && !f.contains(['\'', ' ', '*']));
        if !export_ok || !never_ok || !d.after.iter().all(|a| cmd_ok(a)) || !run_ddev {
            problems.push(format!("serverPull \"{kind}\": dbExport must use {{path}} with no quotes, ; | & $ or backticks, after commands must be allowed, and it needs \"run-ddev\"."));
        }
    }
    for (kind, defs) in &manifest.licence_keys {
        for d in defs {
            let uses_key = d.apply.iter().filter(|a| a.contains("{key}")).count() == 1;
            if !valid_id(&d.id)
                || !cmd_ok(&d.apply)
                || !uses_key
                || d.apply.first().is_some_and(|c| c == "exec")
                || !run_ddev
            {
                problems.push(format!("licenceKeys \"{kind}\" \"{}\": needs an id, an allowed command (not exec) using {{key}} once and \"run-ddev\".", d.id));
            }
        }
    }
    for (kind, defs) in &manifest.library_install {
        for d in defs {
            let ext_ok = !d.extensions.is_empty()
                && d.extensions
                    .iter()
                    .all(|e| e.starts_with('.') && e.len() <= 10);
            if !valid_id(&d.id)
                || !cmd_ok(&d.args)
                || !d.args.iter().any(|a| a.contains("{file}"))
                || !ext_ok
                || !run_ddev
            {
                problems.push(format!("libraryInstall \"{kind}\" \"{}\": needs an id, extensions, an allowed command using {{file}} and \"run-ddev\".", d.id));
            }
        }
    }
    for src in &manifest.import_sources {
        let who = format!("importSources \"{}\"", src.id);
        let folder_ok = src.folder.strip_prefix("~/").is_some_and(safe_relative);
        let paths_ok = safe_relative(&src.files)
            && (src.database_dir.is_empty() || safe_relative(&src.database_dir));
        if !valid_id(&src.id)
            || !folder_ok
            || !paths_ok
            || src.project_type.is_empty()
            || !src.after.iter().all(|a| cmd_ok(a))
        {
            problems.push(format!("{who}: needs an id, a folder starting with ~/, relative paths and allowed commands."));
        }
        if !manifest.permissions.iter().any(|p| p == "read-other-apps") || !run_ddev {
            problems.push(format!(
                "{who}: needs the \"read-other-apps\" and \"run-ddev\" permissions."
            ));
        }
    }
    for (kind, defs) in &manifest.site_forms {
        for f in defs {
            let who = format!("siteForms \"{kind}\" \"{}\"", f.id);
            if !valid_id(&f.id)
                || f.inputs.is_empty()
                || !cmd_ok(&f.apply)
                || (!f.preview.is_empty() && !cmd_ok(&f.preview))
            {
                problems.push(format!("{who}: needs an id, inputs and allowed commands."));
            }
            if !run_ddev {
                problems.push(format!("{who}: needs the \"run-ddev\" permission."));
            }
        }
    }
    for (kind, defs) in &manifest.site_settings {
        for d in defs {
            let who = format!("siteSettings \"{kind}\" \"{}\"", d.id);
            let cmd_ok = |args: &[String]| {
                args.first()
                    .is_some_and(|c| LOGIN_COMMANDS.contains(&c.as_str()))
            };
            if !valid_id(&d.id) || d.choices.is_empty() || d.choices.iter().any(|c| !safe_value(c))
            {
                problems.push(format!("{who}: needs an id and simple choices."));
            }
            if !cmd_ok(&d.read)
                || (!d.apply.is_empty() && !cmd_ok(&d.apply))
                || (!d.apply_latest.is_empty() && !cmd_ok(&d.apply_latest))
            {
                problems.push(format!(
                    "{who}: read and apply must run an allowed command."
                ));
            }
            if d.apply_values.is_empty() && !d.apply.iter().any(|a| a.contains("{value}")) {
                problems.push(format!(
                    "{who}: apply must use {{value}}, or give applyValues."
                ));
            }
            if d.apply_values.values().any(|a| !cmd_ok(a))
                || d.apply_values.keys().any(|k| !d.choices.contains(k))
            {
                problems.push(format!(
                    "{who}: applyValues must use the choices and allowed commands."
                ));
            }
            if !manifest.permissions.iter().any(|p| p == "run-ddev") {
                problems.push(format!("{who}: needs the \"run-ddev\" permission."));
            }
        }
    }
    for (kind, lines) in &manifest.gitignore {
        for [line, why] in lines {
            if !crate::git::safe_ignore_line(line) || why.is_empty() || why.len() > 80 {
                problems.push(format!(
                    "gitignore for {kind}: \"{line}\" needs a simple pattern and a short reason."
                ));
            }
        }
    }
    (Some(manifest), problems)
}

/// .gitignore lines switched-on Packs suggest for a project type.
pub fn gitignore(user_dir: Option<&Path>, enabled: &[String], kind: &str) -> Vec<(String, String)> {
    list(user_dir, enabled)
        .into_iter()
        .filter(|p| p.enabled && p.problems.is_empty())
        .filter_map(|p| p.manifest)
        .flat_map(|mut m| m.gitignore.remove(kind).unwrap_or_default())
        .map(|[line, why]| (line, why))
        .collect()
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
    fn admin_login_comes_from_switched_on_packs_with_its_files() {
        assert!(admin_login(None, &[], "wordpress").is_none());
        let on = vec!["wordpress".to_string()];
        let login = admin_login(None, &on, "wordpress").expect("built-in admin login");
        assert_eq!(login.files.len(), 1);
        assert!(login.files[0].1.contains("IS_DDEV_PROJECT"));
        assert!(login.path.contains("{token}"));
        assert_eq!(admin_login_types(None, &on), vec!["wordpress".to_string()]);
    }

    #[test]
    fn starter_options_and_site_settings_come_from_the_pack() {
        let on = vec!["wordpress".to_string()];
        let st = starters(None, &on)
            .into_iter()
            .find(|s| s.key == "wordpress/wordpress")
            .unwrap();
        assert!(st.login);
        let v = st.options.iter().find(|o| o.id == "version").unwrap();
        assert_eq!(v.default, "latest");
        assert!(!site_settings(None, &on, "wordpress").is_empty());
        assert!(site_settings(None, &[], "wordpress").is_empty());
        assert!(safe_value("7.1"));
        assert!(!safe_value("7.1; rm"));
        let bad = r#"{"schemaVersion":1,"id":"demo","name":"Demo","version":"1.0.0","permissions":["run-ddev"],
            "starters":[{"id":"s","label":"S","options":[{"id":"v","label":"V","choices":["1"],"default":"2"}],
              "steps":[{"args":["start","{option:nope}"]}]}]}"#;
        let (_, problems) = check(bad, "demo");
        assert!(problems
            .iter()
            .any(|p| p.contains("default from its choices")));
        assert!(problems.iter().any(|p| p.contains("unknown {placeholder}")));
    }

    #[test]
    fn tools_settings_and_values() {
        let on = vec!["wordpress".to_string()];
        let (tools, forms) = site_tools(None, &on, "wordpress");
        assert!(tools.iter().any(|t| t.id == "plugins"));
        assert!(forms.iter().any(|f| f.id == "search-replace"));
        let mut v = BTreeMap::new();
        v.insert("row.name".to_string(), "akismet".to_string());
        let args = fill_args(
            &[
                "wp".into(),
                "plugin".into(),
                "activate".into(),
                "{row.name}".into(),
            ],
            &v,
        )
        .unwrap();
        assert_eq!(args[3], "akismet");
        v.insert("row.name".to_string(), "--require=evil.php".to_string());
        assert!(fill_args(&["{row.name}".into()], &v).is_err());
        assert!(fill_args(&["{input}".into()], &BTreeMap::new()).is_err());
        let debug = site_settings(None, &on, "wordpress")
            .into_iter()
            .find(|d| d.id == "debug")
            .unwrap();
        assert_eq!(debug.current("1\n"), "on");
        assert_eq!(debug.current(""), "off");
        assert!(debug.apply_for("on").contains(&"true".to_string()));
    }

    #[test]
    fn custom_setup_is_checked() {
        let st = custom_starter();
        let mut chosen = std::collections::BTreeMap::new();
        chosen.insert("type".to_string(), "laravel".to_string());
        chosen.insert("docroot".to_string(), "public".to_string());
        let v = crate::sites::starter_values(&st, &chosen, "a@b.test").unwrap();
        assert_eq!(v["option:type"], "laravel");
        assert_eq!(v["option:database"], "mariadb:10.11");
        chosen.insert("type".to_string(), "php; rm -rf /".to_string());
        assert!(crate::sites::starter_values(&st, &chosen, "a@b.test").is_err());
    }

    #[test]
    fn server_pull_comes_from_the_pack() {
        let on = vec!["wordpress".to_string()];
        let d = server_pull(None, &on, "wordpress").unwrap();
        assert!(d.db_export.contains("{path}"));
        assert!(server_pull(None, &on, "laravel").is_none());
    }

    #[test]
    fn licence_keys_are_checked() {
        let on = vec!["wordpress".to_string()];
        assert!(licence_keys(None, &on, "wordpress")
            .iter()
            .any(|d| d.id == "acf-pro"));
        assert!(valid_licence("b3JkZXJfaWQ9MTIzNDU2fHR5cGU9ZGV2ZWxvcGVy"));
        assert!(!valid_licence("abc def"));
        assert!(!valid_licence("--require=x"));
        assert!(!valid_licence("$(rm -rf /)"));
    }

    #[test]
    fn actions_and_library_come_from_the_pack() {
        let on = vec!["wordpress".to_string()];
        let (actions, installs) = site_actions(None, &on, "wordpress");
        assert!(actions
            .iter()
            .any(|a| a.id == "update-all" && a.snapshot_first));
        assert!(installs.iter().any(|i| i.id == "plugin"));
        assert!(site_actions(None, &[], "wordpress").0.is_empty());
    }

    #[test]
    fn import_sources_find_sites() {
        let home = std::env::temp_dir().join(format!("ps-import-{}", std::process::id()));
        let site = home.join("Local Sites/shop");
        std::fs::create_dir_all(site.join("app/public")).unwrap();
        std::fs::create_dir_all(site.join("app/sql")).unwrap();
        std::fs::write(site.join("app/sql/local.sql"), "-- dump").unwrap();
        std::fs::create_dir_all(home.join("Local Sites/not-a-site")).unwrap();
        let on = vec!["wordpress".to_string()];
        let src = import_sources(None, &on)
            .into_iter()
            .find(|s| s.id == "local")
            .unwrap();
        let found = src.sites(&home);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "shop");
        assert!(found[0].database.ends_with("local.sql"));
        std::fs::remove_dir_all(&home).ok();
        let bad = ImportSourceDef {
            folder: "/etc".into(),
            ..src
        };
        assert!(bad.root(&home).is_none());
    }

    #[test]
    fn admin_login_is_checked() {
        let bad = r#"{"schemaVersion":1,"id":"demo","name":"Demo","version":"1.0.0",
            "adminLogin":{"php":{"files":{"../x.php":"a.php"},"args":["delete"],"path":"https://x/{nope}"}}}"#;
        let (_, problems) = check(bad, "demo");
        assert!(problems.iter().any(|p| p.contains("isn't allowed")));
        assert!(problems.iter().any(|p| p.contains("run-ddev")));
        assert!(problems.iter().any(|p| p.contains("write-project-files")));
        assert!(problems.iter().any(|p| p.contains("path must start")));
        assert!(problems.iter().any(|p| p.contains("inside their folders")));
    }

    #[test]
    fn starters_come_from_packs_only() {
        let all = starters(None, &[]);
        assert!(all.len() >= 2);
        assert!(all.iter().all(|s| !s.available), "packs are off by default");
        assert!(find_starter(None, &[], "wordpress/wordpress").is_none());
        let on = vec!["wordpress".to_string()];
        let st = find_starter(None, &on, "wordpress/wordpress").unwrap();
        assert!(st.login);
        assert!(
            find_starter(None, &on, "laravel/laravel").is_none(),
            "other pack still off"
        );
        assert!(admin_links(None, &[]).is_empty());
        assert_eq!(
            admin_links(None, &on).get("wordpress").map(String::as_str),
            Some("/wp-admin/")
        );
    }

    #[test]
    fn starter_rules() {
        let bad = r#"{"schemaVersion":1,"id":"demo","name":"D","version":"1.0.0","permissions":["run-ddev"],
            "starters":[{"id":"x","label":"X","steps":[{"args":["delete","-Oy"]},{"args":["exec","echo {secret}"]},{"args":["start"],"doneWhen":"../etc"}]}],
            "adminLinks":{"php":"https://evil"}}"#;
        let (_, p) = check(bad, "demo");
        assert!(p.iter().any(|s| s.contains("isn't allowed")), "{p:?}");
        assert!(p.iter().any(|s| s.contains("placeholder")), "{p:?}");
        assert!(p.iter().any(|s| s.contains("doneWhen")), "{p:?}");
        assert!(p.iter().any(|s| s.contains("adminLinks")), "{p:?}");
        let no_perm = r#"{"schemaVersion":1,"id":"demo","name":"D","version":"1.0.0","starters":[{"id":"x","label":"X","steps":[{"args":["start"]}]}]}"#;
        assert!(check(no_perm, "demo")
            .1
            .iter()
            .any(|s| s.contains("run-ddev")));
        assert!(safe_relative("wp-includes") && safe_relative(".ddev/config.yaml"));
        assert!(
            !safe_relative("/etc")
                && !safe_relative("../x")
                && !safe_relative("C:\\x")
                && !safe_relative("")
        );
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
