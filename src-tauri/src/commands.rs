//! Commands callable from the UI.

use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::ddev::{self, Action, JobStarted, Project};
use crate::doctor::{self, Check, FixId};
use crate::engine::{self, EngineStatus};
use crate::error::{AppError, AppResult};
use crate::packs::{self, PackEntry};
use crate::paths;
use crate::recommend::{self, Inputs, Recommendation, Usage};
use crate::settings::{self, Settings, SettingsState};
use crate::shell;

fn current_settings(state: &State<SettingsState>) -> Settings {
    state.0.lock().map(|s| s.clone()).unwrap_or_default()
}

fn ddev_binary(state: &State<SettingsState>) -> AppResult<PathBuf> {
    let s = current_settings(state);
    paths::resolve_ddev(s.ddev_path.as_deref()).ok_or(AppError::DdevNotFound)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    os: &'static str,
    arch: &'static str,
    /// False when this desktop has no menu bar / tray support.
    tray_available: bool,
}

#[tauri::command]
pub fn app_info(app: AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        tray_available: shell::tray_available(&app),
    }
}

#[tauri::command]
pub fn get_settings(state: State<SettingsState>) -> Settings {
    current_settings(&state)
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<SettingsState>,
    settings: Settings,
) -> AppResult<Settings> {
    settings::save(&app, &settings)?;
    if let Ok(mut guard) = state.0.lock() {
        *guard = settings.clone();
    }
    shell::apply_visibility(&app, &settings);
    Ok(settings)
}

#[tauri::command]
pub fn export_settings(app: AppHandle, state: State<SettingsState>, path: String) -> AppResult<()> {
    let version = app.package_info().version.to_string();
    settings::export_to(&PathBuf::from(path), &current_settings(&state), &version)
}

#[tauri::command]
pub fn import_settings(
    app: AppHandle,
    state: State<SettingsState>,
    path: String,
) -> AppResult<Settings> {
    let imported = settings::import_from(&PathBuf::from(path))?;
    update_settings(app, state, imported)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DdevInfo {
    path: Option<String>,
    version: Option<serde_json::Value>,
    problem: Option<String>,
}

#[tauri::command]
pub async fn ddev_info(state: State<'_, SettingsState>) -> AppResult<DdevInfo> {
    let Ok(bin) = ddev_binary(&state) else {
        return Ok(DdevInfo {
            path: None,
            version: None,
            problem: Some(AppError::DdevNotFound.to_string()),
        });
    };
    match ddev::version(&bin).await {
        Ok(v) => Ok(DdevInfo {
            path: Some(bin.display().to_string()),
            version: Some(v),
            problem: None,
        }),
        Err(e) => Ok(DdevInfo {
            path: Some(bin.display().to_string()),
            version: None,
            problem: Some(e.to_string()),
        }),
    }
}

#[tauri::command]
pub async fn engine_status() -> EngineStatus {
    engine::status().await
}

/// Which engine Portside would suggest on this computer (brief §4.0).
#[tauri::command]
pub async fn engine_recommendation(usage: Option<Usage>) -> Recommendation {
    let status = engine::status().await;
    let ram_gb = tokio::task::spawn_blocking(recommend::total_ram_gb)
        .await
        .ok()
        .flatten();
    recommend::recommend(&Inputs {
        os: std::env::consts::OS.to_string(),
        providers: status.providers_installed,
        engine_running: status.running,
        context: status.context,
        ram_gb,
        usage: usage.unwrap_or_default(),
    })
}

#[tauri::command]
pub async fn list_projects(state: State<'_, SettingsState>) -> AppResult<Vec<Project>> {
    let bin = ddev_binary(&state)?;
    ddev::list(&bin).await
}

/// Async so the child process is spawned inside the async runtime.
#[tauri::command]
pub async fn run_action(
    app: AppHandle,
    state: State<'_, SettingsState>,
    action: Action,
    project: Option<String>,
) -> AppResult<JobStarted> {
    let bin = ddev_binary(&state)?;
    let args = action.args(project.as_deref())?;
    ddev::spawn_job(&app, bin, args)
}

/// The terminal command equivalent to an action ("Copy as DDEV command").
#[tauri::command]
pub fn command_preview(action: Action, project: Option<String>) -> AppResult<String> {
    Ok(ddev::command_preview(&action.args(project.as_deref())?))
}

/// Open a project folder in the system file manager. Only folders that DDEV
/// reports as project roots can be opened this way.
#[tauri::command]
pub async fn open_project_folder(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<()> {
    ddev::validate_project_name(&name)?;
    let bin = ddev_binary(&state)?;
    let project = ddev::list(&bin)
        .await?
        .into_iter()
        .find(|p| p.name == name)
        .ok_or_else(|| AppError::InvalidProjectName(name.clone()))?;
    app.opener()
        .open_path(project.approot, None::<&str>)
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))
}

fn packs_dir(app: &AppHandle) -> AppResult<PathBuf> {
    Ok(app.path().app_data_dir()?.join("packs"))
}

/// Built-in and user Packs, with problems and on/off state.
#[tauri::command]
pub fn list_packs(app: AppHandle, state: State<SettingsState>) -> AppResult<Vec<PackEntry>> {
    let dir = packs_dir(&app)?;
    Ok(packs::list(
        Some(&dir),
        &current_settings(&state).enabled_packs,
    ))
}

/// Switch a Pack on or off. Only valid Packs can be switched on.
#[tauri::command]
pub fn set_pack_enabled(
    app: AppHandle,
    state: State<SettingsState>,
    id: String,
    enabled: bool,
) -> AppResult<Vec<PackEntry>> {
    let mut settings = current_settings(&state);
    if enabled {
        let dir = packs_dir(&app)?;
        let all = packs::list(Some(&dir), &[]);
        let pack = all.iter().find(|p| p.folder == id).ok_or_else(|| {
            AppError::InvalidSettings(format!("There's no Pack called \"{id}\"."))
        })?;
        if let Some(problem) = pack.problems.first() {
            return Err(AppError::InvalidSettings(format!(
                "This Pack can't be switched on: {problem}"
            )));
        }
        if !settings.enabled_packs.contains(&id) {
            settings.enabled_packs.push(id);
        }
    } else {
        settings.enabled_packs.retain(|p| p != &id);
    }
    settings::save(&app, &settings)?;
    if let Ok(mut guard) = state.0.lock() {
        *guard = settings.clone();
    }
    list_packs(app, state)
}

/// Open (creating if needed) the folder where personal Packs go.
#[tauri::command]
pub fn open_packs_folder(app: AppHandle) -> AppResult<()> {
    let dir = packs_dir(&app)?;
    std::fs::create_dir_all(&dir)?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))
}

/// Run every health check.
#[tauri::command]
pub async fn run_doctor(state: State<'_, SettingsState>) -> AppResult<Vec<Check>> {
    let settings = current_settings(&state);
    Ok(doctor::run(settings.ddev_path.as_deref()).await)
}

/// Run a fix the person chose. Returns a message to show them.
#[tauri::command]
pub async fn apply_fix(state: State<'_, SettingsState>, fix: FixId) -> AppResult<String> {
    let settings = current_settings(&state);
    doctor::apply(fix, settings.ddev_path.as_deref()).await
}
