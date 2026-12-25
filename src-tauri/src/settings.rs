//! App settings: load/save, validation, export/import.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

use crate::error::{AppError, AppResult};

pub const SCHEMA_VERSION: u32 = 1;

/// How much the app shows. No feature is Pro-only: Pro changes what is
/// shown first (commands, raw output, a denser layout), not what's possible.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Simple,
    Pro,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follow the operating system's light/dark setting (default).
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum CloseBehaviour {
    /// Closing the window keeps Portside running in the menu bar / tray.
    #[default]
    KeepRunning,
    /// Closing the window quits Portside.
    Quit,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub theme: Theme,
    pub mode: Mode,
    /// Show the icon in the macOS menu bar / Windows & Linux system tray.
    pub show_tray_icon: bool,
    /// Show the app in the macOS Dock / Windows & Linux taskbar.
    pub show_in_taskbar: bool,
    pub close_behaviour: CloseBehaviour,
    /// Optional explicit path to the `ddev` binary.
    pub ddev_path: Option<String>,
    /// Check GitHub Releases for updates on launch.
    pub check_updates_on_launch: bool,
    /// Receive pre-release (beta/alpha) builds.
    pub prerelease_updates: bool,
    /// Keep DDEV settings and the site list separate from your own DDEV
    /// setup. Empty means on for development builds, off for releases.
    /// Takes effect after a restart.
    pub sandbox_ddev: Option<bool>,
    /// First-run setup has been finished or skipped.
    pub onboarded: bool,
    /// The short tour after setup has been seen or skipped.
    pub tour_done: bool,
    /// Folder for new sites. Empty means `~/Sites`.
    pub sites_folder: Option<String>,
    /// Ids of Packs the person has switched on. Empty by default.
    pub enabled_packs: Vec<String>,
    /// Use Portside's built-in engine instead of a Docker app: on Windows,
    /// Docker Engine in its own WSL system; on macOS (experimental), Docker
    /// in a Lima virtual machine.
    pub builtin_engine: bool,
    /// Folders kept in sync: sites found in them are added by themselves,
    /// and sites whose folder is gone are taken off the list.
    pub watched_folders: Vec<String>,
    /// Browser for sites (an id from apps.rs). Empty means the system's
    /// default browser.
    pub browser: Option<String>,
    /// Code editor for "Open in editor" (an id from apps.rs). Empty means
    /// the first one found.
    pub editor: Option<String>,
    /// Browser per site (site name to browser id), overriding `browser`.
    pub site_browsers: std::collections::BTreeMap<String, String>,
    /// Domain for new sites, e.g. "local" for blog.local. Empty means
    /// DDEV's own (ddev.site). Existing sites keep theirs.
    pub site_domain: Option<String>,
    /// Accent colour: one of ACCENTS.
    pub accent: String,
    /// The person's own CSS, applied after Portside's (theming tokens).
    pub custom_css: String,
    /// How many of Portside's automatic "before" snapshots to keep per
    /// site. 0 keeps them all (the default).
    pub keep_auto_snapshots: u32,
    /// Take a database snapshot when stopping a site (off by default).
    pub snapshot_on_stop: bool,
    /// Sites shown first in the list and the tray menu.
    pub pinned_sites: Vec<String>,
    /// Folder for automatic backups of running sites. Empty means off.
    pub auto_backup_folder: Option<String>,
    /// Days between automatic backups of each site (1 to 30).
    pub auto_backup_days: u32,
    /// Automatic backups kept per site in that folder (1 to 50).
    pub auto_backup_keep: u32,
    /// Settings sync: a folder the person's own cloud storage keeps in step
    /// between computers (iCloud Drive, Dropbox, OneDrive, Google Drive,
    /// a network share). None = sync off.
    pub sync_folder: Option<String>,
    /// Show the Docker page (containers and volumes) in the sidebar.
    pub show_docker: bool,
    /// Pause running sites with no web traffic for this many minutes
    /// (0 = never; 15 to 480).
    pub pause_idle_minutes: u32,
}

