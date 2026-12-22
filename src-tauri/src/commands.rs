//! Commands callable from the UI.

use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::ddev::{self, Action, JobStarted, Project};
use crate::doctor::{self, Check, FixId};
use crate::engine::{self, EngineStatus};
use crate::error::{AppError, AppResult};
use crate::logs::{self, LogService, LogStreams};
use crate::packs::{self, PackEntry, StarterDef, StarterInfo};
use crate::paths;
use crate::recommend::{self, Inputs, Recommendation, Usage};
use crate::settings::{self, Settings, SettingsState};
use crate::shell;
use crate::sites::{self, BasicKind, Logins, SiteLogin};
use std::collections::BTreeMap;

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
    /// Development sandbox is on (DDEV settings kept separate).
    sandbox: bool,
    /// Where Portside writes its log files.
    log_dir: String,
    /// "development" or "release".
    build: &'static str,
}

#[tauri::command]
pub fn app_info(app: AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        tray_available: shell::tray_available(&app),
        sandbox: crate::devmode::sandbox_home().is_some(),
        log_dir: app
            .path()
            .app_log_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        build: if cfg!(debug_assertions) {
            "development"
        } else {
            "release"
        },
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

/// Which engine Portside would suggest on this computer.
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
    let mut projects = ddev::list(&bin).await?;
    // In the sandbox, DDEV still reports the developer's own *running*
    // sites (it finds them in Docker). Show only the sandbox's own.
    if let Some(own) = crate::devmode::sandbox_projects() {
        projects.retain(|p| own.contains(&p.name));
    }
    Ok(projects)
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
    let args = sandboxed(action.args(project.as_deref())?);
    ddev::spawn_job(&app, bin, args)
}

/// In the sandbox, "Power off" would stop every DDEV site on the computer,
/// including the developer's own. Stop only the sandbox's sites instead.
fn sandboxed(args: Vec<String>) -> Vec<String> {
    if crate::devmode::sandbox_home().is_some()
        && args.first().map(String::as_str) == Some("poweroff")
    {
        log::info!("Sandbox: power off replaced with stop --all");
        return vec!["stop".into(), "--all".into()];
    }
    args
}

