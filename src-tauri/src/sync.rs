//! Settings sync between the person's own computers, through a folder their
//! cloud storage already keeps in step (iCloud Drive, Dropbox, OneDrive,
//! Google Drive, a network share). Portside runs no server.
//!
//! One file, `portside-sync.json`, holds Portside's settings, site notes and
//! server details, encrypted with a passphrase only the person knows
//! (Argon2id key, XChaCha20-Poly1305). Passwords, site logins and licence
//! keys never sync: they stay in each computer's keychain. Folders that only
//! make sense on one computer (sites folder, backups folder, DDEV location)
//! stay local.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use argon2::Argon2;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};

use crate::error::{AppError, AppResult};
use crate::scratch::Server;
use crate::settings::{Settings, SettingsState};
use crate::sites::{Logins, SiteLogin, SiteNotes};

pub const FILE_NAME: &str = "portside-sync.json";
const MARKER: &str = "sync";
const SCHEMA_VERSION: u32 = 1;
const PASSPHRASE_KEY: &str = "sync:passphrase";
pub const EVENT_SYNCED: &str = "sync://applied";
pub const MIN_PASSPHRASE: usize = 10;

/// What syncs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Shared {
    pub settings: Settings,
    pub notes: BTreeMap<String, String>,
    pub servers: BTreeMap<String, Vec<Server>>,
}

impl Shared {
    fn hash(&self) -> String {
        let text = serde_json::to_string(self).unwrap_or_default();
        hex(&Sha256::digest(text.as_bytes()))
    }

    /// Local changes and another computer's changes together: settings
    /// from the newer file, notes and servers from both (this computer's
    /// version wins where both changed the same site).
    fn merged_with(&self, remote: &Shared) -> Shared {
        let mut notes = remote.notes.clone();
        notes.extend(self.notes.clone());
        let mut servers = remote.servers.clone();
        servers.extend(self.servers.clone());
        Shared {
            settings: remote.settings.clone(),
            notes,
            servers,
        }
    }
}

/// The file in the sync folder.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncFile {
    portside: String,
    schema_version: u32,
    device: String,
    device_name: String,
    /// Seconds since 1970.
    updated_at: u64,
    salt: String,
    nonce: String,
    data: String,
}

/// This computer's own sync bookkeeping (in Portside's data folder).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct State {
    device: String,
    /// `updatedAt` of the newest sync file this computer has seen.
    last_seen: u64,
    /// What this computer last wrote or applied, to spot local changes.
    last_hash: String,
    /// When sync last ran without a problem (seconds since 1970).
    last_ok: u64,
    last_from: String,
    last_problem: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub folder: Option<String>,
    pub has_passphrase: bool,
    pub last_ok: u64,
    /// The computer whose changes were last applied here, if any.
    pub last_from: String,
    pub problem: String,
    pub this_device: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub applied: bool,
    pub written: bool,
    pub from_device: String,
}

static RUNNING: Mutex<()> = Mutex::new(());

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

fn key_from(passphrase: &str, salt: &[u8]) -> AppResult<[u8; 32]> {
    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|_| AppError::InvalidSettings("Portside couldn't use that passphrase.".into()))?;
    Ok(key)
}

fn random<const N: usize>() -> AppResult<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|_| {
        AppError::InvalidSettings("Portside couldn't get random numbers for encryption.".into())
    })?;
    Ok(b)
}

fn seal(shared: &Shared, passphrase: &str) -> AppResult<(String, String, String)> {
    let salt: [u8; 16] = random()?;
    let nonce: [u8; 24] = random()?;
    let key = key_from(passphrase, &salt)?;
    let cipher = XChaCha20Poly1305::new((&key).into());
    let plain = serde_json::to_vec(shared)?;
    let data = cipher
        .encrypt(XNonce::from_slice(&nonce), plain.as_ref())
        .map_err(|_| {
            AppError::InvalidSettings("Portside couldn't encrypt your settings.".into())
        })?;
    Ok((hex(&salt), hex(&nonce), hex(&data)))
}

const WRONG_PASSPHRASE: &str = "This passphrase doesn't open the sync file in that folder. Use the passphrase you chose on your other computer.";