/// Accent colours Portside ships (see tokens.css).
pub const ACCENTS: &[&str] = &["blue", "green", "orange", "pink", "purple", "slate"];

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            mode: Mode::Simple,
            show_tray_icon: true,
            show_in_taskbar: true,
            close_behaviour: CloseBehaviour::KeepRunning,
            ddev_path: None,
            check_updates_on_launch: true,
            prerelease_updates: false,
            sandbox_ddev: None,
            onboarded: false,
            tour_done: false,
            sites_folder: None,
            enabled_packs: Vec::new(),
            builtin_engine: false,
            watched_folders: Vec::new(),
            browser: None,
            editor: None,
            site_browsers: Default::default(),
            site_domain: None,
            accent: "blue".into(),
            custom_css: String::new(),
            keep_auto_snapshots: 0,
            snapshot_on_stop: false,
            pinned_sites: Vec::new(),
            auto_backup_folder: None,
            auto_backup_days: 7,
            auto_backup_keep: 4,
            sync_folder: None,
            show_docker: false,
            pause_idle_minutes: 0,
        }
    }
}

impl Settings {
    /// Rules that keep the app reachable and the settings sane.
    pub fn validate(&self) -> AppResult<()> {
        if !self.show_tray_icon && !self.show_in_taskbar {
            return Err(AppError::InvalidSettings(
                "Portside needs to be visible somewhere: keep either the menu bar/tray icon or the Dock/taskbar icon switched on.".into(),
            ));
        }
        if self.pause_idle_minutes != 0 && !(15..=480).contains(&self.pause_idle_minutes) {
            return Err(AppError::InvalidSettings(
                "Pause idle sites after 15 minutes to 8 hours, or never.".into(),
            ));
        }
        if !ACCENTS.contains(&self.accent.as_str()) {
            return Err(AppError::InvalidSettings(
                "Pick a colour from the list.".into(),
            ));
        }
        if self.custom_css.len() > 50_000 {
            return Err(AppError::InvalidSettings(
                "Custom CSS is limited to 50,000 characters.".into(),
            ));
        }
        if !(1..=30).contains(&self.auto_backup_days) || !(1..=50).contains(&self.auto_backup_keep)
        {
            return Err(AppError::InvalidSettings(
                "Back up every 1 to 30 days, and keep 1 to 50 backups.".into(),
            ));
        }
        if self
            .pinned_sites
            .iter()
            .any(|s| crate::ddev::validate_project_name(s).is_err())
        {
            return Err(AppError::InvalidSettings(
                "A pinned site name isn't valid.".into(),
            ));
        }
        if self.keep_auto_snapshots > 100 {
            return Err(AppError::InvalidSettings(
                "Keep at most 100 automatic snapshots per site.".into(),
            ));
        }
        if let Some(d) = &self.site_domain {
            if !crate::hosts::valid_tld(d) {
                return Err(AppError::InvalidSettings(
                    "Use a domain like local or test: lower case letters, numbers, dashes and dots.".into(),
                ));
            }
        }
        let site_browsers_ok = self.site_browsers.iter().all(|(site, id)| {
            crate::ddev::validate_project_name(site).is_ok()
                && crate::apps::valid_choice(crate::apps::BROWSERS, &Some(id.clone()))
        });
        if !site_browsers_ok
            || !crate::apps::valid_choice(crate::apps::BROWSERS, &self.browser)
            || !crate::apps::valid_choice(crate::apps::EDITORS, &self.editor)
        {
            return Err(AppError::InvalidSettings(
                "Portside doesn't know that browser or editor. Pick one from the list.".into(),
            ));
        }
        Ok(())
    }
}

/// Managed state holding the current settings.
pub struct SettingsState(pub Mutex<Settings>);

fn settings_path(app: &AppHandle) -> AppResult<PathBuf> {
    let dir = app.path().app_config_dir()?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("settings.json"))
}