/// The terminal command equivalent to an action ("Copy as DDEV command").
#[tauri::command]
pub fn command_preview(action: Action, project: Option<String>) -> AppResult<String> {
    Ok(ddev::command_preview(&sandboxed(
        action.args(project.as_deref())?,
    )))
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
pub async fn apply_fix(
    app: AppHandle,
    state: State<'_, SettingsState>,
    fix: FixId,
) -> AppResult<String> {
    let settings = current_settings(&state);
    doctor::apply(&app, fix, settings.ddev_path.as_deref()).await
}

fn effective_sites_folder(settings: &Settings) -> PathBuf {
    settings
        .sites_folder
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(sites::default_sites_folder)
}

/// Where new sites will be created.
#[tauri::command]
pub fn sites_folder(state: State<SettingsState>) -> String {
    effective_sites_folder(&current_settings(&state))
        .display()
        .to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteCreated {
    job: JobStarted,
    folder: String,
    login: Option<SiteLogin>,
}

/// What a new site is made from: a basic kind, or "<pack>/<starter>".
enum Template {
    Basic(BasicKind),
    Starter(StarterDef),
}

fn resolve_template(app: &AppHandle, settings: &Settings, template: &str) -> AppResult<Template> {
    match template {
        "php" => Ok(Template::Basic(BasicKind::Php)),
        "static" => Ok(Template::Basic(BasicKind::Static)),
        key => {
            let dir = packs_dir(app)?;
            packs::find_starter(Some(&dir), &settings.enabled_packs, key)
                .map(Template::Starter)
                .ok_or_else(|| {
                    AppError::InvalidSettings(
                        "That starter isn't available. Switch on its Pack in Settings.".into(),
                    )
                })
        }
    }
}

fn plan_for(
    template: &Template,
    name: &str,
    dir: &std::path::Path,
    login: Option<&SiteLogin>,
) -> Vec<ddev::Step> {
    match template {
        Template::Basic(_) => sites::plan_basic(name, dir),
        Template::Starter(st) => sites::plan_starter(st, name, dir, login),
    }
}

/// Starters from Packs, for the New site dialog.
#[tauri::command]
pub fn list_starters(app: AppHandle, state: State<SettingsState>) -> AppResult<Vec<StarterInfo>> {
    let dir = packs_dir(&app)?;
    Ok(packs::starters(
        Some(&dir),
        &current_settings(&state).enabled_packs,
    ))
}

/// Admin paths by project type, from switched-on Packs.
#[tauri::command]
pub fn admin_links(
    app: AppHandle,
    state: State<SettingsState>,
) -> AppResult<BTreeMap<String, String>> {
    let dir = packs_dir(&app)?;
    Ok(packs::admin_links(
        Some(&dir),
        &current_settings(&state).enabled_packs,
    ))
}

/// Create a new site and start it. Checks run before anything is written.
#[tauri::command]
pub async fn create_site(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    template: String,
    parent: Option<String>,
) -> AppResult<SiteCreated> {
    let settings = current_settings(&state);
    sites::validate_new_name(&name)?;
    let tpl = resolve_template(&app, &settings, &template)?;
    let bin = ddev_binary(&state)?;
    if ddev::list(&bin).await?.iter().any(|p| p.name == name) {
        return Err(AppError::InvalidSettings(format!(
            "You already have a site called \"{name}\". Pick another name."
        )));
    }
    let parent = parent
        .map(PathBuf::from)
        .unwrap_or_else(|| effective_sites_folder(&settings));
    let dir = sites::prepare_folder(&parent, &name)?;
    if let Template::Basic(kind) = tpl {
        let (file, contents) = sites::starter_file(kind, &name);
        std::fs::write(dir.join(file), contents)?;
    }
    let login = match &tpl {
        Template::Starter(st) if st.login => {
            let login = SiteLogin {
                user: sites::ADMIN_USER.into(),
                password: sites::generate_password(),
            };
            // Saved first, so the login is never lost even if a later step fails.
            Logins::new(&app.path().app_data_dir()?).save(&name, &login)?;
            Some(login)
        }
        _ => None,
    };
    let steps = plan_for(&tpl, &name, &dir, login.as_ref());
    let preview = sites::preview(&steps, login.as_ref().map(|l| l.password.as_str()));
    let job = ddev::spawn_steps(&app, bin, steps, preview)?;
    Ok(SiteCreated {
        job,
        folder: dir.display().to_string(),
        login,
    })
}

/// Add a folder as a site: set it up if needed, then start it.
#[tauri::command]
pub async fn add_existing_site(
    app: AppHandle,
    state: State<'_, SettingsState>,
    folder: String,
) -> AppResult<JobStarted> {
    let dir = PathBuf::from(&folder);
    if !dir.is_dir() {
        return Err(AppError::InvalidSettings(format!(
            "\"{folder}\" isn't a folder Portside can open."
        )));
    }
    let bin = ddev_binary(&state)?;
    let steps = sites::plan_existing(&dir);
    let preview = sites::preview(&steps, None);
    ddev::spawn_steps(&app, bin, steps, preview)
}

/// The saved admin login for a site Portside created, if any.
#[tauri::command]
pub fn site_login(app: AppHandle, name: String) -> AppResult<Option<SiteLogin>> {
    Ok(Logins::new(&app.path().app_data_dir()?).get(&name))
}

/// Finish setting up a new site after a failed step (the Try again button).
#[tauri::command]
pub async fn resume_site(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    template: String,
    folder: String,
) -> AppResult<JobStarted> {
    let settings = current_settings(&state);
    sites::validate_new_name(&name)?;
    let dir = PathBuf::from(&folder);
    if !dir.is_dir() {
        return Err(AppError::InvalidSettings(format!(
            "The folder for \"{name}\" is missing. Create the site again."
        )));
    }
    let tpl = resolve_template(&app, &settings, &template)?;
    let login = Logins::new(&app.path().app_data_dir()?).get(&name);
    let steps = sites::resume(plan_for(&tpl, &name, &dir, login.as_ref()), &dir);
    let bin = ddev_binary(&state)?;
    let preview = sites::preview(&steps, login.as_ref().map(|l| l.password.as_str()));
    ddev::spawn_steps(&app, bin, steps, preview)
}

/// Follow a site's logs. Lines arrive as `logs://line` events.
#[tauri::command]
pub async fn start_logs(
    app: AppHandle,
    state: State<'_, SettingsState>,
    streams: State<'_, LogStreams>,
    name: String,
    service: LogService,
) -> AppResult<u64> {
    let bin = ddev_binary(&state)?;
    streams.start(&app, &bin, logs::args(&name, service)?)
}

#[tauri::command]
pub fn stop_logs(streams: State<LogStreams>, stream_id: u64) {
    streams.stop(stream_id);
}

/// Remove a site from DDEV. Its files stay where they are.
#[tauri::command]
pub async fn remove_site(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    keep_backup: bool,
) -> AppResult<JobStarted> {
    let bin = ddev_binary(&state)?;
    ddev::spawn_job(&app, bin, logs::remove_args(&name, keep_backup)?)
}

/// Open the folder that holds Portside's log files.
#[tauri::command]
pub fn open_logs_folder(app: AppHandle) -> AppResult<()> {
    let dir = app.path().app_log_dir()?;
    std::fs::create_dir_all(&dir)?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))
}