fn open(file: &SyncFile, passphrase: &str) -> AppResult<Shared> {
    let bad = || {
        AppError::InvalidSettings("The sync file in that folder is damaged. Turn sync off and on again on the computer you trust most.".into())
    };
    let salt = unhex(&file.salt).ok_or_else(bad)?;
    let nonce = unhex(&file.nonce).ok_or_else(bad)?;
    let data = unhex(&file.data).ok_or_else(bad)?;
    if nonce.len() != 24 {
        return Err(bad());
    }
    let key = key_from(passphrase, &salt)?;
    let cipher = XChaCha20Poly1305::new((&key).into());
    let plain = cipher
        .decrypt(XNonce::from_slice(&nonce), data.as_ref())
        .map_err(|_| AppError::InvalidSettings(WRONG_PASSPHRASE.into()))?;
    serde_json::from_slice(&plain).map_err(|_| bad())
}

fn read_file(folder: &Path) -> AppResult<Option<SyncFile>> {
    let path = folder.join(FILE_NAME);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(None);
    };
    let file: SyncFile = serde_json::from_str(&text).map_err(|_| {
        AppError::InvalidSettings(format!(
            "\"{FILE_NAME}\" in the sync folder isn't a Portside sync file."
        ))
    })?;
    if file.portside != MARKER {
        return Err(AppError::InvalidSettings(format!(
            "\"{FILE_NAME}\" in the sync folder isn't a Portside sync file."
        )));
    }
    if file.schema_version > SCHEMA_VERSION {
        return Err(AppError::InvalidSettings(
            "Another computer synced with a newer Portside. Update Portside here to keep syncing."
                .into(),
        ));
    }
    Ok(Some(file))
}

fn write_file(folder: &Path, file: &SyncFile) -> AppResult<()> {
    let tmp = folder.join(format!(".{FILE_NAME}.tmp"));
    std::fs::write(&tmp, serde_json::to_string_pretty(file)?)?;
    std::fs::rename(&tmp, folder.join(FILE_NAME))?;
    Ok(())
}

/// A short, friendly name for this computer, shown on the other one.
pub fn device_name() -> String {
    let os = if cfg!(target_os = "macos") {
        "Mac"
    } else if cfg!(windows) {
        "Windows PC"
    } else {
        "Linux computer"
    };
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| {
            std::process::Command::new("hostname")
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
        })
        .map(|h| h.trim().trim_end_matches(".local").to_string())
        .filter(|h| !h.is_empty() && h.len() < 64);
    match host {
        Some(h) => format!("{os} ({h})"),
        None => os.to_string(),
    }
}

struct Paths {
    data: PathBuf,
}

impl Paths {
    fn state(&self) -> PathBuf {
        self.data.join("sync-state.json")
    }
    fn read_state(&self) -> State {
        let mut s: State = std::fs::read_to_string(self.state())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        if s.device.is_empty() {
            s.device = random::<8>()
                .map(|b| hex(&b))
                .unwrap_or_else(|_| "local".into());
        }
        s
    }
    fn write_state(&self, s: &State) -> AppResult<()> {
        std::fs::create_dir_all(&self.data)?;
        std::fs::write(self.state(), serde_json::to_string_pretty(s)?)?;
        Ok(())
    }
}