pub fn load(app: &AppHandle) -> Settings {
    let Ok(path) = settings_path(app) else {
        return Settings::default();
    };
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .filter(|s| s.validate().is_ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, settings: &Settings) -> AppResult<()> {
    settings.validate()?;
    let path = settings_path(app)?;
    write_atomically(&path, &serde_json::to_string_pretty(settings)?)
}

fn write_atomically(path: &Path, contents: &str) -> AppResult<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// The export file format. Versioned so future Portside versions can migrate.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportFile {
    portside: String,
    schema_version: u32,
    app_version: String,
    settings: Settings,
}

const EXPORT_MARKER: &str = "settings-export";

pub fn export_to(path: &Path, settings: &Settings, app_version: &str) -> AppResult<()> {
    let file = ExportFile {
        portside: EXPORT_MARKER.into(),
        schema_version: SCHEMA_VERSION,
        app_version: app_version.into(),
        settings: settings.clone(),
    };
    write_atomically(path, &serde_json::to_string_pretty(&file)?)
}

pub fn import_from(path: &Path) -> AppResult<Settings> {
    let text = std::fs::read_to_string(path)?;
    let file: ExportFile = serde_json::from_str(&text).map_err(|_| AppError::NotASettingsFile)?;
    if file.portside != EXPORT_MARKER {
        return Err(AppError::NotASettingsFile);
    }
    // Future: migrate older schema versions here.
    file.settings.validate()?;
    Ok(file.settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        assert!(Settings::default().validate().is_ok());
    }

    #[test]
    fn cannot_hide_everywhere() {
        let s = Settings {
            show_tray_icon: false,
            show_in_taskbar: false,
            ..Default::default()
        };
        assert!(s.validate().is_err());
    }

    #[test]
    fn unknown_and_missing_fields_fall_back_to_defaults() {
        let s: Settings = serde_json::from_str(r#"{"theme":"dark","futureThing":true}"#).unwrap();
        assert_eq!(s.theme, Theme::Dark);
        assert!(s.show_tray_icon);
    }

    #[test]
    fn export_import_round_trip() {
        let dir = std::env::temp_dir().join(format!("portside-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("export.json");
        let original = Settings {
            theme: Theme::Light,
            show_tray_icon: false,
            ..Default::default()
        };
        export_to(&path, &original, "0.1.0").unwrap();
        assert_eq!(import_from(&path).unwrap(), original);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn import_rejects_other_json() {
        let dir = std::env::temp_dir().join(format!("portside-test2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("other.json");
        std::fs::write(&path, r#"{"hello":"world"}"#).unwrap();
        assert!(matches!(
            import_from(&path),
            Err(AppError::NotASettingsFile)
        ));
        std::fs::remove_dir_all(&dir).ok();
    }
}

impl Settings {
    /// Settings from an export made on another computer, keeping what
    /// only makes sense here: paths, the DDEV sandbox choice, first-run
    /// state and per-site choices.
    pub fn imported_onto(self, here: &Settings) -> Settings {
        Settings {
            ddev_path: here.ddev_path.clone(),
            sandbox_ddev: here.sandbox_ddev,
            onboarded: here.onboarded,
            tour_done: here.tour_done,
            sites_folder: here.sites_folder.clone(),
            builtin_engine: here.builtin_engine,
            watched_folders: here.watched_folders.clone(),
            site_browsers: here.site_browsers.clone(),
            auto_backup_folder: here.auto_backup_folder.clone(),
            sync_folder: here.sync_folder.clone(),
            ..self
        }
    }
}

#[cfg(test)]
mod import_tests {
    use super::*;

    #[test]
    fn import_keeps_local_paths() {
        let here = Settings {
            sites_folder: Some("/here".into()),
            onboarded: true,
            ..Default::default()
        };
        let from = Settings {
            sites_folder: Some("/there".into()),
            accent: "green".into(),
            ..Default::default()
        };
        let next = from.imported_onto(&here);
        assert_eq!(next.sites_folder.as_deref(), Some("/here"));
        assert!(next.onboarded);
        assert_eq!(next.accent, "green");
    }
}