/// A plain-text report to copy and send when asking for help: versions,
/// health checks, settings and the most recent log lines. Holds no
/// passwords (site logins are never included).
#[tauri::command]
pub async fn diagnostics(
    app: AppHandle,
    state: State<'_, SettingsState>,
) -> AppResult<Diagnostics> {
    let settings = current_settings(&state);
    let info = app_info(app.clone());
    let checks = doctor::run(settings.ddev_path.as_deref()).await;
    let ddev = match ddev_binary(&state) {
        Ok(bin) => ddev::version(&bin)
            .await
            .map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())
            .unwrap_or_else(|e| e.to_string()),
        Err(e) => e.to_string(),
    };
    let mut out = String::new();
    out.push_str("# Portside diagnostics\n\n");
    out.push_str(&format!(
        "Portside {} ({} build) on {} {}\nSandbox: {}\nLogs: {}\n\n",
        info.version,
        info.build,
        info.os,
        info.arch,
        crate::devmode::sandbox_home()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "off".into()),
        info.log_dir
    ));
    out.push_str("## Health\n");
    for c in &checks {
        out.push_str(&format!("- [{:?}] {}: {}\n", c.level, c.title, c.detail));
    }
    out.push_str("\n## DDEV\n");
    out.push_str(&ddev);
    out.push_str("\n\n## Settings\n");
    out.push_str(&serde_json::to_string_pretty(&settings).unwrap_or_default());
    out.push_str("\n\n## Recent log\n");
    if let Ok(dir) = app.path().app_log_dir() {
        out.push_str(&crate::devmode::tail(&dir.join("portside.log"), 200));
    }
    out.push('\n');
    // Also saved as a file next to the logs, ready to attach to a report.
    let dir = app.path().app_log_dir()?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("portside-diagnostics.txt");
    std::fs::write(&path, &out)?;
    log::info!("diagnostics saved to {}", path.display());
    Ok(Diagnostics {
        path: path.display().to_string(),
        text: out,
    })
}

#[derive(Serialize)]
pub struct Diagnostics {
    path: String,
    text: String,
}

/// Errors from the window, so they end up in the same log file.
#[tauri::command]
pub fn frontend_log(message: String) {
    let short: String = message.chars().take(2000).collect();
    log::warn!("window: {short}");
}