fn current(app: &AppHandle) -> Settings {
    app.state::<SettingsState>()
        .0
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

/// What this computer would share now. Local-only settings are reset to
/// their defaults so they never leave this computer.
fn gather(app: &AppHandle, data: &Path) -> AppResult<Shared> {
    let all_servers: BTreeMap<String, Vec<Server>> =
        std::fs::read_to_string(data.join("servers.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
    Ok(Shared {
        settings: current(app).imported_onto(&Settings::default()),
        notes: SiteNotes::new(data).all(),
        servers: all_servers,
    })
}

fn apply(app: &AppHandle, data: &Path, shared: &Shared) -> AppResult<()> {
    let here = current(app);
    let settings = shared.settings.clone().imported_onto(&here);
    settings.validate()?;
    crate::settings::save(app, &settings)?;
    if let Ok(mut guard) = app.state::<SettingsState>().0.lock() {
        *guard = settings.clone();
    }
    crate::shell::apply_visibility(app, &settings);
    std::fs::write(
        data.join("site-notes.json"),
        serde_json::to_string_pretty(&shared.notes)?,
    )?;
    let valid: BTreeMap<String, Vec<Server>> = shared
        .servers
        .iter()
        .map(|(site, list)| {
            let ok = list
                .iter()
                .filter(|s| s.problem().is_none())
                .cloned()
                .collect();
            (site.clone(), ok)
        })
        .collect();
    std::fs::write(
        data.join("servers.json"),
        serde_json::to_string_pretty(&valid)?,
    )?;
    Ok(())
}

pub fn passphrase(data: &Path) -> Option<String> {
    Logins::licences(data)
        .get(PASSPHRASE_KEY)
        .map(|l| l.password)
}

pub fn status(app: &AppHandle) -> AppResult<Status> {
    let data = app.path().app_data_dir()?;
    let paths = Paths { data: data.clone() };
    let state = paths.read_state();
    Ok(Status {
        folder: current(app).sync_folder,
        has_passphrase: Logins::licences(&data).has(PASSPHRASE_KEY),
        last_ok: state.last_ok,
        last_from: state.last_from,
        problem: state.last_problem,
        this_device: device_name(),
    })
}

/// Turn sync on with a folder and passphrase. If the folder already has a
/// sync file (from another computer), the passphrase must open it, and its
/// settings are applied here first.
pub fn turn_on(app: &AppHandle, folder: &str, phrase: &str) -> AppResult<Report> {
    let dir = PathBuf::from(folder);
    if !dir.is_dir() {
        return Err(AppError::InvalidSettings(format!(
            "\"{folder}\" isn't a folder Portside can open."
        )));
    }
    if phrase.chars().count() < MIN_PASSPHRASE {
        return Err(AppError::InvalidSettings(format!(
            "Use a passphrase of at least {MIN_PASSPHRASE} characters. A few words you'll remember works well."
        )));
    }
    if let Some(file) = read_file(&dir)? {
        open(&file, phrase)?;
    }
    let data = app.path().app_data_dir()?;
    Logins::licences(&data).save(
        PASSPHRASE_KEY,
        &SiteLogin {
            user: "sync".into(),
            password: phrase.to_string(),
        },
    )?;
    let mut settings = current(app);
    settings.sync_folder = Some(folder.to_string());
    crate::settings::save(app, &settings)?;
    if let Ok(mut guard) = app.state::<SettingsState>().0.lock() {
        *guard = settings;
    }
    // A fresh start: the first run takes the other computer's file as is.
    let paths = Paths { data };
    let mut state = paths.read_state();
    state.last_seen = 0;
    state.last_hash = String::new();
    paths.write_state(&state)?;
    run(app, true)
}

/// Turn sync off on this computer. The file in the folder stays for the
/// other computers; nothing here changes.
pub fn turn_off(app: &AppHandle) -> AppResult<()> {
    let data = app.path().app_data_dir()?;
    Logins::licences(&data).forget(PASSPHRASE_KEY)?;
    let mut settings = current(app);
    settings.sync_folder = None;
    crate::settings::save(app, &settings)?;
    if let Ok(mut guard) = app.state::<SettingsState>().0.lock() {
        *guard = settings;
    }
    let paths = Paths { data };
    let mut state = paths.read_state();
    state.last_problem = String::new();
    paths.write_state(&state)
}

/// One sync: take newer changes from the folder, then write this
/// computer's changes. `first` takes the folder's settings over this
/// computer's when both exist.
pub fn run(app: &AppHandle, first: bool) -> AppResult<Report> {
    let Ok(_guard) = RUNNING.try_lock() else {
        return Ok(Report::default());
    };
    let data = app.path().app_data_dir()?;
    let paths = Paths { data: data.clone() };
    let mut state = paths.read_state();
    let result = run_inner(app, &data, &mut state, first);
    match &result {
        Ok(_) => {
            state.last_ok = now();
            state.last_problem = String::new();
        }
        Err(e) => state.last_problem = e.to_string(),
    }
    let _ = paths.write_state(&state);
    if let Err(e) = &result {
        log::warn!("settings sync: {e}");
    }
    result
}

fn run_inner(app: &AppHandle, data: &Path, state: &mut State, first: bool) -> AppResult<Report> {
    let Some(folder) = current(app).sync_folder.map(PathBuf::from) else {
        return Ok(Report::default());
    };
    if !folder.is_dir() {
        return Err(AppError::InvalidSettings(
            "The sync folder can't be found. Check that your cloud storage app is running, or choose the folder again."
                .into(),
        ));
    }
    let phrase = passphrase(data).ok_or_else(|| {
        AppError::InvalidSettings("Enter your sync passphrase again to keep syncing.".into())
    })?;
    let mut report = Report::default();
    let local = gather(app, data)?;
    let local_changed = first || local.hash() != state.last_hash;
    if let Some(file) = read_file(&folder)? {
        if file.device != state.device && file.updated_at > state.last_seen {
            let remote = open(&file, &phrase)?;
            // Changes on both computers (or joining with one already
            // set up): keep this computer's notes and servers too.
            let next = if local_changed {
                local.merged_with(&remote)
            } else {
                remote
            };
            apply(app, data, &next)?;
            state.last_from = file.device_name.clone();
            report.applied = true;
            report.from_device = file.device_name.clone();
            log::info!("settings sync: applied changes from {}", file.device_name);
            let _ = app.emit(EVENT_SYNCED, &report);
        }
        state.last_seen = state.last_seen.max(file.updated_at);
    } else {
        state.last_hash = String::new();
    }
    let after = gather(app, data)?;
    let hash = after.hash();
    if hash != state.last_hash {
        let (salt, nonce, data_hex) = seal(&after, &phrase)?;
        let updated_at = now().max(state.last_seen + 1);
        write_file(
            &folder,
            &SyncFile {
                portside: MARKER.into(),
                schema_version: SCHEMA_VERSION,
                device: state.device.clone(),
                device_name: device_name(),
                updated_at,
                salt,
                nonce,
                data: data_hex,
            },
        )?;
        state.last_seen = updated_at;
        report.written = true;
        log::info!("settings sync: wrote this computer's settings");
    }
    state.last_hash = hash;
    Ok(report)
}

/// Sync every few minutes while sync is on (does nothing when it's off).
pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(20)).await;
        loop {
            if current(&app).sync_folder.is_some() {
                let a = app.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || run(&a, false)).await;
            }
            tokio::time::sleep(Duration::from_secs(300)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Shared {
        let mut notes = BTreeMap::new();
        notes.insert("blog".to_string(), "client site".to_string());
        Shared {
            settings: Settings {
                accent: "green".into(),
                ..Default::default()
            },
            notes,
            servers: BTreeMap::new(),
        }
    }

    #[test]
    fn sealed_settings_open_only_with_the_passphrase() {
        let (salt, nonce, data) = seal(&sample(), "correct horse battery").unwrap();
        let file = SyncFile {
            portside: MARKER.into(),
            schema_version: SCHEMA_VERSION,
            device: "a".into(),
            device_name: "Mac".into(),
            updated_at: 1,
            salt,
            nonce,
            data: data.clone(),
        };
        assert!(!data.contains("client site"));
        assert_eq!(open(&file, "correct horse battery").unwrap(), sample());
        let err = open(&file, "wrong passphrase!").unwrap_err().to_string();
        assert!(err.contains("passphrase"));
    }

    #[test]
    fn local_only_settings_never_leave_this_computer() {
        let here = Settings {
            sites_folder: Some("/Users/me/Sites".into()),
            sync_folder: Some("/Users/me/Dropbox".into()),
            auto_backup_folder: Some("/Volumes/Backup".into()),
            ddev_path: Some("/opt/ddev".into()),
            accent: "pink".into(),
            ..Default::default()
        };
        let shared = here.imported_onto(&Settings::default());
        let text = serde_json::to_string(&shared).unwrap();
        assert!(
            !text.contains("/Users/me") && !text.contains("/Volumes") && !text.contains("/opt")
        );
        assert_eq!(shared.accent, "pink");
    }

    #[test]
    fn merge_keeps_both_computers_notes() {
        let mut remote = sample();
        remote
            .notes
            .insert("shop".into(), "from the other computer".into());
        remote.settings.accent = "purple".into();
        let mut local = sample();
        local.notes.insert("blog".into(), "edited here".into());
        let m = local.merged_with(&remote);
        assert_eq!(m.notes["blog"], "edited here");
        assert_eq!(m.notes["shop"], "from the other computer");
        assert_eq!(m.settings.accent, "purple");
    }

    #[test]
    fn hex_round_trip() {
        assert_eq!(unhex(&hex(&[0, 15, 255])).unwrap(), vec![0, 15, 255]);
        assert!(unhex("abc").is_none());
        assert!(unhex("zz").is_none());
    }
}
