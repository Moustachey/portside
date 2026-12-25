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
use crate::sites::{self, BasicKind, FoundSite, Logins, SiteLogin};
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

async fn site_names(state: &State<'_, SettingsState>) -> Vec<String> {
    match ddev_binary(state) {
        Ok(bin) => ddev::list(&bin)
            .await
            .map(|l| l.into_iter().map(|p| p.name).collect())
            .unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

/// The optional Docker page: containers and volumes, linked to sites.
#[tauri::command]
pub async fn docker_overview(
    state: State<'_, SettingsState>,
) -> AppResult<crate::dockerview::Overview> {
    let sites = site_names(&state).await;
    Ok(crate::dockerview::overview(&sites).await)
}

#[tauri::command]
pub async fn docker_container_action(
    state: State<'_, SettingsState>,
    id: String,
    action: String,
) -> AppResult<()> {
    let sites = site_names(&state).await;
    let ov = crate::dockerview::overview(&sites).await;
    let c = ov.containers.iter().find(|c| c.id == id).ok_or_else(|| {
        AppError::InvalidSettings("That container has gone. Refresh the list.".into())
    })?;
    crate::dockerview::check_container(c, &action, crate::devmode::sandbox_home().is_some())?;
    crate::dockerview::container_action(&c.id, &action).await
}

#[tauri::command]
pub async fn docker_remove_volume(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<()> {
    let sites = site_names(&state).await;
    let ov = crate::dockerview::overview(&sites).await;
    let v = ov.volumes.iter().find(|v| v.name == name).ok_or_else(|| {
        AppError::InvalidSettings("That volume has gone. Refresh the list.".into())
    })?;
    let mine: std::collections::BTreeSet<String> =
        sites::CreatedSites::new(&app.path().app_data_dir()?)
            .all()
            .into_iter()
            .map(|s| s.name)
            .collect();
    crate::dockerview::check_volume(
        v,
        &sites.into_iter().collect(),
        &mine,
        crate::devmode::sandbox_home().is_some(),
    )?;
    crate::dockerview::remove_volume(&v.name).await
}

/// Settings sync between computers (see sync.rs).
#[tauri::command]
pub fn sync_status(app: AppHandle) -> AppResult<crate::sync::Status> {
    crate::sync::status(&app)
}

#[tauri::command]
pub async fn sync_turn_on(
    app: AppHandle,
    folder: String,
    passphrase: String,
) -> AppResult<crate::sync::Report> {
    tauri::async_runtime::spawn_blocking(move || crate::sync::turn_on(&app, &folder, &passphrase))
        .await
        .map_err(|e| AppError::InvalidSettings(e.to_string()))?
}

#[tauri::command]
pub fn sync_turn_off(app: AppHandle) -> AppResult<()> {
    crate::sync::turn_off(&app)
}

#[tauri::command]
pub async fn sync_now(app: AppHandle) -> AppResult<crate::sync::Report> {
    tauri::async_runtime::spawn_blocking(move || crate::sync::run(&app, false))
        .await
        .map_err(|e| AppError::InvalidSettings(e.to_string()))?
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
    let imported =
        settings::import_from(&PathBuf::from(path))?.imported_onto(&current_settings(&state));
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
    // Matched by name, or by folder when DDEV names a site differently.
    if let Some(own) = crate::devmode::sandbox_projects() {
        let roots = crate::devmode::sandbox_approots();
        let norm = |p: &str| p.trim_end_matches(['/', '\\']).to_lowercase();
        projects
            .retain(|p| own.contains(&p.name) || roots.iter().any(|r| norm(r) == norm(&p.approot)));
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
    // Optional: a database snapshot before stopping one site.
    if let (Action::Stop, Some(name), true) =
        (action, &project, current_settings(&state).snapshot_on_stop)
    {
        if let Ok((p, dir)) = site_folder(&bin, name).await {
            if p.status.to_lowercase().starts_with("running") {
                prune_auto_snapshots(&app, &state, name, &dir);
                let snap = format!("{name}_before-stop_{}", crate::dbtools::now_secs());
                let steps = vec![
                    ddev::Step::new(&["snapshot", &format!("--name={snap}")]).in_dir(&dir),
                    ddev::Step::new(&["stop"]).in_dir(&dir),
                ];
                return start_job(&app, bin, steps);
            }
        }
    }
    let args = sandboxed(action.args(project.as_deref())?);
    ddev::spawn_job(&app, bin, args)
}

/// In the sandbox, "Power off" would stop every DDEV site on the computer,
/// including the developer's own. Stop only the sandbox's sites instead.
fn sandboxed(args: Vec<String>) -> Vec<String> {
    if crate::devmode::sandbox_home().is_none() {
        return args;
    }
    let own = crate::devmode::sandbox_projects().unwrap_or_default();
    let out = sandbox_args(args, &own);
    log::debug!("Sandbox: running ddev {}", out.join(" "));
    out
}

/// In the dev sandbox, group actions must never reach sites outside it.
/// `ddev poweroff`, `start --all` and `stop --all` act on every site Docker
/// knows about, so they are replaced with the sandbox's own sites by name.
/// With no sandbox sites, a harmless `ddev list` runs instead.
fn sandbox_args(args: Vec<String>, own: &[String]) -> Vec<String> {
    let verb = match args.as_slice() {
        [v] if v == "poweroff" => "stop",
        [v, all] if all == "--all" && (v == "start" || v == "stop") => v.as_str(),
        _ => return args,
    };
    if own.is_empty() {
        return vec!["list".into()];
    }
    let mut out = vec![verb.to_string()];
    out.extend(own.iter().cloned());
    out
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

/// Browsers and editors installed on this computer, for Settings.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApps {
    browsers: Vec<crate::apps::Installed>,
    editors: Vec<crate::apps::Installed>,
}

#[tauri::command]
pub async fn installed_apps() -> AppResult<InstalledApps> {
    tauri::async_runtime::spawn_blocking(|| InstalledApps {
        browsers: crate::apps::installed(crate::apps::BROWSERS),
        editors: crate::apps::installed(crate::apps::EDITORS),
    })
    .await
    .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))
}

fn opener_error(e: impl std::fmt::Display) -> AppError {
    log::warn!("couldn't open: {e}");
    AppError::Fix(
        "Portside couldn't open that. Check the browser or editor in Settings, then try again."
            .into(),
    )
}

/// Open a site address in the browser chosen for that site, else the one
/// chosen in Settings, else the system's default browser.
#[tauri::command]
pub fn open_site_url(
    app: AppHandle,
    state: State<SettingsState>,
    url: String,
    site: Option<String>,
) -> AppResult<()> {
    if !crate::apps::is_web_url(&url) {
        return Err(AppError::InvalidSettings(
            "That isn't a web address.".into(),
        ));
    }
    let settings = current_settings(&state);
    let choice = site
        .and_then(|s| settings.site_browsers.get(&s).cloned())
        .or(settings.browser);
    let with = crate::apps::program_for(crate::apps::BROWSERS, choice.as_deref());
    app.opener().open_url(url, with).map_err(opener_error)
}

/// Open a site's folder in the code editor chosen in Settings, or the first
/// one installed.
#[tauri::command]
pub async fn open_in_editor(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<()> {
    let bin = ddev_binary(&state)?;
    let project = find_project(&bin, &name).await?;
    let choice = current_settings(&state).editor;
    let with = crate::apps::program_for(crate::apps::EDITORS, choice.as_deref())
        .or_else(|| crate::apps::first_editor().and_then(crate::apps::locate).map(|p| p.to_string_lossy().into_owned()))
        .ok_or_else(|| {
            AppError::Fix(
                "Portside can't find a code editor. Install one (for example Cursor, Visual Studio Code or Zed), or use Folder instead."
                    .into(),
            )
        })?;
    log::info!("opening {name} in {with}");
    app.opener()
        .open_path(project.approot, Some(with))
        .map_err(opener_error)
}

/// Where a site's files, database, settings, snapshots and mail live.
#[tauri::command]
pub async fn site_details(
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<crate::details::SiteDetails> {
    ddev::validate_project_name(&name)?;
    let bin = ddev_binary(&state)?;
    let out = crate::process::capture_ddev(&bin, &["describe", "-j", &name]).await?;
    let mut d = crate::details::parse_describe(&out.stdout).ok_or_else(|| {
        log::warn!("ddev describe {name} not understood: {}", out.stderr.trim());
        AppError::Fix(format!(
            "Portside couldn't read the details for \"{name}\". Refresh the list and try again."
        ))
    })?;
    if crate::wsl::is_wsl_ddev(&bin) {
        d.folder = crate::wsl::to_windows(&d.folder).display().to_string();
    } else if let Some(docker) = crate::paths::find_executable("docker") {
        let filter = format!("name={name}-");
        if let Ok(v) =
            crate::process::capture(&docker, &["volume", "ls", "-q", "--filter", &filter]).await
        {
            d.database_volume = crate::details::pick_volume(&v.stdout, &name).unwrap_or_default();
        }
    }
    let folder = PathBuf::from(&d.folder);
    tauri::async_runtime::spawn_blocking(move || {
        crate::details::add_local(&mut d, &folder);
        d
    })
    .await
    .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))
}

/// Choose the browser for one site (None: use the one from Settings).
#[tauri::command]
pub fn set_site_browser(
    app: AppHandle,
    state: State<SettingsState>,
    name: String,
    browser: Option<String>,
) -> AppResult<Settings> {
    ddev::validate_project_name(&name)?;
    let mut next = current_settings(&state);
    match browser {
        Some(id) => {
            next.site_browsers.insert(name, id);
        }
        None => {
            next.site_browsers.remove(&name);
        }
    }
    settings::save(&app, &next)?;
    if let Ok(mut guard) = state.0.lock() {
        *guard = next.clone();
    }
    Ok(next)
}

/// What Docker, each site and Portside itself are using. Read only.
#[tauri::command]
pub async fn resources(
    app: AppHandle,
    state: State<'_, SettingsState>,
) -> AppResult<crate::resources::Resources> {
    use crate::resources as res;
    let projects = match ddev_binary(&state) {
        Ok(bin) => ddev::list(&bin).await.unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    let (df, stats) = tokio::join!(
        res::docker(&["system", "df", "--format", "{{json .}}"]),
        res::docker(&[
            "stats",
            "--no-stream",
            "--format",
            "{{.Name}}\t{{.CPUPerc}}\t{{.MemUsage}}"
        ]),
    );
    let mut sites: Vec<res::SiteUse> = projects
        .iter()
        .map(|p| res::SiteUse {
            name: p.name.clone(),
            running: p.status.to_lowercase().starts_with("running"),
            ..Default::default()
        })
        .collect();
    res::add_stats(&stats.unwrap_or_default(), &mut sites);
    let roots: Vec<(String, PathBuf)> = projects
        .iter()
        .map(|p| (p.name.clone(), PathBuf::from(&p.approot)))
        .collect();
    let dirs: Vec<PathBuf> = [app.path().app_data_dir(), app.path().app_local_data_dir()]
        .into_iter()
        .filter_map(Result::ok)
        .collect();
    let (snaps, app_bytes) = tauri::async_runtime::spawn_blocking(move || {
        let snaps: Vec<(String, u64)> = roots
            .iter()
            .map(|(n, r)| (n.clone(), crate::details::snapshots(r).1))
            .collect();
        let mut seen = Vec::new();
        let mut total = 0;
        for d in dirs {
            if !seen.contains(&d) {
                total += res::folder_size(&d);
                seen.push(d);
            }
        }
        (snaps, total)
    })
    .await
    .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?;
    for (name, bytes) in snaps {
        if let Some(s) = sites.iter_mut().find(|s| s.name == name) {
            s.snapshots_bytes = bytes;
        }
    }
    Ok(res::Resources {
        docker: res::parse_df(&df.unwrap_or_default()),
        sites,
        app_bytes,
    })
}

/// The site's folder, from DDEV.
async fn site_folder(bin: &std::path::Path, name: &str) -> AppResult<(Project, PathBuf)> {
    let p = find_project(bin, name).await?;
    let dir = PathBuf::from(&p.approot);
    Ok((p, dir))
}

/// A path DDEV can reach: inside the built-in engine, Windows paths are
/// seen as /mnt/c/... .
fn ddev_path(bin: &std::path::Path, file: &str) -> AppResult<String> {
    if crate::wsl::is_wsl_ddev(bin) {
        crate::wsl::to_linux(std::path::Path::new(file)).ok_or_else(|| {
            AppError::InvalidSettings(
                "Portside can't reach that file from its built-in engine.".into(),
            )
        })
    } else {
        Ok(file.to_string())
    }
}

/// Make room for a new automatic snapshot: delete this site's oldest
/// "before" snapshots past the kept number (0 keeps them all). Only for
/// sites whose snapshots Portside may delete.
fn prune_auto_snapshots(
    app: &AppHandle,
    state: &State<'_, SettingsState>,
    name: &str,
    dir: &std::path::Path,
) {
    let keep = current_settings(state).keep_auto_snapshots as usize;
    if keep == 0 || sandbox_allows(app, name, "pruned").is_err() {
        return;
    }
    let Ok(data) = app.path().app_data_dir() else {
        return;
    };
    let notes = crate::dbtools::Notes::new(&data);
    let list = crate::dbtools::list(dir, &notes);
    for snap in crate::dbtools::auto_to_prune(&list, keep.saturating_sub(1)) {
        match crate::dbtools::delete(dir, &snap) {
            Ok(_) => {
                notes.set(dir, &snap, "").ok();
                log::info!("removed old automatic snapshot {snap} of {name}");
            }
            Err(e) => log::warn!("couldn't remove {snap}: {e}"),
        }
    }
}

fn start_job(app: &AppHandle, bin: PathBuf, steps: Vec<ddev::Step>) -> AppResult<JobStarted> {
    let preview = sites::preview(&steps, None);
    ddev::spawn_steps(app, bin, steps, preview)
}

#[tauri::command]
pub async fn list_snapshots(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<Vec<crate::dbtools::Snapshot>> {
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let notes = crate::dbtools::Notes::new(&app.path().app_data_dir()?);
    tauri::async_runtime::spawn_blocking(move || crate::dbtools::list(&dir, &notes))
        .await
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))
}

/// Take a snapshot of the database, named from `label` (or the time).
#[tauri::command]
pub async fn take_snapshot(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    label: String,
    note: String,
) -> AppResult<JobStarted> {
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let slug = crate::dbtools::slug(&label);
    let snapshot = if slug.is_empty() {
        format!("{name}_{}", crate::dbtools::now_secs())
    } else {
        slug
    };
    if !crate::dbtools::valid_snapshot_name(&snapshot) {
        return Err(AppError::InvalidSettings(
            "Use letters and numbers for the snapshot name.".into(),
        ));
    }
    let notes = crate::dbtools::Notes::new(&app.path().app_data_dir()?);
    if crate::dbtools::list(&dir, &notes)
        .iter()
        .any(|s| s.name == snapshot)
    {
        return Err(AppError::InvalidSettings(format!(
            "There's already a snapshot called \"{snapshot}\". Pick another name."
        )));
    }
    notes.set(&dir, &snapshot, &note)?;
    log::info!("snapshot {snapshot} of {name}");
    start_job(&app, bin, crate::dbtools::take_steps(&dir, &snapshot))
}

/// Put a snapshot back, saving the current database first if asked.
#[tauri::command]
pub async fn restore_snapshot(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    snapshot: String,
    save_first: bool,
) -> AppResult<JobStarted> {
    if !crate::dbtools::valid_snapshot_name(&snapshot) {
        return Err(AppError::InvalidSettings(
            "That snapshot name isn't valid.".into(),
        ));
    }
    sandbox_allows(&app, &name, "restored")?;
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    if save_first {
        prune_auto_snapshots(&app, &state, &name, &dir);
    }
    let first = save_first.then(|| format!("{name}_before-restore_{}", crate::dbtools::now_secs()));
    log::info!("restoring {snapshot} into {name}");
    start_job(
        &app,
        bin,
        crate::dbtools::restore_steps(&dir, &snapshot, first.as_deref()),
    )
}

/// Delete a snapshot's files for good (the UI confirms first).
#[tauri::command]
pub async fn delete_snapshot(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    snapshot: String,
) -> AppResult<usize> {
    sandbox_allows(&app, &name, "have snapshots deleted")?;
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let removed = crate::dbtools::delete(&dir, &snapshot)?;
    crate::dbtools::Notes::new(&app.path().app_data_dir()?).set(&dir, &snapshot, "")?;
    log::info!("deleted snapshot {snapshot} of {name} ({removed} entries)");
    Ok(removed)
}

#[tauri::command]
pub async fn set_snapshot_note(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    snapshot: String,
    note: String,
) -> AppResult<()> {
    if !crate::dbtools::valid_snapshot_name(&snapshot) {
        return Err(AppError::InvalidSettings(
            "That snapshot name isn't valid.".into(),
        ));
    }
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    crate::dbtools::Notes::new(&app.path().app_data_dir()?).set(&dir, &snapshot, &note)
}

/// Save the database to a file the person picked.
#[tauri::command]
pub async fn export_database(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    file: String,
) -> AppResult<JobStarted> {
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let target = ddev_path(&bin, &file)?;
    log::info!("exporting the database of {name}");
    start_job(&app, bin, crate::dbtools::export_steps(&dir, &target))
}

/// Replace the database with a file, after a snapshot if asked.
#[tauri::command]
pub async fn import_database(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    file: String,
    save_first: bool,
) -> AppResult<JobStarted> {
    if !crate::dbtools::importable(&file) || !std::path::Path::new(&file).is_file() {
        return Err(AppError::InvalidSettings(
            "Pick a database file: .sql, .sql.gz, .zip or a similar archive.".into(),
        ));
    }
    sandbox_allows(&app, &name, "given a new database")?;
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let source = ddev_path(&bin, &file)?;
    if save_first {
        prune_auto_snapshots(&app, &state, &name, &dir);
    }
    let first = save_first.then(|| format!("{name}_before-import_{}", crate::dbtools::now_secs()));
    log::info!("importing a database into {name}");
    start_job(
        &app,
        bin,
        crate::dbtools::import_steps(&dir, &source, first.as_deref()),
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigChoices {
    php_versions: Vec<&'static str>,
    webservers: Vec<&'static str>,
    node_versions: Vec<&'static str>,
}

#[tauri::command]
pub fn site_config_choices() -> ConfigChoices {
    ConfigChoices {
        php_versions: crate::dbtools::PHP_VERSIONS.to_vec(),
        webservers: crate::dbtools::WEBSERVERS.to_vec(),
        node_versions: crate::dbtools::NODE_VERSIONS.to_vec(),
    }
}

/// A site's current settings: PHP and web server as DDEV reports them,
/// the rest from its config.yaml.
async fn current_config(
    bin: &std::path::Path,
    name: &str,
    dir: &std::path::Path,
) -> AppResult<crate::dbtools::SiteConfig> {
    let yaml = std::fs::read_to_string(dir.join(".ddev").join("config.yaml")).unwrap_or_default();
    let mut c = crate::dbtools::read_config(&yaml);
    let out = crate::process::capture_ddev(bin, &["describe", "-j", name]).await?;
    if let Some(d) = crate::details::parse_describe(&out.stdout) {
        c.php = d.php_version;
        c.webserver = d.webserver;
    }
    Ok(c)
}

#[tauri::command]
pub async fn site_config(
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<crate::dbtools::SiteConfig> {
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    current_config(&bin, &name, &dir).await
}

/// Change a site's settings (only what changed) and restart it if running.
/// New addresses outside ddev.site get a hosts line first.
#[tauri::command]
pub async fn set_site_config(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    config: crate::dbtools::SiteConfig,
) -> AppResult<JobStarted> {
    let mut next = config;
    next.fqdns = next
        .fqdns
        .iter()
        .map(|h| h.trim().to_lowercase())
        .filter(|h| !h.is_empty())
        .collect();
    next.env = next
        .env
        .iter()
        .map(|e| e.trim().to_string())
        .filter(|e| !e.is_empty())
        .collect();
    if let Some(problem) = crate::dbtools::check_change(&next) {
        return Err(AppError::InvalidSettings(problem));
    }
    sandbox_allows(&app, &name, "reconfigured")?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    let now = current_config(&bin, &name, &dir).await?;
    for key in crate::dbtools::changed_keys(&now, &next) {
        if let Some(file) = crate::dbtools::override_for(&dir, key) {
            return Err(AppError::Fix(format!(
                "This site sets {key} in .ddev/{file}, which would undo the change. Change it there instead."
            )));
        }
    }
    let new_hosts: Vec<String> = next
        .fqdns
        .iter()
        .filter(|h| !now.fqdns.contains(h) && !h.ends_with(".ddev.site"))
        .cloned()
        .collect();
    crate::hosts::add(&crate::hosts::missing(&new_hosts).await).await?;
    let running = project.status.to_lowercase().starts_with("running");
    let steps = crate::dbtools::config_steps(&dir, &now, &next, running);
    if steps.is_empty() {
        return Err(AppError::InvalidSettings("Nothing has changed.".into()));
    }
    log::info!(
        "{name}: settings changed ({})",
        crate::dbtools::changed_keys(&now, &next).join(", ")
    );
    start_job(&app, bin, steps)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackSetting {
    id: String,
    label: String,
    hint: String,
    choices: Vec<String>,
    /// What the site has now ("" when it couldn't be read, e.g. stopped).
    current: String,
}

/// Settings that switched-on Packs offer for this site's type, with their
/// current values (read only while the site runs).
#[tauri::command]
pub async fn pack_site_settings(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<Vec<PackSetting>> {
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    let defs = packs::site_settings(
        Some(&packs_dir(&app)?),
        &current_settings(&state).enabled_packs,
        &project.project_type.to_lowercase(),
    );
    let running = project.status.to_lowercase().starts_with("running");
    let mut out = Vec::new();
    for d in defs {
        let mut current = String::new();
        if running {
            let run = crate::process::ddev_command(&bin, Some(&dir))
                .args(&d.read)
                .output();
            if let Ok(Ok(o)) = tokio::time::timeout(std::time::Duration::from_secs(30), run).await {
                if o.status.success() {
                    current = d.current(&crate::process::decode(&o.stdout));
                }
            }
        }
        out.push(PackSetting {
            id: d.id,
            label: d.label,
            hint: d.hint,
            choices: d.choices,
            current,
        });
    }
    Ok(out)
}

/// Change a Pack setting on a site (one of its choices only).
#[tauri::command]
pub async fn apply_pack_setting(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    id: String,
    value: String,
) -> AppResult<JobStarted> {
    sandbox_allows(&app, &name, "reconfigured")?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    let def = packs::site_settings(
        Some(&packs_dir(&app)?),
        &current_settings(&state).enabled_packs,
        &project.project_type.to_lowercase(),
    )
    .into_iter()
    .find(|d| d.id == id)
    .ok_or_else(|| {
        AppError::InvalidSettings("That setting isn't available for this site.".into())
    })?;
    if !def.choices.contains(&value) || !packs::safe_value(&value) {
        return Err(AppError::InvalidSettings(
            "Pick a value from the list.".into(),
        ));
    }
    let args = def.apply_for(&value);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let steps = vec![
        ddev::Step::new(&["start", "-y"]).in_dir(&dir),
        ddev::Step::new(&refs).in_dir(&dir),
    ];
    log::info!("{name}: {id} set to {value}");
    start_job(&app, bin, steps)
}

/// Is Xdebug on for this site? Only known while it runs.
#[tauri::command]
pub async fn xdebug_status(state: State<'_, SettingsState>, name: String) -> AppResult<bool> {
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    if !project.status.to_lowercase().starts_with("running") {
        return Ok(false);
    }
    let run = crate::process::ddev_command(&bin, Some(&dir))
        .args(["xdebug", "status"])
        .output();
    match tokio::time::timeout(std::time::Duration::from_secs(30), run).await {
        Ok(Ok(o)) => {
            let text = crate::process::decode(&o.stdout).to_lowercase();
            Ok(text.contains("enabled") && !text.contains("disabled"))
        }
        _ => Ok(false),
    }
}

/// Turn Xdebug on or off (until the site restarts).
#[tauri::command]
pub async fn set_xdebug(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    on: bool,
) -> AppResult<JobStarted> {
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let steps = vec![
        ddev::Step::new(&["start", "-y"]).in_dir(&dir),
        ddev::Step::new(&["xdebug", if on { "on" } else { "off" }]).in_dir(&dir),
    ];
    start_job(&app, bin, steps)
}

async fn ddev_json(
    bin: &std::path::Path,
    dir: Option<&std::path::Path>,
    args: &[&str],
) -> AppResult<String> {
    let run = crate::process::ddev_command(bin, dir).args(args).output();
    match tokio::time::timeout(std::time::Duration::from_secs(60), run).await {
        Ok(Ok(o)) => Ok(crate::process::decode(&o.stdout)),
        Ok(Err(e)) => Err(AppError::Io(e)),
        Err(_) => Err(AppError::Fix(
            "DDEV took too long to answer. Check your internet connection, then try again.".into(),
        )),
    }
}

/// Add-ons installed in a site.
#[tauri::command]
pub async fn addons_installed(
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<Vec<crate::addons::AddOn>> {
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let out = ddev_json(&bin, Some(&dir), &["add-on", "list", "--installed", "-j"]).await?;
    Ok(crate::addons::parse_list(&out))
}

/// Add-ons in DDEV's registry (official ones, or all with `all`).
#[tauri::command]
pub async fn addons_available(
    state: State<'_, SettingsState>,
    all: bool,
) -> AppResult<Vec<crate::addons::AddOn>> {
    let bin = ddev_binary(&state)?;
    let mut args = vec!["add-on", "list", "-j"];
    if all {
        args.push("--all");
    }
    let out = ddev_json(&bin, None, &args).await?;
    let list = crate::addons::parse_list(&out);
    if list.is_empty() {
        return Err(AppError::Fix(
            "Portside couldn't load the list of add-ons. Check your internet connection, then try again.".into(),
        ));
    }
    Ok(list)
}

/// Install an add-on into a site, then restart it if it's running.
#[tauri::command]
pub async fn addon_install(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    repo: String,
) -> AppResult<JobStarted> {
    if !crate::addons::valid_repo(&repo) {
        return Err(AppError::InvalidSettings(
            "That add-on name isn't valid.".into(),
        ));
    }
    sandbox_allows(&app, &name, "given add-ons")?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    let mut steps = vec![ddev::Step::new(&["add-on", "get", &repo]).in_dir(&dir)];
    if project.status.to_lowercase().starts_with("running") {
        steps.push(ddev::Step::new(&["restart"]).in_dir(&dir));
    }
    log::info!("{name}: installing add-on {repo}");
    start_job(&app, bin, steps)
}

/// Remove an add-on from a site, then restart it if it's running.
#[tauri::command]
pub async fn addon_remove(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    addon: String,
) -> AppResult<JobStarted> {
    if !crate::addons::valid_name(&addon) {
        return Err(AppError::InvalidSettings(
            "That add-on name isn't valid.".into(),
        ));
    }
    sandbox_allows(&app, &name, "changed")?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    let mut steps = vec![ddev::Step::new(&["add-on", "remove", &addon]).in_dir(&dir)];
    if project.status.to_lowercase().starts_with("running") {
        steps.push(ddev::Step::new(&["restart"]).in_dir(&dir));
    }
    log::info!("{name}: removing add-on {addon}");
    start_job(&app, bin, steps)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalView {
    #[serde(flatten)]
    settings: crate::addons::GlobalSettings,
    /// Dev sandbox: ports come from the developer's own DDEV at start.
    ports_locked: bool,
}

/// DDEV's global settings (the sandbox's own in development builds).
#[tauri::command]
pub async fn global_settings(state: State<'_, SettingsState>) -> AppResult<GlobalView> {
    let bin = ddev_binary(&state)?;
    let out = crate::process::capture_ddev(&bin, &["config", "global"]).await?;
    Ok(GlobalView {
        settings: crate::addons::parse_global(&format!("{}\n{}", out.stdout, out.stderr)),
        ports_locked: crate::devmode::sandbox_home().is_some() && !crate::wsl::active(),
    })
}

/// Change DDEV's global settings (only what changed).
#[tauri::command]
pub async fn set_global_settings(
    state: State<'_, SettingsState>,
    settings: crate::addons::GlobalSettings,
) -> AppResult<String> {
    let next = settings;
    if !crate::addons::valid_port(&next.router_http_port)
        || !crate::addons::valid_port(&next.router_https_port)
    {
        return Err(AppError::InvalidSettings(
            "Ports are numbers from 1 to 65535.".into(),
        ));
    }
    if next.router_http_port == next.router_https_port {
        return Err(AppError::InvalidSettings(
            "The two ports must be different.".into(),
        ));
    }
    if !["none", "mutagen"].contains(&next.performance_mode.as_str()) {
        return Err(AppError::InvalidSettings(
            "Pick a file sync option from the list.".into(),
        ));
    }
    let bin = ddev_binary(&state)?;
    let out = crate::process::capture_ddev(&bin, &["config", "global"]).await?;
    let now = crate::addons::parse_global(&format!("{}\n{}", out.stdout, out.stderr));
    let mut flags = crate::addons::global_args(&now, &next);
    if crate::devmode::sandbox_home().is_some() && !crate::wsl::active() {
        // The sandbox copies ports from the developer's own DDEV each start.
        flags.retain(|f| !f.starts_with("--router-"));
    }
    if flags.is_empty() {
        return Ok("Nothing has changed.".into());
    }
    let mut args = vec!["config", "global"];
    args.extend(flags.iter().map(String::as_str));
    log::info!("ddev global settings: {}", flags.join(" "));
    let out = crate::process::capture_ddev(&bin, &args).await?;
    if out.success {
        Ok("Saved. Restart your sites to use the new settings.".into())
    } else {
        log::warn!("ddev config global failed: {}", out.stderr.trim());
        Err(AppError::Fix(ddev::first_line(&out.stderr)))
    }
}

/// Domain checks shared by new sites, backups and copies.
fn clean_domain(domain: Option<String>, settings: &Settings) -> AppResult<Option<String>> {
    let domain = domain
        .or(settings.site_domain.clone())
        .map(|d| d.trim().trim_start_matches('.').to_lowercase())
        .filter(|d| !d.is_empty() && d != crate::hosts::DEFAULT_TLD);
    if let Some(d) = &domain {
        if !crate::hosts::valid_tld(d) {
            return Err(AppError::InvalidSettings(
                "Use a domain like local or test: lower case letters, numbers, dashes and dots."
                    .into(),
            ));
        }
    }
    Ok(domain)
}

async fn name_is_free(bin: &std::path::Path, name: &str) -> AppResult<()> {
    sites::validate_new_name(name)?;
    if ddev::list(bin).await?.iter().any(|p| p.name == name) || owned_elsewhere(name) {
        return Err(AppError::InvalidSettings(format!(
            "You already have a site called \"{name}\". Pick another name."
        )));
    }
    Ok(())
}

/// The first `ddev config` of a site made from files: its new name and
/// domain, and no extra addresses copied from somewhere else.
fn config_step(dir: &std::path::Path, name: &str, domain: Option<&str>, fresh: bool) -> ddev::Step {
    let mut args = vec!["config".to_string()];
    if fresh {
        args.push("--auto".into());
    }
    args.push(format!("--project-name={name}"));
    args.push("--additional-fqdns=".into());
    args.push("--additional-hostnames=".into());
    if let Some(d) = domain {
        args.push(format!("--project-tld={d}"));
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    ddev::Step::new(&refs).in_dir(dir)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FromFiles {
    job: JobStarted,
    folder: String,
    files: usize,
    /// The database Portside will import ("" when none).
    database: String,
}

/// A new site from a backup: unpack the code archive, set it up with DDEV
/// (type detected), start it and import the database (the given file, or a
/// single .sql/.sql.gz at the top of the archive).
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn import_backup(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    archive: String,
    database: Option<String>,
    domain: Option<String>,
    parent: Option<String>,
    kit: Option<String>,
) -> AppResult<FromFiles> {
    // A Kit: Portside's own saved copy of a site, from its Kits folder.
    let (archive, database, kit) = match kit.filter(|k| !k.is_empty()) {
        Some(id) => {
            let k = crate::kits::find(&app.path().app_data_dir()?, &id).ok_or_else(|| {
                AppError::InvalidSettings("That Kit is gone. Pick another.".into())
            })?;
            (k.archive, Some(k.database).filter(|d| !d.is_empty()), true)
        }
        None => (archive, database, false),
    };
    let settings = current_settings(&state);
    let domain = clean_domain(domain, &settings)?;
    let archive = PathBuf::from(archive);
    if !archive.is_file() || crate::backup::archive_kind(&archive.to_string_lossy()).is_none() {
        return Err(AppError::InvalidSettings(
            "Pick a .zip, .tar.gz or .tar backup of the site's files.".into(),
        ));
    }
    let database = database.filter(|d| !d.is_empty()).map(PathBuf::from);
    if let Some(db) = &database {
        if !db.is_file() || !crate::dbtools::importable(&db.to_string_lossy()) {
            return Err(AppError::InvalidSettings(
                "Pick a database file: .sql, .sql.gz, .zip or similar.".into(),
            ));
        }
    }
    let bin = ddev_binary(&state)?;
    name_is_free(&bin, &name).await?;
    if let Some(d) = &domain {
        crate::hosts::add(&crate::hosts::missing(&[format!("{name}.{d}")]).await).await?;
    }
    let parent = parent
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| effective_sites_folder(&settings));
    let dir = sites::prepare_folder(&parent, &name)?;
    let (src, dest) = (archive.clone(), dir.clone());
    let strip = !kit;
    let files =
        tauri::async_runtime::spawn_blocking(move || crate::backup::extract(&src, &dest, strip))
            .await
            .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))??;
    let db = database.or_else(|| crate::backup::find_dump(&dir));
    sites::CreatedSites::new(&app.path().app_data_dir()?).add(&name, &dir)?;
    let fresh = !dir.join(".ddev").join("config.yaml").exists();
    let mut steps = vec![
        config_step(&dir, &name, domain.as_deref(), fresh),
        ddev::Step::new(&["start", "-y"]).in_dir(&dir),
    ];
    if let Some(db) = &db {
        let path = ddev_path(&bin, &db.to_string_lossy())?;
        steps.push(ddev::Step::new(&["import-db", &format!("--file={path}")]).in_dir(&dir));
    }
    log::info!("{name}: from backup ({files} files)");
    let job = start_job(&app, bin, steps)?;
    Ok(FromFiles {
        job,
        folder: dir.display().to_string(),
        files,
        database: db.map(|d| d.display().to_string()).unwrap_or_default(),
    })
}

/// A copy of a site under a new name: files copied next to the original,
/// the database carried over with an export and import.
#[tauri::command]
pub async fn duplicate_site(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    new_name: String,
    domain: Option<String>,
) -> AppResult<FromFiles> {
    let settings = current_settings(&state);
    let domain = clean_domain(domain, &settings)?;
    let bin = ddev_binary(&state)?;
    let (project, src) = site_folder(&bin, &name).await?;
    name_is_free(&bin, &new_name).await?;
    if let Some(file) = sites::name_override(&src) {
        return Err(AppError::Fix(format!(
            "This site's name is set in .ddev/{file}, so a copy would get the same name. Copy the folder yourself and change that file."
        )));
    }
    if let Some(d) = &domain {
        crate::hosts::add(&crate::hosts::missing(&[format!("{new_name}.{d}")]).await).await?;
    }
    let parent = src
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| effective_sites_folder(&settings));
    let dir = sites::prepare_folder(&parent, &new_name)?;
    let (from, to) = (src.clone(), dir.clone());
    let files = tauri::async_runtime::spawn_blocking(move || crate::backup::copy_site(&from, &to))
        .await
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))??;
    sites::CreatedSites::new(&app.path().app_data_dir()?).add(&new_name, &dir)?;
    let yaml = std::fs::read_to_string(src.join(".ddev").join("config.yaml")).unwrap_or_default();
    let dump = dir.join(".ddev").join(format!("{name}-copy.sql.gz"));
    let dump_path = ddev_path(&bin, &dump.to_string_lossy())?;
    let mut steps = Vec::new();
    let with_db = sites::uses_database(&yaml);
    if with_db {
        steps.push(ddev::Step::new(&["start", "-y"]).in_dir(&src));
        steps.push(ddev::Step::new(&["export-db", &format!("--file={dump_path}")]).in_dir(&src));
    }
    steps.push(config_step(&dir, &new_name, domain.as_deref(), false));
    steps.push(ddev::Step::new(&["start", "-y"]).in_dir(&dir));
    if with_db {
        steps.push(ddev::Step::new(&["import-db", &format!("--file={dump_path}")]).in_dir(&dir));
    }
    log::info!("copying {} to {new_name} ({files} files)", project.name);
    let job = start_job(&app, bin, steps)?;
    Ok(FromFiles {
        job,
        folder: dir.display().to_string(),
        files,
        database: if with_db {
            dump.display().to_string()
        } else {
            String::new()
        },
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugSetup {
    /// created, present or manual
    result: &'static str,
    path: String,
    /// For "manual": the configuration to add by hand.
    snippet: String,
}

/// Set up VS Code (and editors that read its files, such as Cursor) to
/// debug this site with Xdebug: adds .vscode/launch.json when there's none.
#[tauri::command]
pub async fn setup_editor_debugging(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    editor: Option<String>,
) -> AppResult<DebugSetup> {
    sandbox_allows(&app, &name, "changed")?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    if editor.as_deref() == Some("phpstorm") {
        return setup_phpstorm(&name, &project, &dir);
    }
    let path = dir.join(".vscode").join("launch.json");
    let snippet = crate::dbtools::LAUNCH_CONFIG.to_string();
    let shown = path.display().to_string();
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let result = if existing.contains("/var/www/html") {
            "present"
        } else {
            "manual"
        };
        return Ok(DebugSetup {
            result,
            path: shown,
            snippet,
        });
    }
    std::fs::create_dir_all(dir.join(".vscode"))?;
    std::fs::write(&path, crate::dbtools::LAUNCH_FILE)?;
    log::info!("{name}: added .vscode/launch.json");
    Ok(DebugSetup {
        result: "created",
        path: shown,
        snippet,
    })
}

/// PhpStorm: add a server for the site with the right path mapping, in a
/// new .idea/workspace.xml. An existing one is never changed; its snippet
/// is shown instead.
fn setup_phpstorm(
    name: &str,
    project: &ddev::Project,
    dir: &std::path::Path,
) -> AppResult<DebugSetup> {
    let host = crate::dbtools::host_of(&project.primary_url);
    if host.is_empty() {
        return Err(AppError::Fix("Start the site once, then try again.".into()));
    }
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|_| AppError::Fix("Portside couldn't make an id.".into()))?;
    let h: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let id = format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    );
    let path = dir.join(".idea").join("workspace.xml");
    let shown = path.display().to_string();
    let snippet = crate::dbtools::phpstorm_server(&host, &id);
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let result = if existing.contains("/var/www/html") {
            "present"
        } else {
            "manual"
        };
        return Ok(DebugSetup {
            result,
            path: shown,
            snippet,
        });
    }
    std::fs::create_dir_all(dir.join(".idea"))?;
    std::fs::write(&path, crate::dbtools::phpstorm_workspace(&host, &id))?;
    log::info!("{name}: added .idea/workspace.xml");
    Ok(DebugSetup {
        result: "created",
        path: shown,
        snippet,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteSnapshot {
    site: String,
    #[serde(flatten)]
    snapshot: crate::dbtools::Snapshot,
}

/// Every snapshot of every site, for cleaning up space.
#[tauri::command]
pub async fn all_snapshots(
    app: AppHandle,
    state: State<'_, SettingsState>,
) -> AppResult<Vec<SiteSnapshot>> {
    let bin = ddev_binary(&state)?;
    let projects = ddev::list(&bin).await?;
    let notes = crate::dbtools::Notes::new(&app.path().app_data_dir()?);
    tauri::async_runtime::spawn_blocking(move || {
        let mut out: Vec<SiteSnapshot> = projects
            .iter()
            .flat_map(|p| {
                crate::dbtools::list(std::path::Path::new(&p.approot), &notes)
                    .into_iter()
                    .map(|snapshot| SiteSnapshot {
                        site: p.name.clone(),
                        snapshot,
                    })
            })
            .collect();
        out.sort_by_key(|s| s.snapshot.created);
        out
    })
    .await
    .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))
}

/// Open a terminal inside a running site (`ddev ssh`).
#[tauri::command]
pub async fn term_open(
    app: AppHandle,
    state: State<'_, SettingsState>,
    terms: State<'_, crate::terminal::Terminals>,
    name: String,
    cols: u16,
    rows: u16,
) -> AppResult<u64> {
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    if !project.status.to_lowercase().starts_with("running") {
        return Err(AppError::Fix(
            "Start the site first, then open its terminal.".into(),
        ));
    }
    let mut cmd = crate::process::ddev_command(&bin, Some(&dir));
    cmd.arg("ssh");
    let std_cmd = std::mem::replace(cmd.as_std_mut(), std::process::Command::new("unused"));
    terms.open(&app, std_cmd, cols.clamp(20, 500), rows.clamp(5, 200))
}

#[tauri::command]
pub fn term_write(
    terms: State<'_, crate::terminal::Terminals>,
    id: u64,
    data: String,
) -> AppResult<()> {
    terms.write(id, &data)
}

#[tauri::command]
pub fn term_resize(
    terms: State<'_, crate::terminal::Terminals>,
    id: u64,
    cols: u16,
    rows: u16,
) -> AppResult<()> {
    terms.resize(id, cols.clamp(20, 500), rows.clamp(5, 200))
}

#[tauri::command]
pub fn term_close(terms: State<'_, crate::terminal::Terminals>, id: u64) {
    terms.close(id)
}

#[tauri::command]
pub fn list_kits(app: AppHandle) -> AppResult<Vec<crate::kits::Kit>> {
    Ok(crate::kits::list(&app.path().app_data_dir()?))
}

#[tauri::command]
pub fn delete_kit(app: AppHandle, id: String) -> AppResult<()> {
    crate::kits::delete(&app.path().app_data_dir()?, &id)
}

/// Save a site as a Kit: its files now, its database in the job that
/// follows. The Kit shows up once the files are saved.
#[tauri::command]
pub async fn save_kit(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    kit_name: String,
    description: String,
) -> AppResult<JobStarted> {
    let kit_name = kit_name.trim().to_string();
    if kit_name.is_empty() || kit_name.chars().count() > 60 {
        return Err(AppError::InvalidSettings(
            "Give the Kit a name of up to 60 characters.".into(),
        ));
    }
    let bin = ddev_binary(&state)?;
    let (project, src) = site_folder(&bin, &name).await?;
    let data = app.path().app_data_dir()?;
    let id = crate::kits::new_id(&data, &kit_name);
    let folder = crate::kits::dir(&data).join(&id);
    let kit = crate::kits::Kit {
        id: id.clone(),
        name: kit_name,
        description: description.trim().chars().take(300).collect(),
        from_site: name.clone(),
        kind: project.project_type.clone(),
        created: crate::dbtools::now_secs(),
        ..Default::default()
    };
    crate::kits::write_meta(&folder, &kit)?;
    let (from, to) = (src.clone(), folder.join("files.tar.gz"));
    let files =
        tauri::async_runtime::spawn_blocking(move || crate::backup::archive_site(&from, &to))
            .await
            .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?;
    let files = match files {
        Ok(n) => n,
        Err(e) => {
            let _ = crate::kits::delete(&data, &id);
            return Err(e);
        }
    };
    log::info!("kit {id} from {name}: {files} files");
    let yaml = std::fs::read_to_string(src.join(".ddev").join("config.yaml")).unwrap_or_default();
    let mut steps = Vec::new();
    if sites::uses_database(&yaml) {
        let db = ddev_path(&bin, &folder.join("database.sql.gz").to_string_lossy())?;
        steps.push(ddev::Step::new(&["start", "-y"]).in_dir(&src));
        steps.push(ddev::Step::new(&["export-db", &format!("--file={db}")]).in_dir(&src));
    } else {
        steps.push(ddev::Step::new(&["describe", &name]).in_dir(&src));
    }
    start_job(&app, bin, steps)
}

/// Database apps DDEV can open a site's database in, when installed.
#[tauri::command]
pub async fn db_apps() -> Vec<crate::apps::Installed> {
    if crate::wsl::active() {
        return Vec::new();
    }
    tauri::async_runtime::spawn_blocking(|| crate::apps::installed(crate::apps::DB_APPS))
        .await
        .unwrap_or_default()
}

/// Open the site's database in a database app (DDEV fills in the details).
#[tauri::command]
pub async fn open_db_app(
    state: State<'_, SettingsState>,
    name: String,
    app_id: String,
) -> AppResult<()> {
    let known = crate::apps::DB_APPS
        .iter()
        .find(|k| k.id == app_id)
        .ok_or_else(|| AppError::InvalidSettings("Pick a database app from the list.".into()))?;
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let run = crate::process::ddev_command(&bin, Some(&dir))
        .arg(known.id)
        .output();
    match tokio::time::timeout(std::time::Duration::from_secs(60), run).await {
        Ok(Ok(o)) if o.status.success() => Ok(()),
        Ok(Ok(o)) => {
            log::warn!(
                "ddev {}: {}",
                known.id,
                crate::process::decode(&o.stderr).trim()
            );
            Err(AppError::Fix(format!(
                "{} didn't open. Make sure the site is running, then try again.",
                known.name
            )))
        }
        _ => Err(AppError::Fix(format!(
            "{} didn't open in time.",
            known.name
        ))),
    }
}

/// Folders inside `parent` that could hold new sites (not sites themselves,
/// not hidden), for the New site dialog's "Put it in" list.
#[tauri::command]
pub fn list_subfolders(parent: String) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(&parent)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().is_dir())
                .filter(|e| !e.path().join(".ddev").join("config.yaml").exists())
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| !n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|n| n.to_lowercase());
    out.truncate(60);
    out
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteToolsView {
    tools: Vec<packs::SiteToolDef>,
    forms: Vec<packs::SiteFormDef>,
    actions: Vec<packs::SiteActionDef>,
    installs: Vec<packs::LibraryInstallDef>,
    licences: Vec<packs::LicenceKeyDef>,
}

fn tools_for(
    app: &AppHandle,
    state: &State<'_, SettingsState>,
    kind: &str,
) -> AppResult<(Vec<packs::SiteToolDef>, Vec<packs::SiteFormDef>)> {
    Ok(packs::site_tools(
        Some(&packs_dir(app)?),
        &current_settings(state).enabled_packs,
        &kind.to_lowercase(),
    ))
}

/// Lists and forms switched-on Packs offer for a DDEV project type.
#[tauri::command]
pub fn site_tools(
    app: AppHandle,
    state: State<'_, SettingsState>,
    kind: String,
) -> AppResult<SiteToolsView> {
    let (tools, forms) = tools_for(&app, &state, &kind)?;
    let (actions, installs) = packs::site_actions(
        Some(&packs_dir(&app)?),
        &current_settings(&state).enabled_packs,
        &kind.to_lowercase(),
    );
    let licences = licence_defs(&app, &state, &kind)?;
    Ok(SiteToolsView {
        tools,
        forms,
        actions,
        installs,
        licences,
    })
}

async fn run_in_site(
    bin: &std::path::Path,
    dir: &std::path::Path,
    args: &[String],
    secs: u64,
) -> AppResult<String> {
    let run = crate::process::ddev_command(bin, Some(dir))
        .args(args)
        .output();
    match tokio::time::timeout(std::time::Duration::from_secs(secs), run).await {
        Ok(Ok(o)) if o.status.success() => Ok(crate::process::decode(&o.stdout)),
        Ok(Ok(o)) => {
            let err = crate::process::decode(&o.stderr);
            log::warn!("{}: {}", args.join(" "), err.trim());
            Err(AppError::Fix(ddev::first_line(&err)))
        }
        Ok(Err(e)) => Err(AppError::Io(e)),
        Err(_) => Err(AppError::Fix(
            "That took too long. Make sure the site is running, then try again.".into(),
        )),
    }
}

/// The rows of a Pack list (the site must be running).
#[tauri::command]
pub async fn site_tool_rows(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    tool: String,
) -> AppResult<Vec<serde_json::Map<String, serde_json::Value>>> {
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    if !project.status.to_lowercase().starts_with("running") {
        return Err(AppError::Fix("Start the site to see this.".into()));
    }
    let (tools, _) = tools_for(&app, &state, &project.project_type)?;
    let def = tools.into_iter().find(|t| t.id == tool).ok_or_else(|| {
        AppError::InvalidSettings("That list isn't available for this site.".into())
    })?;
    let out = run_in_site(&bin, &dir, &def.list, 90).await?;
    let start = out.find('[').unwrap_or(0);
    let rows: Vec<serde_json::Value> = serde_json::from_str(out[start..].trim())
        .map_err(|_| AppError::UnexpectedOutput(def.label.clone()))?;
    Ok(rows
        .into_iter()
        .filter_map(|r| match r {
            serde_json::Value::Object(m) => Some(m),
            _ => None,
        })
        .collect())
}

fn row_values(
    row: &serde_json::Map<String, serde_json::Value>,
) -> std::collections::BTreeMap<String, String> {
    row.iter()
        .map(|(k, v)| {
            let text = match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            (format!("row.{k}"), text)
        })
        .collect()
}

/// Run a row action from a Pack list (or add an item with `input`).
#[tauri::command]
pub async fn site_tool_run(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    tool: String,
    action: String,
    row: Option<serde_json::Map<String, serde_json::Value>>,
    input: Option<String>,
) -> AppResult<JobStarted> {
    sandbox_allows(&app, &name, "changed")?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    let (tools, _) = tools_for(&app, &state, &project.project_type)?;
    let def = tools.into_iter().find(|t| t.id == tool).ok_or_else(|| {
        AppError::InvalidSettings("That list isn't available for this site.".into())
    })?;
    let (args, values) = if action == "add" {
        let add = def
            .add
            .ok_or_else(|| AppError::InvalidSettings("Nothing can be added here.".into()))?;
        let mut v = std::collections::BTreeMap::new();
        v.insert(
            "input".to_string(),
            input.unwrap_or_default().trim().to_string(),
        );
        (add.args, v)
    } else {
        let act = def
            .actions
            .into_iter()
            .find(|a| a.id == action && !a.login)
            .ok_or_else(|| AppError::InvalidSettings("That action isn't available.".into()))?;
        (act.args, row_values(&row.unwrap_or_default()))
    };
    let args = packs::fill_args(&args, &values).map_err(AppError::InvalidSettings)?;
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    log::info!("{name}: {}", args.join(" "));
    start_job(&app, bin, vec![ddev::Step::new(&refs).in_dir(&dir)])
}

fn form_args(
    def: &packs::SiteFormDef,
    args: &[String],
    values: &std::collections::BTreeMap<String, String>,
) -> AppResult<Vec<String>> {
    let clean: std::collections::BTreeMap<String, String> = def
        .inputs
        .iter()
        .map(|i| {
            (
                i.id.clone(),
                values
                    .get(&i.id)
                    .map(|v| v.trim().to_string())
                    .unwrap_or_default(),
            )
        })
        .collect();
    packs::fill_args(args, &clean).map_err(AppError::InvalidSettings)
}

async fn find_form(
    app: &AppHandle,
    state: &State<'_, SettingsState>,
    name: &str,
    form: &str,
) -> AppResult<(PathBuf, PathBuf, packs::SiteFormDef)> {
    let bin = ddev_binary(state)?;
    let (project, dir) = site_folder(&bin, name).await?;
    let (_, forms) = tools_for(app, state, &project.project_type)?;
    let def = forms
        .into_iter()
        .find(|f| f.id == form)
        .ok_or_else(|| AppError::InvalidSettings("That isn't available for this site.".into()))?;
    Ok((bin, dir, def))
}

/// A Pack form's dry run: what would change.
#[tauri::command]
pub async fn site_form_preview(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    form: String,
    values: std::collections::BTreeMap<String, String>,
) -> AppResult<String> {
    let (bin, dir, def) = find_form(&app, &state, &name, &form).await?;
    if def.preview.is_empty() {
        return Ok(String::new());
    }
    let args = form_args(&def, &def.preview, &values)?;
    run_in_site(&bin, &dir, &args, 180).await
}

/// Apply a Pack form, after a database snapshot when the form asks.
#[tauri::command]
pub async fn site_form_apply(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    form: String,
    values: std::collections::BTreeMap<String, String>,
) -> AppResult<JobStarted> {
    sandbox_allows(&app, &name, "changed")?;
    let (bin, dir, def) = find_form(&app, &state, &name, &form).await?;
    let args = form_args(&def, &def.apply, &values)?;
    let mut steps = vec![ddev::Step::new(&["start", "-y"]).in_dir(&dir)];
    if def.snapshot_first {
        prune_auto_snapshots(&app, &state, &name, &dir);
        let snap = format!("{name}_before-{}_{}", def.id, crate::dbtools::now_secs());
        steps.push(ddev::Step::new(&["snapshot", &format!("--name={snap}")]).in_dir(&dir));
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    steps.push(ddev::Step::new(&refs).in_dir(&dir));
    log::info!("{name}: {}", def.id);
    start_job(&app, bin, steps)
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
pub async fn run_doctor(app: AppHandle, state: State<'_, SettingsState>) -> AppResult<Vec<Check>> {
    let settings = current_settings(&state);
    Ok(doctor::run(settings.ddev_path.as_deref(), Some(&app)).await)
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
        "custom" => Ok(Template::Starter(packs::custom_starter())),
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
    extra: &std::collections::BTreeMap<String, String>,
) -> Vec<ddev::Step> {
    match template {
        Template::Basic(_) => sites::plan_basic(name, dir),
        Template::Starter(st) => sites::plan_starter(st, name, dir, login, extra),
    }
}

/// What the person chose for the starter's login, or empty for defaults.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AdminChoice {
    user: String,
    email: String,
    password: String,
}

fn starter_extra(
    tpl: &Template,
    options: &std::collections::BTreeMap<String, String>,
    email: &str,
) -> AppResult<std::collections::BTreeMap<String, String>> {
    match tpl {
        Template::Starter(st) => sites::starter_values(st, options, email),
        Template::Basic(_) => Ok(Default::default()),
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
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn create_site(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    template: String,
    parent: Option<String>,
    domain: Option<String>,
    options: Option<std::collections::BTreeMap<String, String>>,
    admin: Option<AdminChoice>,
) -> AppResult<SiteCreated> {
    let options = options.unwrap_or_default();
    let admin = admin.unwrap_or_default();
    let email = if admin.email.trim().is_empty() {
        sites::DEFAULT_EMAIL.to_string()
    } else {
        admin.email.trim().to_string()
    };
    let user = if admin.user.trim().is_empty() {
        sites::ADMIN_USER.to_string()
    } else {
        admin.user.trim().to_string()
    };
    sites::check_admin(&user, &email, &admin.password)?;
    let settings = current_settings(&state);
    sites::validate_new_name(&name)?;
    let domain = domain
        .or(settings.site_domain.clone())
        .map(|d| d.trim().trim_start_matches('.').to_lowercase())
        .filter(|d| !d.is_empty() && d != crate::hosts::DEFAULT_TLD);
    if let Some(d) = &domain {
        if !crate::hosts::valid_tld(d) {
            return Err(AppError::InvalidSettings(
                "Use a domain like local or test: lower case letters, numbers, dashes and dots."
                    .into(),
            ));
        }
    }
    let tpl = resolve_template(&app, &settings, &template)?;
    let extra = starter_extra(&tpl, &options, &email)?;
    let bin = ddev_binary(&state)?;
    if ddev::list(&bin).await?.iter().any(|p| p.name == name) || owned_elsewhere(&name) {
        return Err(AppError::InvalidSettings(format!(
            "You already have a site called \"{name}\". Pick another name."
        )));
    }
    // A domain other than DDEV's own needs a hosts line. Ask before making
    // anything, so closing the password window leaves nothing behind.
    if let Some(d) = &domain {
        let host = format!("{name}.{d}");
        crate::hosts::add(&crate::hosts::missing(&[host]).await).await?;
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
                user: user.clone(),
                password: if admin.password.is_empty() {
                    sites::generate_password()
                } else {
                    admin.password.clone()
                },
            };
            // Saved first, so the login is never lost even if a later step fails.
            Logins::new(&app.path().app_data_dir()?).save(&name, &login)?;
            Some(login)
        }
        _ => None,
    };
    sites::CreatedSites::new(&app.path().app_data_dir()?).add(&name, &dir)?;
    let mut steps = plan_for(&tpl, &name, &dir, login.as_ref(), &extra);
    if let Some(d) = &domain {
        steps = sites::with_domain(steps, d, &dir);
    }
    let preview = sites::preview(&steps, login.as_ref().map(|l| l.password.as_str()));
    let data = app.path().app_data_dir()?;
    let setups = sites::UnfinishedSetups::new(&data);
    setups.add(
        &name,
        sites::Unfinished {
            template,
            folder: dir.display().to_string(),
            domain,
            options,
            user,
            email,
        },
    )?;
    let done_name = name.clone();
    let job = ddev::spawn_steps_then(&app, bin, steps, preview, move || {
        sites::UnfinishedSetups::new(&data).finish(&done_name)
    })?;
    Ok(SiteCreated {
        job,
        folder: dir.display().to_string(),
        login,
    })
}

/// Sites whose setup stopped part way, by name.
#[tauri::command]
pub fn unfinished_setups(app: AppHandle) -> AppResult<Vec<String>> {
    let data = app.path().app_data_dir()?;
    Ok(sites::UnfinishedSetups::new(&data)
        .all()
        .into_keys()
        .collect())
}

/// Finish a setup that stopped part way. Steps that already worked are
/// skipped (each checks for what it makes), the rest run again with the
/// same choices and saved login.
#[tauri::command]
pub async fn finish_setup(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<JobStarted> {
    let data = app.path().app_data_dir()?;
    let Some(setup) = sites::UnfinishedSetups::new(&data).get(&name) else {
        return Err(AppError::InvalidSettings(format!(
            "\"{name}\" has nothing left to set up."
        )));
    };
    let dir = PathBuf::from(&setup.folder);
    if !dir.join(".ddev").is_dir() {
        return Err(AppError::InvalidSettings(format!(
            "The folder for \"{name}\" has moved or been deleted, so its setup can't be finished. Remove the site and make it again."
        )));
    }
    let settings = current_settings(&state);
    let tpl = resolve_template(&app, &settings, &setup.template)?;
    let extra = starter_extra(&tpl, &setup.options, &setup.email)?;
    let login = match &tpl {
        Template::Starter(st) if st.login => Some(
            Logins::new(&data)
                .get(&name)
                .ok_or_else(|| {
                    AppError::InvalidSettings(format!(
                        "The admin login for \"{name}\" is missing, so its setup can't be finished. Remove the site and make it again."
                    ))
                })?,
        ),
        _ => None,
    };
    let bin = ddev_binary(&state)?;
    let mut steps = plan_for(&tpl, &name, &dir, login.as_ref(), &extra);
    if let Some(d) = &setup.domain {
        steps = sites::with_domain(steps, d, &dir);
    }
    let preview = sites::preview(&steps, login.as_ref().map(|l| l.password.as_str()));
    let done_name = name.clone();
    ddev::spawn_steps_then(&app, bin, steps, preview, move || {
        sites::UnfinishedSetups::new(&data).finish(&done_name)
    })
}

/// Stop a running job.
#[tauri::command]
pub fn cancel_job(job_id: u64) -> bool {
    ddev::cancel_job(job_id)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    folder: String,
    found: Vec<FoundSite>,
    /// The folder is too broad (home folder or a whole drive) to set up as
    /// a single site.
    too_broad: bool,
}

/// DDEV's global site list file, as DDEV reports it (honours the sandbox).
async fn project_list_path(bin: &std::path::Path) -> AppResult<PathBuf> {
    let v = ddev::version(bin).await?;
    let dir = v
        .get("global-ddev-dir")
        .and_then(|x| x.as_str())
        .ok_or_else(|| {
            AppError::UnexpectedOutput("DDEV didn't say where its settings are.".into())
        })?;
    let dir = crate::devmode::ddev_dir_path(dir);
    Ok(dir.join("project_list.yaml"))
}

/// Look for DDEV sites in a folder and its subfolders. Changes nothing.
#[tauri::command]
pub async fn scan_folder(state: State<'_, SettingsState>, folder: String) -> AppResult<ScanResult> {
    let dir = PathBuf::from(&folder);
    if !dir.is_dir() {
        return Err(AppError::InvalidSettings(format!(
            "\"{folder}\" isn't a folder Portside can open."
        )));
    }
    let scan_dir = dir.clone();
    let mut found = tokio::task::spawn_blocking(move || sites::scan(&scan_dir))
        .await
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?;
    if let Ok(bin) = ddev_binary(&state) {
        if let Ok(list) = project_list_path(&bin).await {
            let known = sites::parse_registered(&std::fs::read_to_string(list).unwrap_or_default());
            for f in &mut found {
                f.known = known.iter().any(|(n, _)| n == &f.name);
            }
        }
    }
    log::info!("scan {}: {} sites found", dir.display(), found.len());
    Ok(ScanResult {
        folder,
        too_broad: sites::too_broad(&dir),
        found,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterResult {
    added: Vec<String>,
    skipped: Vec<(String, String)>,
}

/// Add found sites to DDEV's list without starting or changing them.
#[tauri::command]
pub async fn register_sites(
    state: State<'_, SettingsState>,
    sites: Vec<FoundSite>,
) -> AppResult<RegisterResult> {
    let bin = ddev_binary(&state)?;
    let list = project_list_path(&bin).await?;
    // Only folders that really are DDEV sites.
    let sites: Vec<FoundSite> = sites
        .into_iter()
        .filter(|s| {
            PathBuf::from(&s.approot)
                .join(".ddev")
                .join("config.yaml")
                .is_file()
        })
        .collect();
    let (added, skipped) = crate::sites::register(&list, &sites)?;
    log::info!(
        "registered {added:?} in {}; skipped {skipped:?}",
        list.display()
    );
    Ok(RegisterResult { added, skipped })
}

/// Sync the watched folders (Settings > Sites): add new sites found in them
/// and take off the list sites whose folder no longer holds DDEV settings.
#[tauri::command]
pub async fn sync_watched_folders(
    state: State<'_, SettingsState>,
) -> AppResult<crate::sites::SyncResult> {
    let folders: Vec<PathBuf> = {
        let s = state
            .0
            .lock()
            .map_err(|_| AppError::Fix("Settings are busy.".into()))?;
        s.watched_folders.iter().map(PathBuf::from).collect()
    };
    if folders.is_empty() {
        return Ok(Default::default());
    }
    let bin = ddev_binary(&state)?;
    let list = project_list_path(&bin).await?;
    let result = crate::sites::sync_folders(&list, &folders)?;
    if !result.added.is_empty() || !result.removed.is_empty() {
        log::info!(
            "watched folders: added {:?}, removed {:?}",
            result.added,
            result.removed
        );
    }
    Ok(result)
}

/// Set up a plain folder (no DDEV site in it or below it) as a new site,
/// then start it. Refuses home folders, whole drives and folders that
/// contain sites.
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
    if sites::too_broad(&dir) {
        return Err(AppError::InvalidSettings(
            "That folder is too big to be one site. Pick the folder of a single site.".into(),
        ));
    }
    let scan_dir = dir.clone();
    let found = tokio::task::spawn_blocking(move || sites::scan(&scan_dir))
        .await
        .unwrap_or_default();
    if found
        .iter()
        .any(|s| std::path::Path::new(&s.approot) != dir)
    {
        return Err(AppError::InvalidSettings(
            "This folder has sites inside it, so it can't be a site itself. Add the sites inside it instead.".into(),
        ));
    }
    let bin = ddev_binary(&state)?;
    let steps = sites::plan_existing(&dir);
    let preview = sites::preview(&steps, None);
    ddev::spawn_steps(&app, bin, steps, preview)
}

/// The saved admin login for a site Portside created, if any.
#[tauri::command]
pub fn site_login(app: AppHandle, name: String) -> AppResult<Option<SiteLogin>> {
    // The list only needs to know there is a login: the password is read
    // (from the keychain) only when the person asks for it.
    Ok(Logins::new(&app.path().app_data_dir()?)
        .user(&name)
        .map(|user| SiteLogin {
            user,
            password: String::new(),
        }))
}

/// A site's saved admin password, for the Password button.
#[tauri::command]
pub fn site_password(app: AppHandle, name: String) -> AppResult<String> {
    Logins::new(&app.path().app_data_dir()?)
        .get(&name)
        .map(|l| l.password)
        .ok_or_else(|| {
            AppError::Fix("Portside couldn't read the saved password for this site.".into())
        })
}

/// Finish setting up a new site after a failed step (the Try again button).
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn resume_site(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    template: String,
    folder: String,
    domain: Option<String>,
    options: Option<std::collections::BTreeMap<String, String>>,
    email: Option<String>,
) -> AppResult<JobStarted> {
    let settings = current_settings(&state);
    sites::validate_new_name(&name)?;
    let domain = domain
        .filter(|d| !d.is_empty() && d != crate::hosts::DEFAULT_TLD && crate::hosts::valid_tld(d));
    let dir = PathBuf::from(&folder);
    if !dir.is_dir() {
        return Err(AppError::InvalidSettings(format!(
            "The folder for \"{name}\" is missing. Create the site again."
        )));
    }
    let tpl = resolve_template(&app, &settings, &template)?;
    let login = Logins::new(&app.path().app_data_dir()?).get(&name);
    let email = email
        .filter(|e| !e.trim().is_empty())
        .unwrap_or_else(|| sites::DEFAULT_EMAIL.to_string());
    sites::check_admin(sites::ADMIN_USER, &email, "")?;
    let extra = starter_extra(&tpl, &options.unwrap_or_default(), &email)?;
    let mut plan = plan_for(&tpl, &name, &dir, login.as_ref(), &extra);
    if let Some(d) = &domain {
        plan = sites::with_domain(plan, d, &dir);
    }
    let steps = sites::resume(plan, &dir);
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

/// Names of sites Portside created itself.
#[tauri::command]
pub fn created_sites(app: AppHandle) -> AppResult<Vec<String>> {
    Ok(sites::CreatedSites::new(&app.path().app_data_dir()?)
        .all()
        .into_iter()
        .map(|s| s.name)
        .collect())
}

/// Take a site off Portside's list only. Its files, settings and database
/// are left exactly as they are.
#[tauri::command]
pub async fn unlist_site(state: State<'_, SettingsState>, name: String) -> AppResult<bool> {
    ddev::validate_project_name(&name)?;
    let bin = ddev_binary(&state)?;
    let list = project_list_path(&bin).await?;
    let removed = sites::unregister(&list, &name)?;
    log::info!("unlisted {name} from {}: {removed}", list.display());
    Ok(removed)
}

/// Remove a site from DDEV. Its files stay where they are.
#[tauri::command]
pub async fn remove_site(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    keep_backup: bool,
    delete_files: Option<bool>,
) -> AppResult<JobStarted> {
    let delete_files = delete_files.unwrap_or(false);
    // In the sandbox, only sites Portside created may be deleted: an added
    // site is someone's real site, shared with their own DDEV.
    sandbox_allows(
        &app,
        &name,
        "deleted (sites you added can only be taken off the list)",
    )?;
    let bin = ddev_binary(&state)?;
    if delete_files {
        // Remember the folder now: once DDEV forgets the site, only this
        // record says which folder was its own.
        let (_, dir) = site_folder(&bin, &name).await?;
        check_trashable(&dir, &current_settings(&state))?;
        if let Ok(mut pending) = PENDING_TRASH.lock() {
            pending.insert(name.clone(), dir);
        }
    }
    sites::UnfinishedSetups::new(&app.path().app_data_dir()?).finish(&name);
    ddev::spawn_job(
        &app,
        bin,
        logs::remove_args(&name, keep_backup && !delete_files)?,
    )
}

/// Folders of removed sites waiting to go to the Trash (site to folder).
static PENDING_TRASH: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<String, PathBuf>>,
> = std::sync::LazyLock::new(Default::default);

/// A site folder may go to the Trash: a real folder with a .ddev folder,
/// and never a home folder, a sites folder or a drive's root.
fn check_trashable(dir: &std::path::Path, settings: &settings::Settings) -> AppResult<()> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let sites = effective_sites_folder(settings);
    let bad = dir.parent().is_none()
        || dir.components().count() < 3
        || home.as_deref() == Some(dir)
        || sites == dir
        || settings
            .watched_folders
            .iter()
            .any(|w| std::path::Path::new(w) == dir)
        || !dir.join(".ddev").is_dir();
    if bad {
        return Err(AppError::InvalidSettings(
            "Portside won't delete that folder: it holds more than this site. Remove the site, then delete its files yourself.".into(),
        ));
    }
    Ok(())
}

/// After a removal with "delete files", move the site's folder to the
/// Trash (Recycle Bin on Windows), so it can still be put back.
#[tauri::command]
pub async fn trash_removed_site(
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<String> {
    let dir = PENDING_TRASH
        .lock()
        .ok()
        .and_then(|mut p| p.remove(&name))
        .ok_or_else(|| {
            AppError::InvalidSettings("Nothing is waiting to be deleted for that site.".into())
        })?;
    let bin = ddev_binary(&state)?;
    if find_project(&bin, &name).await.is_ok() {
        return Err(AppError::Fix(
            "DDEV still has this site, so its files were kept.".into(),
        ));
    }
    check_trashable(&dir, &current_settings(&state))?;
    let shown = dir.display().to_string();
    tauri::async_runtime::spawn_blocking(move || trash::delete(&dir))
        .await
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?
        .map_err(|e| AppError::Fix(format!("The folder couldn't be moved to the Trash: {e}")))?;
    log::info!("{name}: folder moved to the Trash ({shown})");
    Ok(shown)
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
    let checks = doctor::run(settings.ddev_path.as_deref(), Some(&app)).await;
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

/// In the dev sandbox, a name already used by one of the developer's own
/// sites (outside the sandbox) would share its database. Never allow it.
fn owned_elsewhere(name: &str) -> bool {
    crate::devmode::sandbox_home().is_some()
        && crate::devmode::own_project_names()
            .iter()
            .any(|n| n == name)
}

async fn find_project(bin: &std::path::Path, name: &str) -> AppResult<Project> {
    ddev::validate_project_name(name)?;
    ddev::list(bin)
        .await?
        .into_iter()
        .find(|p| p.name == name)
        .ok_or_else(|| {
            AppError::Fix(format!(
                "Portside can't find the site \"{name}\" any more. Refresh the list and try again."
            ))
        })
}

/// In the sandbox, only sites Portside created may be changed in ways that
/// touch their database: an added site is someone's real site.
fn sandbox_allows(app: &AppHandle, name: &str, what: &str) -> AppResult<()> {
    if crate::devmode::sandbox_home().is_some()
        && !sites::CreatedSites::new(&app.path().app_data_dir()?).contains(name)
    {
        return Err(AppError::InvalidSettings(format!(
            "In the dev sandbox, only sites Portside created can be {what}."
        )));
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameStarted {
    #[serde(flatten)]
    job: JobStarted,
    /// Pass back to Try again, so it restores the same snapshot.
    snapshot: String,
}

/// Rename a site. Its files stay where they are; its database is carried
/// over in a snapshot (kept in the site's .ddev/db_snapshots folder).
/// `snapshot` and `folder` come from an earlier attempt (Try again).
#[tauri::command]
pub async fn rename_site(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    new_name: String,
    folder: String,
    snapshot: Option<String>,
) -> AppResult<RenameStarted> {
    ddev::validate_project_name(&name)?;
    sites::validate_new_name(&new_name)?;
    if new_name == name {
        return Err(AppError::InvalidSettings(
            "That's already this site's name.".into(),
        ));
    }
    sandbox_allows(&app, &name, "renamed")?;
    let bin = ddev_binary(&state)?;
    let list = ddev::list(&bin).await?;
    let old = list.iter().find(|p| p.name == name);
    let dir = old
        .map(|p| PathBuf::from(&p.approot))
        .unwrap_or_else(|| PathBuf::from(&folder));
    let config = std::fs::read_to_string(dir.join(".ddev").join("config.yaml")).map_err(|_| {
        AppError::Fix(format!(
            "Portside can't find the settings for \"{name}\" in its folder. Refresh the list and try again."
        ))
    })?;
    if let Some(p) = list.iter().find(|p| p.name == new_name) {
        if !crate::devmode::same_dir(&p.approot, &dir) {
            return Err(AppError::InvalidSettings(format!(
                "You already have a site called \"{new_name}\". Pick another name."
            )));
        }
    }
    if owned_elsewhere(&new_name) {
        return Err(AppError::InvalidSettings(format!(
            "You already have a site called \"{new_name}\". Pick another name."
        )));
    }
    if let Some(file) = sites::name_override(&dir) {
        return Err(AppError::Fix(format!(
            "This site's name is set in .ddev/{file}, which would undo a rename. Change the name there instead, then restart the site."
        )));
    }
    let snapshot = match snapshot {
        Some(s) if sites::valid_rename_snapshot(&s, &name) => s,
        Some(_) => {
            return Err(AppError::InvalidSettings(
                "That rename can't be resumed.".into(),
            ))
        }
        None => sites::rename_snapshot_name(&name),
    };
    let st = sites::RenameState {
        old_listed: old.is_some(),
        database: sites::uses_database(&config),
        snapshot_taken: sites::snapshot_exists(&dir, &snapshot),
    };
    if !st.old_listed && st.database && !st.snapshot_taken {
        return Err(AppError::Fix(format!(
            "Portside can't find the database backup for \"{name}\", so it won't finish the rename. Add the folder again to bring the site back."
        )));
    }
    let data = app.path().app_data_dir()?;
    Logins::new(&data).copy(&name, &new_name)?;
    let mut next = current_settings(&state);
    if let Some(b) = next.site_browsers.get(&name).cloned() {
        next.site_browsers.insert(new_name.clone(), b);
        settings::save(&app, &next)?;
        if let Ok(mut guard) = state.0.lock() {
            *guard = next;
        }
    }
    sites::CreatedSites::new(&data).rename(&name, &new_name)?;
    let steps = sites::plan_rename(&name, &new_name, &dir, &snapshot, st);
    log::info!("renaming {name} to {new_name} (snapshot {snapshot})");
    let preview = sites::preview(&steps, None);
    let job = ddev::spawn_steps(&app, bin, steps, preview)?;
    Ok(RenameStarted { job, snapshot })
}

/// Project types whose Admin button logs in with one click.
#[tauri::command]
pub fn admin_login_types(app: AppHandle, state: State<SettingsState>) -> AppResult<Vec<String>> {
    let dir = packs_dir(&app)?;
    Ok(packs::admin_login_types(
        Some(&dir),
        &current_settings(&state).enabled_packs,
    ))
}

/// A random token as hex, and its SHA-256 (hex).
fn login_token() -> AppResult<(String, String)> {
    use sha2::{Digest, Sha256};
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| AppError::Fix("Portside couldn't make a secure login link.".into()))?;
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let token = hex(&bytes);
    let hash = hex(&Sha256::digest(token.as_bytes()));
    Ok((token, hash))
}

/// Log in to a site's admin area with one click: returns a single-use
/// address for the UI to open in the default browser. Only for sites
/// Portside created with a saved login.
#[tauri::command]
pub async fn admin_login(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    user: Option<String>,
) -> AppResult<String> {
    let data = app.path().app_data_dir()?;
    let manual = "Use the Password button and log in yourself.";
    let login = Logins::new(&data).get(&name).ok_or_else(|| {
        AppError::Fix(format!(
            "Portside has no saved login for this site. {manual}"
        ))
    })?;
    if !sites::CreatedSites::new(&data).contains(&name) {
        return Err(AppError::Fix(format!(
            "One-click login only works for sites Portside created. {manual}"
        )));
    }
    let bin = ddev_binary(&state)?;
    let project = find_project(&bin, &name).await?;
    let kind = project.project_type.to_lowercase();
    let helper = packs::admin_login(
        Some(&packs_dir(&app)?),
        &current_settings(&state).enabled_packs,
        &kind,
    )
    .ok_or_else(|| {
        AppError::Fix(format!(
            "One-click login isn't available for this site. {manual}"
        ))
    })?;
    let dir = PathBuf::from(&project.approot);
    for (target, contents) in &helper.files {
        if !packs::safe_relative(target) {
            continue;
        }
        let path = dir.join(target);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(contents.as_str()) {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, contents)?;
            log::info!("added the admin login helper to {name}: {target}");
        }
    }
    // "Log in as" another user, or the saved admin.
    let who = match user {
        Some(u) if packs::safe_arg(&u) => u,
        Some(_) => {
            return Err(AppError::InvalidSettings(
                "That user name can't be used.".into(),
            ))
        }
        None => login.user.clone(),
    };
    let (token, hash) = login_token()?;
    let args: Vec<String> = helper
        .args
        .iter()
        .map(|a| a.replace("{user}", &who).replace("{tokenHash}", &hash))
        .collect();
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(90),
        crate::process::ddev_command(&bin, Some(&dir))
            .args(&args)
            .output(),
    )
    .await;
    let ok = matches!(&out, Ok(Ok(o)) if o.status.success());
    if !ok {
        if let Ok(Ok(o)) = &out {
            log::warn!(
                "admin login for {name} failed: {}",
                crate::process::decode(&o.stderr).trim()
            );
        } else {
            log::warn!("admin login for {name} failed to run");
        }
        return Err(AppError::Fix(format!(
            "Portside couldn't log you in automatically. Make sure the site is running. {manual}"
        )));
    }
    let base = [&project.primary_url, &project.httpsurl, &project.httpurl]
        .into_iter()
        .find(|u| !u.is_empty())
        .cloned()
        .unwrap_or_default();
    log::info!("admin login link made for {name}");
    Ok(format!(
        "{}{}",
        base.trim_end_matches('/'),
        helper.path.replace("{token}", &token)
    ))
}

async fn mail_base(state: &State<'_, SettingsState>, name: &str) -> AppResult<String> {
    let bin = ddev_binary(state)?;
    let p = find_project(&bin, name).await?;
    let base = crate::mail::base_url(&p.mailpit_url, &p.mailpit_https_url).ok_or_else(|| {
        AppError::Fix("This site has no mail inbox. Start the site, then try again.".into())
    })?;
    if !crate::mail::is_local(crate::mail::host_of(&base)).await {
        log::warn!("mail inbox address isn't on this computer: {base}");
        return Err(AppError::Fix(
            "Portside can't reach this site's mail inbox, because its address doesn't point at this computer. Check the site's hostnames, then try again.".into(),
        ));
    }
    Ok(base)
}

/// Emails a site has sent (DDEV catches them all; none leave the computer).
#[tauri::command]
pub async fn mail_list(
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<crate::mail::Inbox> {
    crate::mail::list(&mail_base(&state, &name).await?).await
}

#[tauri::command]
pub async fn mail_message(
    state: State<'_, SettingsState>,
    name: String,
    id: String,
) -> AppResult<crate::mail::MailMessage> {
    crate::mail::message(&mail_base(&state, &name).await?, &id).await
}

/// Delete every email in a site's inbox.
#[tauri::command]
pub async fn mail_clear(state: State<'_, SettingsState>, name: String) -> AppResult<()> {
    crate::mail::clear(&mail_base(&state, &name).await?).await
}

/// Settings: stop using the built-in engine (Windows), optionally removing
/// its Linux system with the sites inside it.
#[tauri::command]
pub async fn builtin_engine_off(app: AppHandle, remove: bool) -> AppResult<String> {
    if cfg!(target_os = "macos") {
        return crate::lima::turn_off(&app, remove).await;
    }
    crate::wsl::turn_off(&app, remove).await
}

#[cfg(test)]
mod tests {
    use super::sandbox_args;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn group_actions_only_reach_sandbox_sites() {
        let own = v(&["a", "b"]);
        assert_eq!(sandbox_args(v(&["poweroff"]), &own), v(&["stop", "a", "b"]));
        assert_eq!(
            sandbox_args(v(&["stop", "--all"]), &own),
            v(&["stop", "a", "b"])
        );
        assert_eq!(
            sandbox_args(v(&["start", "--all"]), &own),
            v(&["start", "a", "b"])
        );
    }

    #[test]
    fn group_actions_with_no_sandbox_sites_do_nothing() {
        assert_eq!(sandbox_args(v(&["poweroff"]), &[]), v(&["list"]));
        assert_eq!(sandbox_args(v(&["stop", "--all"]), &[]), v(&["list"]));
    }

    #[test]
    fn single_site_actions_are_unchanged() {
        let own = v(&["a"]);
        assert_eq!(sandbox_args(v(&["start", "a"]), &own), v(&["start", "a"]));
        assert_eq!(
            sandbox_args(v(&["restart", "a"]), &own),
            v(&["restart", "a"])
        );
        assert_eq!(sandbox_args(v(&["list", "-j"]), &own), v(&["list", "-j"]));
    }
}

/// The site's PHP limits (from .ddev/php/portside.ini).
#[tauri::command]
pub async fn php_limits(
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<crate::dbtools::PhpLimits> {
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    Ok(crate::dbtools::PhpLimits::read(&dir))
}

/// Save PHP limits, then restart the site if it's running. Returns no job
/// when the site is stopped (the limits apply at its next start).
#[tauri::command]
pub async fn set_php_limits(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    limits: crate::dbtools::PhpLimits,
) -> AppResult<Option<JobStarted>> {
    let limits = crate::dbtools::PhpLimits {
        memory_limit: limits.memory_limit.trim().to_string(),
        upload_max_filesize: limits.upload_max_filesize.trim().to_string(),
        post_max_size: limits.post_max_size.trim().to_string(),
        max_execution_time: limits.max_execution_time.trim().to_string(),
    };
    if let Some(problem) = limits.problem() {
        return Err(AppError::InvalidSettings(problem));
    }
    sandbox_allows(&app, &name, "reconfigured")?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    limits.write(&dir)?;
    log::info!("{name}: PHP limits saved");
    if project.status.to_lowercase().starts_with("running") {
        return start_job(&app, bin, vec![ddev::Step::new(&["restart"]).in_dir(&dir)]).map(Some);
    }
    Ok(None)
}

fn git_bin() -> AppResult<PathBuf> {
    crate::git::binary()
        .ok_or_else(|| AppError::Fix("Git isn't installed on this computer.".into()))
}

/// Git status for a site's folder.
#[tauri::command]
pub async fn git_status(
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<crate::git::Status> {
    let Some(git) = crate::git::binary() else {
        return Ok(crate::git::Status::default());
    };
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    if crate::git::run(&git, &dir, &["rev-parse", "--show-toplevel"], 15)
        .await
        .is_err()
    {
        return Ok(crate::git::Status {
            installed: true,
            ..Default::default()
        });
    }
    let out = crate::git::run(
        &git,
        &dir,
        &[
            "status",
            "--porcelain=v1",
            "--branch",
            "-z",
            "--untracked-files=all",
        ],
        30,
    )
    .await?;
    let mut status = crate::git::parse_status(&out);
    status.identity = crate::git::run(&git, &dir, &["config", "user.email"], 10)
        .await
        .is_ok_and(|e| !e.trim().is_empty());
    Ok(status)
}

/// The changes in one file, as a diff (new files show in full).
#[tauri::command]
pub async fn git_diff(
    state: State<'_, SettingsState>,
    name: String,
    path: String,
) -> AppResult<String> {
    if !crate::git::safe_path(&path) {
        return Err(AppError::InvalidSettings(
            "That file can't be shown.".into(),
        ));
    }
    let git = git_bin()?;
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let diff = crate::git::run(
        &git,
        &dir,
        &["diff", "HEAD", "--no-ext-diff", "--", &path],
        30,
    )
    .await
    .unwrap_or_default();
    if !diff.trim().is_empty() {
        return Ok(diff.chars().take(200_000).collect());
    }
    // New (untracked) file: show it as added.
    let full = dir.join(&path);
    let text = std::fs::read(&full)
        .map(|b| crate::process::decode(&b))
        .unwrap_or_default();
    Ok(text
        .lines()
        .take(2000)
        .map(|l| format!("+{l}"))
        .collect::<Vec<_>>()
        .join("\n"))
}

/// Commit all changes (or only `paths`). `name`/`email` are used for this
/// commit only when Git has none, and never saved.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn git_commit(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    message: String,
    paths: Vec<String>,
    author_name: Option<String>,
    author_email: Option<String>,
) -> AppResult<()> {
    let message = message.trim();
    if message.is_empty() || message.len() > 5000 {
        return Err(AppError::InvalidSettings(
            "Write a short message about what changed.".into(),
        ));
    }
    if paths.iter().any(|p| !crate::git::safe_path(p)) {
        return Err(AppError::InvalidSettings(
            "Some of those files can't be committed.".into(),
        ));
    }
    sandbox_allows(&app, &name, "changed")?;
    let git = git_bin()?;
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let mut add: Vec<&str> = vec!["add", "-A", "--"];
    add.extend(paths.iter().map(String::as_str));
    crate::git::run(&git, &dir, &add, 60).await?;
    let mut args: Vec<String> = Vec::new();
    for (key, v) in [("user.name", &author_name), ("user.email", &author_email)] {
        if let Some(v) = v.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            if !crate::git::safe_identity(v) {
                return Err(AppError::InvalidSettings(
                    "That name or email can't be used.".into(),
                ));
            }
            args.push("-c".into());
            args.push(format!("{key}={v}"));
        }
    }
    args.extend([
        "commit".into(),
        "-m".into(),
        message.to_string(),
        "--".into(),
    ]);
    args.extend(paths.iter().cloned());
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    crate::git::run(&git, &dir, &refs, 60).await?;
    log::info!("{name}: git commit");
    Ok(())
}

/// Pull (fast-forward only) or push the current branch.
#[tauri::command]
pub async fn git_sync(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    push: bool,
) -> AppResult<String> {
    sandbox_allows(&app, &name, "changed")?;
    let git = git_bin()?;
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let args: &[&str] = if push {
        &["push"]
    } else {
        &["pull", "--ff-only"]
    };
    let out = crate::git::run(&git, &dir, args, 120).await?;
    log::info!("{name}: git {}", args[0]);
    Ok(ddev::first_line(&out))
}

/// Start a repository in the site's folder, with a small .gitignore if it
/// has none. Nothing is committed.
#[tauri::command]
pub async fn git_init(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<()> {
    sandbox_allows(&app, &name, "changed")?;
    let git = git_bin()?;
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    crate::git::run(&git, &dir, &["init"], 30).await?;
    let ignore = dir.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(ignore, crate::git::GITIGNORE)?;
    }
    log::info!("{name}: git init");
    Ok(())
}

/// Other apps' sites that switched-on Packs can copy.
#[tauri::command]
pub async fn import_sources(
    app: AppHandle,
    state: State<'_, SettingsState>,
) -> AppResult<Vec<packs::ImportSource>> {
    let defs = packs::import_sources(
        Some(&packs_dir(&app)?),
        &current_settings(&state).enabled_packs,
    );
    let home = app.path().home_dir()?;
    tauri::async_runtime::spawn_blocking(move || {
        defs.into_iter()
            .map(|def| packs::ImportSource {
                sites: def.sites(&home),
                def,
            })
            .filter(|s| !s.sites.is_empty())
            .collect()
    })
    .await
    .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))
}

/// A new DDEV site copied from another app's site. The original is only
/// read: its files are copied and its database dump imported.
#[tauri::command]
pub async fn import_from_source(
    app: AppHandle,
    state: State<'_, SettingsState>,
    source: String,
    site: String,
    name: String,
    domain: Option<String>,
    parent: Option<String>,
) -> AppResult<FromFiles> {
    let settings = current_settings(&state);
    let def = packs::import_sources(Some(&packs_dir(&app)?), &settings.enabled_packs)
        .into_iter()
        .find(|s| s.id == source)
        .ok_or_else(|| {
            AppError::InvalidSettings(
                "That app isn't available. Switch its Pack on in Settings.".into(),
            )
        })?;
    let home = app.path().home_dir()?;
    let found = def
        .sites(&home)
        .into_iter()
        .find(|s| s.folder == site)
        .ok_or_else(|| {
            AppError::InvalidSettings(format!("That site isn't in {} any more.", def.label))
        })?;
    let from = PathBuf::from(&found.folder).join(&def.files);
    if !def
        .project_type
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
    {
        return Err(AppError::InvalidSettings(
            "That Pack's project type isn't valid.".into(),
        ));
    }
    let domain = clean_domain(domain, &settings)?;
    let bin = ddev_binary(&state)?;
    name_is_free(&bin, &name).await?;
    if let Some(d) = &domain {
        crate::hosts::add(&crate::hosts::missing(&[format!("{name}.{d}")]).await).await?;
    }
    let parent = parent
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| effective_sites_folder(&settings));
    let dir = sites::prepare_folder(&parent, &name)?;
    let (src, dest) = (from.clone(), dir.clone());
    let files = tauri::async_runtime::spawn_blocking(move || crate::backup::copy_site(&src, &dest))
        .await
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))??;
    sites::CreatedSites::new(&app.path().app_data_dir()?).add(&name, &dir)?;
    let mut config = config_step(&dir, &name, domain.as_deref(), true);
    config
        .args
        .push(format!("--project-type={}", def.project_type));
    let mut steps = vec![config, ddev::Step::new(&["start", "-y"]).in_dir(&dir)];
    if !found.database.is_empty() {
        let path = ddev_path(&bin, &found.database)?;
        steps.push(ddev::Step::new(&["import-db", &format!("--file={path}")]).in_dir(&dir));
    }
    let url = format!(
        "https://{name}.{}",
        domain.as_deref().unwrap_or("ddev.site")
    );
    for cmd in &def.after {
        let args: Vec<String> = cmd.iter().map(|a| a.replace("{siteUrl}", &url)).collect();
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        steps.push(ddev::Step::new(&refs).in_dir(&dir));
    }
    log::info!("{name}: copied from {} ({files} files)", def.label);
    let job = start_job(&app, bin, steps)?;
    Ok(FromFiles {
        job,
        folder: dir.display().to_string(),
        files,
        database: found.database,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseChoice {
    /// "type:version", e.g. "mariadb:10.11".
    current: String,
    choices: Vec<String>,
}

/// The site's database server and the ones it can move to.
#[tauri::command]
pub async fn database_version(
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<DatabaseChoice> {
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let yaml = std::fs::read_to_string(dir.join(".ddev").join("config.yaml")).unwrap_or_default();
    let current = crate::dbtools::read_database(&yaml);
    let choices = if current.starts_with("postgres") {
        Vec::new()
    } else {
        crate::dbtools::DATABASES
            .iter()
            .map(|s| s.to_string())
            .collect()
    };
    Ok(DatabaseChoice { current, choices })
}

/// Move the site's database to another server version: a snapshot first,
/// then DDEV's own migration (export, switch, import).
#[tauri::command]
pub async fn set_database_version(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    target: String,
) -> AppResult<JobStarted> {
    if !crate::dbtools::DATABASES.contains(&target.as_str()) {
        return Err(AppError::InvalidSettings(
            "Pick a database from the list.".into(),
        ));
    }
    sandbox_allows(&app, &name, "reconfigured")?;
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    if let Some(file) = crate::dbtools::override_for(&dir, "database") {
        return Err(AppError::Fix(format!(
            "This site sets its database in .ddev/{file}, which would undo the change. Change it there instead."
        )));
    }
    prune_auto_snapshots(&app, &state, &name, &dir);
    let snap = format!("{name}_before-database_{}", crate::dbtools::now_secs());
    let steps = vec![
        ddev::Step::new(&["start", "-y"]).in_dir(&dir),
        ddev::Step::new(&["snapshot", &format!("--name={snap}")]).in_dir(&dir),
        ddev::Step::new(&["debug", "migrate-database", &target]).in_dir(&dir),
    ];
    log::info!("{name}: database to {target}");
    start_job(&app, bin, steps)
}

/// Link the site's repository to a remote (named origin) and push the
/// current branch to it.
#[tauri::command]
pub async fn git_link_remote(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    url: String,
) -> AppResult<String> {
    let url = url.trim().to_string();
    if !crate::git::safe_remote(&url) {
        return Err(AppError::InvalidSettings(
            "Use the repository's https:// or SSH address (for example git@host:you/site.git)."
                .into(),
        ));
    }
    sandbox_allows(&app, &name, "changed")?;
    let git = git_bin()?;
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let has_origin = crate::git::run(&git, &dir, &["remote", "get-url", "origin"], 10)
        .await
        .is_ok();
    let set: &[&str] = if has_origin {
        &["remote", "set-url", "origin", &url]
    } else {
        &["remote", "add", "origin", &url]
    };
    crate::git::run(&git, &dir, set, 15).await?;
    log::info!("{name}: git remote linked");
    let out = crate::git::run(&git, &dir, &["push", "-u", "origin", "HEAD"], 180).await?;
    Ok(ddev::first_line(&out))
}

/// Run a one-click action from a Pack (a snapshot first when it asks).
#[tauri::command]
pub async fn site_action_run(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    action: String,
) -> AppResult<JobStarted> {
    sandbox_allows(&app, &name, "changed")?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    let (actions, _) = packs::site_actions(
        Some(&packs_dir(&app)?),
        &current_settings(&state).enabled_packs,
        &project.project_type.to_lowercase(),
    );
    let def = actions
        .into_iter()
        .find(|a| a.id == action)
        .ok_or_else(|| {
            AppError::InvalidSettings("That action isn't available for this site.".into())
        })?;
    let mut steps = vec![ddev::Step::new(&["start", "-y"]).in_dir(&dir)];
    if def.snapshot_first {
        prune_auto_snapshots(&app, &state, &name, &dir);
        let snap = format!("{name}_before-{}_{}", def.id, crate::dbtools::now_secs());
        steps.push(ddev::Step::new(&["snapshot", &format!("--name={snap}")]).in_dir(&dir));
    }
    for st in &def.steps {
        let refs: Vec<&str> = st.iter().map(String::as_str).collect();
        steps.push(ddev::Step::new(&refs).in_dir(&dir));
    }
    log::info!("{name}: {}", def.id);
    start_job(&app, bin, steps)
}

#[tauri::command]
pub fn library_list(app: AppHandle) -> AppResult<Vec<crate::library::Item>> {
    Ok(crate::library::Library::new(&app.path().app_data_dir()?).list())
}

/// Copy files into the Library. Returns the Library's new list.
#[tauri::command]
pub async fn library_add(
    app: AppHandle,
    paths: Vec<String>,
) -> AppResult<Vec<crate::library::Item>> {
    let lib = crate::library::Library::new(&app.path().app_data_dir()?);
    tauri::async_runtime::spawn_blocking(move || {
        for p in &paths {
            lib.add(std::path::Path::new(p))?;
        }
        Ok(lib.list())
    })
    .await
    .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?
}

#[tauri::command]
pub fn library_remove(app: AppHandle, file: String) -> AppResult<Vec<crate::library::Item>> {
    let lib = crate::library::Library::new(&app.path().app_data_dir()?);
    lib.remove(&file)?;
    Ok(lib.list())
}

/// Install a Library file into a site the way a Pack says. The file is
/// copied into the site folder, installed, then removed from the site.
#[tauri::command]
pub async fn library_install(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    file: String,
    install: String,
) -> AppResult<JobStarted> {
    sandbox_allows(&app, &name, "changed")?;
    let source = crate::library::Library::new(&app.path().app_data_dir()?).path(&file)?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    let (_, installs) = packs::site_actions(
        Some(&packs_dir(&app)?),
        &current_settings(&state).enabled_packs,
        &project.project_type.to_lowercase(),
    );
    let def = installs
        .into_iter()
        .find(|d| d.id == install)
        .ok_or_else(|| {
            AppError::InvalidSettings(
                "That way of installing isn't available for this site.".into(),
            )
        })?;
    let lower = file.to_lowercase();
    if !def
        .extensions
        .iter()
        .any(|e| lower.ends_with(&e.to_lowercase()))
    {
        return Err(AppError::InvalidSettings(format!(
            "{} needs a {} file.",
            def.label,
            def.extensions.join(" or ")
        )));
    }
    let folder = dir.join(crate::library::SITE_DIR);
    std::fs::create_dir_all(&folder)?;
    std::fs::copy(&source, folder.join(&file))?;
    let inside = format!("/var/www/html/{}/{file}", crate::library::SITE_DIR);
    let args: Vec<String> = def
        .args
        .iter()
        .map(|a| a.replace("{file}", &inside))
        .collect();
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut steps = vec![ddev::Step::new(&["start", "-y"]).in_dir(&dir)];
    // With Mutagen file syncing (common on macOS), make sure the container
    // has the file before installing it.
    if let Ok(out) = crate::process::capture_ddev(&bin, &["describe", "-j", &name]).await {
        if out.stdout.contains("\"mutagen_enabled\":true") {
            steps.push(ddev::Step::new(&["mutagen", "sync"]).in_dir(&dir));
        }
    }
    steps.push(ddev::Step::new(&refs).in_dir(&dir));
    let cleanup = format!("rm -rf /var/www/html/{}", crate::library::SITE_DIR);
    steps.push(ddev::Step::new(&["exec", &cleanup]).in_dir(&dir));
    log::info!("{name}: installing {file} ({})", def.id);
    start_job(&app, bin, steps)
}

/// Notes and Git branches for the site list, keyed by site name. Read
/// from Portside's data and each site's .git/HEAD, so it stays fast.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteExtras {
    notes: std::collections::BTreeMap<String, String>,
    branches: std::collections::BTreeMap<String, String>,
}

#[tauri::command]
pub async fn site_extras(
    app: AppHandle,
    folders: std::collections::BTreeMap<String, String>,
) -> AppResult<SiteExtras> {
    let notes = sites::SiteNotes::new(&app.path().app_data_dir()?).all();
    let branches = tauri::async_runtime::spawn_blocking(move || {
        folders
            .into_iter()
            .filter_map(|(name, dir)| Some((name, sites::git_branch(std::path::Path::new(&dir))?)))
            .collect()
    })
    .await
    .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?;
    Ok(SiteExtras { notes, branches })
}

#[tauri::command]
pub fn set_site_note(app: AppHandle, name: String, note: String) -> AppResult<()> {
    ddev::validate_project_name(&name)?;
    sites::SiteNotes::new(&app.path().app_data_dir()?).set(&name, &note)
}

/// A site backup's files archive (made now) and the steps that save its
/// database (none when the site has no database).
pub struct BackupPlan {
    pub files: PathBuf,
    pub database: Option<PathBuf>,
    pub steps: Vec<ddev::Step>,
}

pub async fn plan_backup(
    bin: &std::path::Path,
    name: &str,
    src: &std::path::Path,
    out_dir: &std::path::Path,
    stamp: &str,
) -> AppResult<BackupPlan> {
    if out_dir.starts_with(src) {
        return Err(AppError::InvalidSettings(
            "Pick a folder outside the site.".into(),
        ));
    }
    let files = out_dir.join(format!("{name}-{stamp}-files.tar.gz"));
    let (from, to) = (src.to_path_buf(), files.clone());
    let count =
        tauri::async_runtime::spawn_blocking(move || crate::backup::archive_site(&from, &to))
            .await
            .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))??;
    log::info!("{name}: backup to {} ({count} files)", out_dir.display());
    let yaml = std::fs::read_to_string(src.join(".ddev").join("config.yaml")).unwrap_or_default();
    if !sites::uses_database(&yaml) {
        return Ok(BackupPlan {
            files,
            database: None,
            steps: Vec::new(),
        });
    }
    let db = out_dir.join(format!("{name}-{stamp}-database.sql.gz"));
    let inside = ddev_path(bin, &db.to_string_lossy())?;
    Ok(BackupPlan {
        files,
        database: Some(db),
        steps: vec![
            ddev::Step::new(&["start", "-y"]).in_dir(src),
            ddev::Step::new(&["export-db", &format!("--file={inside}")]).in_dir(src),
        ],
    })
}

/// Back up a site to a folder: its files as a .tar.gz now, its database
/// as a .sql.gz in the job that follows. Both can be used with "From a
/// backup". The site itself isn't changed.
#[tauri::command]
pub async fn backup_site(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    folder: String,
    stamp: Option<String>,
) -> AppResult<BackupStarted> {
    let out_dir = PathBuf::from(&folder);
    if !out_dir.is_dir() {
        return Err(AppError::InvalidSettings(
            "Pick a folder for the backup.".into(),
        ));
    }
    let bin = ddev_binary(&state)?;
    let (project, src) = site_folder(&bin, &name).await?;
    // The person's local time from the app, or UTC.
    let stamp = stamp
        .filter(|s| crate::autobackup::valid_stamp(s))
        .unwrap_or_else(|| crate::dbtools::date_stamp(crate::dbtools::now_secs()));
    let plan = plan_backup(&bin, &name, &src, &out_dir, &stamp).await?;
    let steps = if plan.steps.is_empty() {
        vec![ddev::Step::new(&["describe", &project.name]).in_dir(&src)]
    } else {
        plan.steps
    };
    Ok(BackupStarted {
        job: start_job(&app, bin, steps)?,
        files: plan.files.display().to_string(),
        database: plan
            .database
            .map(|d| d.display().to_string())
            .unwrap_or_default(),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupStarted {
    job: JobStarted,
    files: String,
    database: String,
}

/// Show the sites in the tray menu (the UI sends them, pinned first).
#[tauri::command]
pub fn set_tray_sites(app: AppHandle, sites: Vec<crate::shell::TraySite>) -> AppResult<()> {
    let sites: Vec<_> = sites
        .into_iter()
        .filter(|s| ddev::validate_project_name(&s.name).is_ok())
        .collect();
    crate::shell::set_tray_sites(&app, &sites)?;
    Ok(())
}

/// Back up every running site to the automatic backups folder now.
/// Returns how many sites were backed up.
#[tauri::command]
pub async fn auto_backup_now(app: AppHandle) -> AppResult<usize> {
    Ok(crate::autobackup::run_once(&app, true).await)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenceView {
    #[serde(flatten)]
    def: packs::LicenceKeyDef,
    /// A key is saved on this computer (the key itself is never sent).
    saved: bool,
}

fn licence_defs(
    app: &AppHandle,
    state: &State<'_, SettingsState>,
    kind: &str,
) -> AppResult<Vec<packs::LicenceKeyDef>> {
    Ok(packs::licence_keys(
        Some(&packs_dir(app)?),
        &current_settings(state).enabled_packs,
        &kind.to_lowercase(),
    ))
}

/// Licence keys Packs offer for a project type, and which are saved.
#[tauri::command]
pub fn licence_list(
    app: AppHandle,
    state: State<'_, SettingsState>,
    kind: String,
) -> AppResult<Vec<LicenceView>> {
    let store = Logins::licences(&app.path().app_data_dir()?);
    Ok(licence_defs(&app, &state, &kind)?
        .into_iter()
        .map(|def| LicenceView {
            saved: store.has(&format!("licence:{}", def.id)),
            def,
        })
        .collect())
}

/// Save a licence key on this computer (system keychain where there is one).
#[tauri::command]
pub fn licence_save(app: AppHandle, id: String, key: String) -> AppResult<()> {
    let key = key.trim().to_string();
    if !packs::valid_licence(&key) {
        return Err(AppError::InvalidSettings(
            "That doesn't look like a licence key. Paste it exactly as you got it.".into(),
        ));
    }
    if id.is_empty()
        || id.len() > 40
        || !id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(AppError::InvalidSettings(
            "That licence isn't known.".into(),
        ));
    }
    Logins::licences(&app.path().app_data_dir()?).save(
        &format!("licence:{id}"),
        &SiteLogin {
            user: id.clone(),
            password: key,
        },
    )?;
    log::info!("licence key saved: {id}");
    Ok(())
}

#[tauri::command]
pub fn licence_forget(app: AppHandle, id: String) -> AppResult<()> {
    Logins::licences(&app.path().app_data_dir()?).forget(&format!("licence:{id}"))?;
    log::info!("licence key removed: {id}");
    Ok(())
}

/// Add a saved licence key to a site, the way its Pack says. The key is
/// hidden in the command shown and logged.
#[tauri::command]
pub async fn licence_apply(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    id: String,
) -> AppResult<JobStarted> {
    sandbox_allows(&app, &name, "changed")?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    let def = licence_defs(&app, &state, &project.project_type)?
        .into_iter()
        .find(|d| d.id == id)
        .ok_or_else(|| {
            AppError::InvalidSettings("That licence isn't available for this site.".into())
        })?;
    let key = Logins::licences(&app.path().app_data_dir()?)
        .get(&format!("licence:{id}"))
        .map(|l| l.password)
        .filter(|k| packs::valid_licence(k))
        .ok_or_else(|| AppError::InvalidSettings("Save the licence key first.".into()))?;
    let args: Vec<String> = def.apply.iter().map(|a| a.replace("{key}", &key)).collect();
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let steps = vec![
        ddev::Step::new(&["start", "-y"]).in_dir(&dir),
        ddev::Step::new(&refs).in_dir(&dir),
    ];
    let shown = sites::preview_hiding(&steps, Some(&key), "LICENCE_KEY");
    log::info!("{name}: adding licence {id}");
    ddev::spawn_steps(&app, bin, steps, shown)
}

/// HTTP status codes for running sites' addresses (only local ones).
#[tauri::command]
pub async fn site_statuses(urls: Vec<String>) -> BTreeMap<String, u16> {
    crate::mail::statuses(urls).await
}

/// DDEV's own hosting connections ("providers") a site has, from
/// `.ddev/providers/*.yaml` (examples and DDEV's notes are left out).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    pub name: String,
    /// What the file can do: "db-pull", "files-pull", "db-push", "files-push".
    pub can: Vec<String>,
}

pub fn read_environments(dir: &std::path::Path) -> Vec<Environment> {
    let mut out: Vec<Environment> = std::fs::read_dir(dir.join(".ddev").join("providers"))
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let file = e.file_name().into_string().ok()?;
            let name = file.strip_suffix(".yaml")?.to_string();
            if name.is_empty() || name.contains('.') || !ddev::validate_project_name(&name).is_ok()
            {
                return None;
            }
            let yaml = std::fs::read_to_string(e.path()).ok()?;
            let has = |key: &str| {
                yaml.lines()
                    .any(|l| l.trim_end().starts_with(&format!("{key}:")))
            };
            let can: Vec<String> = [
                ("db_pull_command", "db-pull"),
                ("files_pull_command", "files-pull"),
                ("db_push_command", "db-push"),
                ("files_push_command", "files-push"),
            ]
            .iter()
            .filter(|(k, _)| has(k))
            .map(|(_, v)| v.to_string())
            .collect();
            (!can.is_empty()).then_some(Environment { name, can })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[tauri::command]
pub async fn site_environments(
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<Vec<Environment>> {
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    Ok(read_environments(&dir))
}

/// Pull from (or, with `push`, push to) one of the site's DDEV providers:
/// `what` is "db", "files" or "both". Pulling takes a database snapshot
/// first. Pushing changes the other environment, so the UI asks for the
/// site name before calling this with `confirm` set to it.
#[tauri::command]
pub async fn environment_sync(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    environment: String,
    what: String,
    push: bool,
    confirm: Option<String>,
) -> AppResult<JobStarted> {
    sandbox_allows(&app, &name, "changed")?;
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let env = read_environments(&dir)
        .into_iter()
        .find(|e| e.name == environment)
        .ok_or_else(|| {
            AppError::InvalidSettings("That environment isn't set up for this site.".into())
        })?;
    if push && confirm.as_deref() != Some(name.as_str()) {
        return Err(AppError::InvalidSettings(
            "Type the site name to confirm the push.".into(),
        ));
    }
    let verb = if push { "push" } else { "pull" };
    let skip = match what.as_str() {
        "db" => Some("--skip-files"),
        "files" => Some("--skip-db"),
        "both" => None,
        _ => {
            return Err(AppError::InvalidSettings(
                "Choose the database, files or both.".into(),
            ))
        }
    };
    let needs = |part: &str| env.can.iter().any(|c| c == &format!("{part}-{verb}"));
    if (what != "files" && !needs("db")) || (what != "db" && !needs("files")) {
        return Err(AppError::InvalidSettings(format!(
            "{environment} can't {verb} that."
        )));
    }
    let mut steps = vec![ddev::Step::new(&["start", "-y"]).in_dir(&dir)];
    if !push && what != "files" {
        prune_auto_snapshots(&app, &state, &name, &dir);
        let snap = format!("{name}_before-pull_{}", crate::dbtools::now_secs());
        steps.push(ddev::Step::new(&["snapshot", &format!("--name={snap}")]).in_dir(&dir));
    }
    let mut args = vec![verb, environment.as_str(), "-y"];
    if let Some(flag) = skip {
        args.push(flag);
    }
    steps.push(ddev::Step::new(&args).in_dir(&dir));
    log::info!("{name}: {verb} {what} with {environment}");
    start_job(&app, bin, steps)
}

/// Open the site's database in a web database tool (Adminer or
/// phpMyAdmin), adding DDEV's official add-on for it first if needed.
#[tauri::command]
pub async fn open_db_web(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    tool: String,
) -> AppResult<JobStarted> {
    let (addon, command) = match tool.as_str() {
        "adminer" => ("ddev/ddev-adminer", "adminer"),
        "phpmyadmin" => ("ddev/ddev-phpmyadmin", "phpmyadmin"),
        _ => {
            return Err(AppError::InvalidSettings(
                "Pick Adminer or phpMyAdmin.".into(),
            ))
        }
    };
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let installed = dir
        .join(".ddev")
        .join(format!("docker-compose.{command}.yaml"))
        .exists();
    let mut steps = Vec::new();
    if !installed {
        sandbox_allows(&app, &name, "changed")?;
        steps.push(ddev::Step::new(&["add-on", "get", addon]).in_dir(&dir));
        steps.push(ddev::Step::new(&["restart"]).in_dir(&dir));
    } else {
        steps.push(ddev::Step::new(&["start", "-y"]).in_dir(&dir));
    }
    steps.push(ddev::Step::new(&[command]).in_dir(&dir));
    log::info!("{name}: opening {command}");
    start_job(&app, bin, steps)
}

/// Scratch sites and when each is deleted (seconds since 1970).
#[tauri::command]
pub fn scratch_sites(app: AppHandle) -> AppResult<BTreeMap<String, u64>> {
    Ok(crate::scratch::Scratch::new(&app.path().app_data_dir()?).all())
}

/// Mark a site Portside made as scratch: deleted with its folder after
/// `days`, unless kept.
#[tauri::command]
pub fn mark_scratch(app: AppHandle, name: String, days: u32) -> AppResult<()> {
    let data = app.path().app_data_dir()?;
    if !sites::CreatedSites::new(&data).contains(&name) {
        return Err(AppError::InvalidSettings(
            "Only sites Portside made can be scratch sites.".into(),
        ));
    }
    crate::scratch::Scratch::new(&data).mark(&name, days)
}

#[tauri::command]
pub fn keep_site(app: AppHandle, name: String) -> AppResult<()> {
    crate::scratch::Scratch::new(&app.path().app_data_dir()?).keep(&name)
}

#[tauri::command]
pub fn servers_list(app: AppHandle, name: String) -> AppResult<Vec<crate::scratch::Server>> {
    Ok(crate::scratch::Servers::new(&app.path().app_data_dir()?).for_site(&name))
}

#[tauri::command]
pub fn server_save(
    app: AppHandle,
    name: String,
    server: crate::scratch::Server,
) -> AppResult<Vec<crate::scratch::Server>> {
    ddev::validate_project_name(&name)?;
    let store = crate::scratch::Servers::new(&app.path().app_data_dir()?);
    store.save(&name, server)?;
    Ok(store.for_site(&name))
}

#[tauri::command]
pub fn server_remove(
    app: AppHandle,
    name: String,
    server: String,
) -> AppResult<Vec<crate::scratch::Server>> {
    let store = crate::scratch::Servers::new(&app.path().app_data_dir()?);
    store.remove(&name, &server)?;
    Ok(store.for_site(&name))
}

fn find_server(app: &AppHandle, name: &str, server: &str) -> AppResult<crate::scratch::Server> {
    let srv = crate::scratch::Servers::new(&app.path().app_data_dir()?)
        .for_site(name)
        .into_iter()
        .find(|s| s.name == server)
        .ok_or_else(|| {
            AppError::InvalidSettings("That server isn't set up for this site.".into())
        })?;
    if let Some(p) = srv.problem() {
        return Err(AppError::InvalidSettings(p.into()));
    }
    Ok(srv)
}

fn server_pull_def(
    app: &AppHandle,
    state: &State<'_, SettingsState>,
    kind: &str,
) -> AppResult<Option<packs::ServerPullDef>> {
    Ok(packs::server_pull(
        Some(&packs_dir(app)?),
        &current_settings(state).enabled_packs,
        &kind.to_lowercase(),
    ))
}

/// What an upload (`down` false) or download would change: a dry run,
/// listed file by file. Nothing is changed.
#[tauri::command]
pub async fn server_plan(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    server: String,
    down: bool,
) -> AppResult<crate::scratch::FlightPlan> {
    let srv = find_server(&app, &name, &server)?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    if !project.status.to_lowercase().starts_with("running") {
        return Err(AppError::Fix("Start the site first.".into()));
    }
    let skip = server_pull_def(&app, &state, &project.project_type)?
        .map(|d| d.never_sync)
        .unwrap_or_default();
    let cmd = if down {
        srv.rsync_pull(true, &skip)
    } else {
        srv.rsync(true, &skip)
    };
    let out = run_in_site(&bin, &dir, &["exec".to_string(), cmd], 300).await?;
    let mut plan = crate::scratch::parse_itemize(&out);
    if !down {
        // Drift check: what changed on the server since this site's copy.
        if let Ok(newer) = run_in_site(
            &bin,
            &dir,
            &["exec".to_string(), srv.rsync_newer_on_server(&skip)],
            300,
        )
        .await
        {
            plan.newer_on_server = crate::scratch::parse_itemize(&newer)
                .items
                .into_iter()
                .filter(|(kind, _)| kind == "changed")
                .map(|(_, path)| path)
                .take(200)
                .collect();
        }
    }
    Ok(plan)
}

/// Compare the site with a server: PHP, database, web server and PHP
/// extensions. Reads the server only.
#[tauri::command]
pub async fn server_parity(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    server: String,
) -> AppResult<crate::parity::Parity> {
    let srv = find_server(&app, &name, &server)?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    if !project.status.to_lowercase().starts_with("running") {
        return Err(AppError::Fix("Start the site first.".into()));
    }
    let out = run_in_site(
        &bin,
        &dir,
        &["exec".to_string(), srv.ssh(crate::parity::PROBE)],
        90,
    )
    .await
    .map_err(|_| {
        AppError::Fix(
            "Portside couldn't read the server's versions over SSH. Check the server's details, and that your SSH key is loaded (Environments > Use my SSH keys).".into(),
        )
    })?;
    let remote = crate::parity::parse_remote(&out);
    let local_ext = run_in_site(&bin, &dir, &["exec".to_string(), "php -m".to_string()], 60)
        .await
        .map(|o| crate::parity::extensions(&o))
        .unwrap_or_default();
    let cfg = current_config(&bin, &name, &dir).await?;
    let yaml = std::fs::read_to_string(dir.join(".ddev").join("config.yaml")).unwrap_or_default();
    let db = crate::dbtools::read_database(&yaml);
    log::info!("{name}: parity check against {server}");
    Ok(crate::parity::compare(
        &cfg.php,
        &db,
        &cfg.webserver,
        &local_ext,
        &remote,
        crate::dbtools::PHP_VERSIONS,
        crate::dbtools::DATABASES,
    ))
}

/// The window size for a responsive preview.
pub fn preview_size(size: &str) -> Option<(f64, f64, &'static str)> {
    match size {
        "phone" => Some((390.0, 844.0, "phone")),
        "tablet" => Some((820.0, 1180.0, "tablet")),
        "laptop" => Some((1280.0, 800.0, "laptop")),
        _ => None,
    }
}

/// Open the site in a plain window at a phone, tablet or laptop size, to
/// check how it responds. The window shows the site only: it has no access
/// to Portside.
#[tauri::command]
pub async fn open_preview(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    size: String,
) -> AppResult<()> {
    let (w, h, label) = preview_size(&size)
        .ok_or_else(|| AppError::InvalidSettings("Pick phone, tablet or laptop.".into()))?;
    let bin = ddev_binary(&state)?;
    let (project, _) = site_folder(&bin, &name).await?;
    if !project.status.to_lowercase().starts_with("running") {
        return Err(AppError::Fix("Start the site first.".into()));
    }
    let url: tauri::Url = project
        .primary_url
        .parse()
        .map_err(|_| AppError::Fix("This site has no address to open.".into()))?;
    let win_label: String = format!("preview-{name}-{label}")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if let Some(win) = app.get_webview_window(&win_label) {
        let _ = win.navigate(url);
        let _ = win.set_focus();
        return Ok(());
    }
    tauri::WebviewWindowBuilder::new(&app, &win_label, tauri::WebviewUrl::External(url))
        .title(format!("{name}: {label} ({w:.0} px wide)"))
        .inner_size(w, h)
        .resizable(true)
        .build()
        .map_err(|e| AppError::Fix(format!("Portside couldn't open the preview window: {e}")))?;
    Ok(())
}

/// Time the same pages here and on the live site.
#[tauri::command]
pub async fn speed_compare(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    server: String,
    paths: Vec<String>,
) -> AppResult<crate::speed::SpeedReport> {
    let srv = find_server(&app, &name, &server)?;
    if srv.url.is_empty() {
        return Err(AppError::InvalidSettings(
            "Add the live site's address to this server first (Edit).".into(),
        ));
    }
    let paths = crate::speed::clean_paths(&paths)?;
    let bin = ddev_binary(&state)?;
    let (project, _) = site_folder(&bin, &name).await?;
    if !project.status.to_lowercase().starts_with("running") {
        return Err(AppError::Fix("Start the site first.".into()));
    }
    log::info!("{name}: speed check against {}", srv.url);
    crate::speed::compare(&project.primary_url, &srv.url, &paths).await
}

/// Drop any user name or token from a Git address before it's written down.
fn plain_remote(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    match authority.rsplit_once('@') {
        Some((_, host)) => format!("{scheme}://{host}/{path}"),
        None => url.to_string(),
    }
}

#[cfg(test)]
mod preview_tests {
    #[test]
    fn preview_sizes_are_fixed() {
        assert_eq!(super::preview_size("phone").map(|p| p.0), Some(390.0));
        assert!(super::preview_size("tv").is_none());
    }
}

#[cfg(test)]
mod passport_tests {
    #[test]
    fn remote_addresses_lose_tokens() {
        assert_eq!(
            super::plain_remote("https://me:ghp_secret@github.com/me/site.git"),
            "https://github.com/me/site.git"
        );
        assert_eq!(
            super::plain_remote("git@github.com:me/site.git"),
            "git@github.com:me/site.git"
        );
        assert_eq!(
            super::plain_remote("https://github.com/me/site"),
            "https://github.com/me/site"
        );
    }
}

/// A one-page handover document for a site: its stack, addresses, servers,
/// Git and notes. Never passwords, keys or logins.
#[tauri::command]
pub async fn site_passport(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<String> {
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    let yaml = std::fs::read_to_string(dir.join(".ddev").join("config.yaml")).unwrap_or_default();
    let cfg = current_config(&bin, &name, &dir).await?;
    let db = crate::dbtools::read_database(&yaml);
    let docroot = crate::dbtools::yaml_scalar(&yaml, "docroot");
    let data = app.path().app_data_dir()?;
    let mut md = format!(
        "# {name}\n\nSite passport made by Portside on {}.\n\n",
        crate::dbtools::date_stamp(crate::dbtools::now_secs())
    );
    md.push_str("## Stack\n\n");
    md.push_str(&format!("- Project type: {}\n", project.project_type));
    md.push_str(&format!("- PHP: {}\n", cfg.php));
    md.push_str(&format!(
        "- Web server: {}\n",
        if cfg.webserver.starts_with("apache") {
            "Apache"
        } else {
            "nginx"
        }
    ));
    md.push_str(&format!("- Database: {db}\n"));
    if !cfg.nodejs.is_empty() {
        md.push_str(&format!("- Node.js: {}\n", cfg.nodejs));
    }
    md.push_str(&format!(
        "- Web folder: {}\n",
        if docroot.is_empty() {
            "the site folder itself".to_string()
        } else {
            docroot
        }
    ));
    let addons: Vec<String> = std::fs::read_dir(dir.join(".ddev").join("addon-metadata"))
        .map(|r| {
            r.flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    if !addons.is_empty() {
        md.push_str(&format!("- DDEV add-ons: {}\n", addons.join(", ")));
    }
    // Lists Packs mark for the passport, such as installed extensions.
    if project.status.to_lowercase().starts_with("running") {
        if let Ok((tools, _)) = tools_for(&app, &state, &project.project_type) {
            for t in tools.into_iter().filter(|t| t.passport) {
                let Ok(out) = run_in_site(&bin, &dir, &t.list, 90).await else {
                    continue;
                };
                let start = out.find('[').unwrap_or(0);
                let Ok(rows) = serde_json::from_str::<Vec<serde_json::Value>>(out[start..].trim())
                else {
                    continue;
                };
                md.push_str(&crate::parity::markdown_table(
                    &t.label,
                    &t.columns
                        .iter()
                        .map(|c| (c.field.clone(), c.label.clone()))
                        .collect::<Vec<_>>(),
                    &rows,
                ));
            }
        }
    } else {
        md.push_str("\n(Start the site before saving the passport to include lists such as installed extensions.)\n");
    }
    md.push_str("\n## Addresses\n\n");
    md.push_str(&format!("- {}\n", project.primary_url));
    for h in &cfg.fqdns {
        md.push_str(&format!("- https://{h}\n"));
    }
    let servers = crate::scratch::Servers::new(&data).for_site(&name);
    if !servers.is_empty() {
        md.push_str("\n## Servers\n\n");
        for s in servers {
            md.push_str(&format!(
                "- {}: {}@{} (port {}), folder {}\n",
                s.name, s.user, s.host, s.port, s.path
            ));
        }
    }
    if let Ok(git) = git_bin() {
        if let Ok(branch) =
            crate::git::run(&git, &dir, &["rev-parse", "--abbrev-ref", "HEAD"], 10).await
        {
            md.push_str("\n## Git\n\n");
            md.push_str(&format!("- Branch: {}\n", branch.trim()));
            if let Ok(url) = crate::git::run(&git, &dir, &["remote", "get-url", "origin"], 10).await
            {
                md.push_str(&format!("- Repository: {}\n", plain_remote(url.trim())));
            }
        }
    }
    if let Some(note) = crate::sites::SiteNotes::new(&data).all().get(&name) {
        if !note.trim().is_empty() {
            md.push_str(&format!("\n## Notes\n\n{}\n", note.trim()));
        }
    }
    md.push_str("\n## Run it locally\n\nInstall DDEV (or Portside), then in the site folder: `ddev start`.\n");
    Ok(md)
}

#[tauri::command]
pub async fn save_site_passport(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    path: String,
) -> AppResult<()> {
    let md = site_passport(app, state, name).await?;
    std::fs::write(&path, md)?;
    Ok(())
}

/// The person's own buttons: commands run inside a site's web container.
#[tauri::command]
pub fn custom_actions(app: AppHandle) -> AppResult<Vec<crate::sites::CustomAction>> {
    Ok(crate::sites::CustomActions::new(&app.path().app_data_dir()?).all())
}

#[tauri::command]
pub fn set_custom_actions(
    app: AppHandle,
    actions: Vec<crate::sites::CustomAction>,
) -> AppResult<()> {
    crate::sites::CustomActions::new(&app.path().app_data_dir()?).save(&actions)
}

#[tauri::command]
pub async fn run_custom_action(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    id: String,
) -> AppResult<JobStarted> {
    let action = crate::sites::CustomActions::new(&app.path().app_data_dir()?)
        .all()
        .into_iter()
        .find(|a| a.id == id)
        .ok_or_else(|| AppError::InvalidSettings("That action has gone. Check Settings.".into()))?;
    sandbox_allows(&app, &name, "changed")?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    if !action.applies_to(&project.project_type) {
        return Err(AppError::InvalidSettings(
            "That action is for another kind of site.".into(),
        ));
    }
    log::info!("{name}: custom action \"{}\"", action.label);
    let steps = vec![
        ddev::Step::new(&["start", "-y"]).in_dir(&dir),
        ddev::Step::new(&["exec", &action.command]).in_dir(&dir),
    ];
    start_job(&app, bin, steps)
}

/// Upload the site's files to a server over SSH, after backing up the
/// server's folder there (`preview` only lists what would be sent).
/// Nothing on the server is deleted.
#[tauri::command]
pub async fn server_upload(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    server: String,
    preview: bool,
) -> AppResult<JobStarted> {
    let srv = find_server(&app, &name, &server)?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    let skip = server_pull_def(&app, &state, &project.project_type)?
        .map(|d| d.never_sync)
        .unwrap_or_default();
    let mut steps = vec![ddev::Step::new(&["start", "-y"]).in_dir(&dir)];
    if !preview {
        let stamp = crate::dbtools::date_stamp(crate::dbtools::now_secs());
        steps.push(ddev::Step::new(&["exec", &srv.backup(&name, &stamp)]).in_dir(&dir));
        crate::scratch::ServerBackups::new(&app.path().app_data_dir()?)
            .add(&name, &srv.name, &stamp)?;
    }
    steps.push(ddev::Step::new(&["exec", &srv.rsync(preview, &skip)]).in_dir(&dir));
    log::info!(
        "{name}: {} files to {}",
        if preview { "previewing" } else { "uploading" },
        srv.name
    );
    start_job(&app, bin, steps)
}

/// Backups Portside made on a server before uploads (newest last).
#[tauri::command]
pub fn server_backups(app: AppHandle, name: String, server: String) -> AppResult<Vec<String>> {
    Ok(crate::scratch::ServerBackups::new(&app.path().app_data_dir()?).list(&name, &server))
}

/// Put the server's files back from a backup (the UI asks for the site
/// name first; it's checked here too).
#[tauri::command]
pub async fn server_rollback(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    server: String,
    stamp: String,
    confirm: String,
) -> AppResult<JobStarted> {
    if confirm != name {
        return Err(AppError::InvalidSettings(
            "Type the site name to confirm.".into(),
        ));
    }
    let srv = find_server(&app, &name, &server)?;
    if !crate::scratch::ServerBackups::new(&app.path().app_data_dir()?)
        .list(&name, &server)
        .contains(&stamp)
    {
        return Err(AppError::InvalidSettings("That backup isn't known.".into()));
    }
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let steps = vec![
        ddev::Step::new(&["start", "-y"]).in_dir(&dir),
        ddev::Step::new(&["exec", &srv.restore(&name, &stamp)]).in_dir(&dir),
    ];
    log::info!("{name}: restoring {} from backup {stamp}", srv.name);
    start_job(&app, bin, steps)
}

/// Copy the server's files and/or database into this site. A database
/// snapshot is taken first. Database copies need a Pack that knows how
/// to export this kind of site on a server.
#[tauri::command]
pub async fn server_pull(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    server: String,
    files: bool,
    database: bool,
) -> AppResult<JobStarted> {
    if !files && !database {
        return Err(AppError::InvalidSettings(
            "Choose files, the database or both.".into(),
        ));
    }
    sandbox_allows(&app, &name, "changed")?;
    let srv = find_server(&app, &name, &server)?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    let def = server_pull_def(&app, &state, &project.project_type)?;
    if database && def.is_none() {
        return Err(AppError::Fix(
            "Portside doesn't know how to copy this kind of site's database yet. Switch on its Pack, or copy files only.".into(),
        ));
    }
    let mut steps = vec![ddev::Step::new(&["start", "-y"]).in_dir(&dir)];
    prune_auto_snapshots(&app, &state, &name, &dir);
    let snap = format!("{name}_before-pull_{}", crate::dbtools::now_secs());
    steps.push(ddev::Step::new(&["snapshot", &format!("--name={snap}")]).in_dir(&dir));
    let skip = def
        .as_ref()
        .map(|d| d.never_sync.clone())
        .unwrap_or_default();
    if files {
        steps.push(ddev::Step::new(&["exec", &srv.rsync_pull(false, &skip)]).in_dir(&dir));
    }
    if let (true, Some(def)) = (database, &def) {
        let export = def
            .db_export
            .replace("{path}", srv.path.trim_end_matches('/'));
        let dump = "/var/www/html/.ddev/.portside-pull.sql.gz";
        let fetch = format!("set -o pipefail; {} | gzip > {dump}", srv.ssh(&export));
        steps.push(ddev::Step::new(&["exec", &fetch]).in_dir(&dir));
        // Imported inside the web container (its mysql client already has
        // the site's database details), so no file sync is needed.
        steps.push(ddev::Step::new(&["exec", &format!("gunzip -c {dump} | mysql")]).in_dir(&dir));
        steps.push(ddev::Step::new(&["exec", &format!("rm -f {dump}")]).in_dir(&dir));
        let url = project.primary_url.clone();
        for cmd in &def.after {
            let args: Vec<String> = cmd.iter().map(|a| a.replace("{siteUrl}", &url)).collect();
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            steps.push(ddev::Step::new(&refs).in_dir(&dir));
        }
    }
    log::info!(
        "{name}: pulling from {} (files {files}, database {database})",
        srv.name
    );
    start_job(&app, bin, steps)
}

/// Give DDEV the SSH keys on this computer (for pulls and uploads).
#[tauri::command]
pub async fn ssh_auth(app: AppHandle, state: State<'_, SettingsState>) -> AppResult<JobStarted> {
    let bin = ddev_binary(&state)?;
    start_job(&app, bin, vec![ddev::Step::new(&["auth", "ssh"])])
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitBranches {
    current: String,
    local: Vec<String>,
}

#[tauri::command]
pub async fn git_branches(state: State<'_, SettingsState>, name: String) -> AppResult<GitBranches> {
    let git = git_bin()?;
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let out = crate::git::run(&git, &dir, &["branch", "--format=%(refname:short)"], 15).await?;
    let current = crate::git::run(&git, &dir, &["branch", "--show-current"], 10)
        .await
        .unwrap_or_default()
        .trim()
        .to_string();
    Ok(GitBranches {
        current,
        local: out
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
    })
}

/// Switch to a branch (with `create`, make it from the current one first).
/// Git refuses when uncommitted changes would be lost; that's explained.
#[tauri::command]
pub async fn git_switch(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    branch: String,
    create: bool,
) -> AppResult<()> {
    if !crate::git::valid_branch(&branch) {
        return Err(AppError::InvalidSettings(
            "Use a branch name with letters, numbers, dashes, dots or slashes.".into(),
        ));
    }
    sandbox_allows(&app, &name, "changed")?;
    let git = git_bin()?;
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let args: &[&str] = if create {
        &["switch", "-c", &branch]
    } else {
        &["switch", &branch]
    };
    crate::git::run(&git, &dir, args, 60).await?;
    log::info!("{name}: switched to branch {branch}");
    Ok(())
}

/// Look for secrets in what would be committed (all changes, or `paths`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IgnoreSuggestion {
    line: String,
    why: String,
}

async fn ignore_suggestions(
    app: &AppHandle,
    state: &State<'_, SettingsState>,
    name: &str,
) -> AppResult<(PathBuf, Vec<(String, String)>)> {
    let bin = ddev_binary(state)?;
    let (project, dir) = site_folder(&bin, name).await?;
    let mut all: Vec<(String, String)> = crate::git::CORE_IGNORE
        .iter()
        .map(|(l, w)| (l.to_string(), w.to_string()))
        .collect();
    all.extend(packs::gitignore(
        Some(&packs_dir(app)?),
        &current_settings(state).enabled_packs,
        &project.project_type.to_lowercase(),
    ));
    let existing = std::fs::read_to_string(dir.join(".gitignore")).unwrap_or_default();
    Ok((dir, crate::git::missing_ignores(&existing, &all)))
}

/// .gitignore lines worth adding that the site doesn't have yet.
#[tauri::command]
pub async fn git_ignore_suggestions(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<Vec<IgnoreSuggestion>> {
    let (_, list) = ignore_suggestions(&app, &state, &name).await?;
    Ok(list
        .into_iter()
        .map(|(line, why)| IgnoreSuggestion { line, why })
        .collect())
}

/// Add chosen suggestions to the site's .gitignore (only lines Portside
/// suggested; the rest of the file is kept as is).
#[tauri::command]
pub async fn git_ignore_add(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    lines: Vec<String>,
) -> AppResult<usize> {
    sandbox_allows(&app, &name, "changed")?;
    let (dir, list) = ignore_suggestions(&app, &state, &name).await?;
    let chosen: Vec<String> = list
        .into_iter()
        .map(|(l, _)| l)
        .filter(|l| lines.contains(l) && crate::git::safe_ignore_line(l))
        .collect();
    if chosen.is_empty() {
        return Ok(0);
    }
    let path = dir.join(".gitignore");
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    std::fs::write(&path, crate::git::with_ignores(&existing, &chosen))?;
    log::info!("added {} line(s) to {name}'s .gitignore", chosen.len());
    Ok(chosen.len())
}

#[tauri::command]
pub async fn git_scan(
    state: State<'_, SettingsState>,
    name: String,
    paths: Vec<String>,
) -> AppResult<Vec<crate::git::SecretHint>> {
    if paths.iter().any(|p| !crate::git::safe_path(p)) {
        return Err(AppError::InvalidSettings(
            "Some of those files can't be checked.".into(),
        ));
    }
    let git = git_bin()?;
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let mut args = vec!["diff", "HEAD", "--no-ext-diff", "--unified=0", "--"];
    args.extend(paths.iter().map(String::as_str));
    let mut diff = crate::git::run(&git, &dir, &args, 60)
        .await
        .unwrap_or_default();
    // New files aren't in the diff: read their first lines.
    let status = crate::git::run(
        &git,
        &dir,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
        30,
    )
    .await?;
    let changed: Vec<String> = crate::git::parse_status(&status)
        .changes
        .into_iter()
        .filter(|c| paths.is_empty() || paths.contains(&c.path))
        .map(|c| {
            if c.kind == "new" {
                if let Ok(text) = std::fs::read(dir.join(&c.path)) {
                    if text.len() < 1_000_000 {
                        diff.push_str(&format!("\n+++ b/{}\n", c.path));
                        for l in crate::process::decode(&text).lines().take(5000) {
                            diff.push('+');
                            diff.push_str(l);
                            diff.push('\n');
                        }
                    }
                }
            }
            c.path
        })
        .collect();
    Ok(crate::git::scan_secrets(&diff, &changed))
}

/// This computer's address on the local network (no traffic is sent:
/// connecting a UDP socket only picks the outgoing interface).
fn lan_address() -> Option<std::net::IpAddr> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.0.2.1:9").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkShare {
    /// The site answers other devices on the network.
    on: bool,
    /// Address for phones and other computers ("" when off or unknown).
    url: String,
    /// QR code of `url`, as SVG.
    qr_svg: String,
}

/// Whether the site is open to other devices on this network, and its
/// address and QR code for them.
#[tauri::command]
pub async fn network_share(
    state: State<'_, SettingsState>,
    name: String,
) -> AppResult<NetworkShare> {
    let bin = ddev_binary(&state)?;
    let (_, dir) = site_folder(&bin, &name).await?;
    let yaml = std::fs::read_to_string(dir.join(".ddev").join("config.yaml")).unwrap_or_default();
    let on = crate::dbtools::yaml_scalar(&yaml, "bind_all_interfaces") == "true";
    let mut url = String::new();
    if on {
        let out = crate::process::capture_ddev(&bin, &["describe", "-j", &name]).await?;
        let port = out
            .stdout
            .split("\"host_http_url\":\"")
            .nth(1)
            .and_then(|r| r.split('"').next())
            .and_then(|u| u.rsplit(':').next())
            .and_then(|p| p.parse::<u16>().ok());
        if let (Some(ip), Some(port)) = (lan_address(), port) {
            url = format!("http://{ip}:{port}");
        }
    }
    let qr_svg = if url.is_empty() {
        String::new()
    } else {
        qrcode::QrCode::new(url.as_bytes())
            .map(|c| {
                c.render::<qrcode::render::svg::Color>()
                    .min_dimensions(200, 200)
                    .quiet_zone(true)
                    .build()
            })
            .unwrap_or_default()
    };
    Ok(NetworkShare { on, url, qr_svg })
}

/// Open the site to other devices on this network, or close it again
/// (DDEV's bind_all_interfaces setting, then a restart if running).
#[tauri::command]
pub async fn set_network_share(
    app: AppHandle,
    state: State<'_, SettingsState>,
    name: String,
    on: bool,
) -> AppResult<JobStarted> {
    sandbox_allows(&app, &name, "reconfigured")?;
    let bin = ddev_binary(&state)?;
    let (project, dir) = site_folder(&bin, &name).await?;
    let flag = format!("--bind-all-interfaces={on}");
    let mut steps = vec![ddev::Step::new(&["config", &flag]).in_dir(&dir)];
    if project.status.to_lowercase().starts_with("running") || on {
        steps.push(ddev::Step::new(&["restart"]).in_dir(&dir));
    }
    log::info!("{name}: network sharing {}", if on { "on" } else { "off" });
    start_job(&app, bin, steps)
}
