//! Portside: an elegant, cross-platform desktop app for DDEV.

// Some helpers are only used on Windows or Linux. Linux and Windows CI still
// catch real dead code; this keeps macOS-only builds from failing on it.
#![cfg_attr(target_os = "macos", allow(dead_code, unused_imports))]

mod addons;
mod apps;
mod autobackup;
mod backup;
mod commands;
mod dbtools;
mod ddev;
mod details;
mod devmode;
mod dockerview;
mod doctor;
mod engine;
mod error;
mod git;
mod hosts;
mod https;
mod idle;
mod installer;
mod kits;
mod library;
mod lima;
mod logs;
mod mail;
mod packs;
mod parity;
mod paths;
mod process;
mod recommend;
mod resources;
mod scratch;
mod settings;
mod shell;
mod sites;
mod speed;
mod sync;
mod system;
mod terminal;
mod translate;
mod wsl;

use std::sync::Mutex;
use tauri::Manager;

use settings::SettingsState;

/// Log to a file in the OS log folder (and the terminal). Development
/// builds log everything; releases log info and above. `PORTSIDE_LOG=debug`
/// turns full logging on in any build.
fn log_plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};
    let level = match std::env::var("PORTSIDE_LOG").ok().as_deref() {
        Some("trace") => log::LevelFilter::Trace,
        Some("debug") => log::LevelFilter::Debug,
        Some("info") => log::LevelFilter::Info,
        Some("warn") => log::LevelFilter::Warn,
        _ if cfg!(debug_assertions) => log::LevelFilter::Debug,
        _ => log::LevelFilter::Info,
    };
    tauri_plugin_log::Builder::new()
        .clear_targets()
        .targets([
            Target::new(TargetKind::LogDir {
                file_name: Some("portside".into()),
            }),
            Target::new(TargetKind::Stdout),
        ])
        .level(level)
        // Other crates are noisy at debug level; keep them to warnings.
        .level_for("tao", log::LevelFilter::Warn)
        .level_for("wry", log::LevelFilter::Warn)
        .level_for("reqwest", log::LevelFilter::Warn)
        .level_for("hyper_util", log::LevelFilter::Warn)
        .level_for("rustls", log::LevelFilter::Warn)
        .max_file_size(5_000_000)
        .rotation_strategy(RotationStrategy::KeepSome(5))
        .timezone_strategy(TimezoneStrategy::UseLocal)
        .build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be first: a second launch focuses the existing window instead.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            shell::show_main_window(app);
        }))
        .plugin(log_plugin())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let handle = app.handle();
            if let Ok(dir) = installer::tools_dir(handle) {
                paths::set_managed_bin(dir);
            }
            let settings = settings::load(handle);
            log::info!(
                "Portside {} starting on {} {} ({} build)",
                handle.package_info().version,
                std::env::consts::OS,
                std::env::consts::ARCH,
                if cfg!(debug_assertions) {
                    "development"
                } else {
                    "release"
                }
            );
            // Optional automatic backups (does nothing unless a folder is set).
            autobackup::start(handle.clone());
            // Scratch sites past their date are deleted (none by default).
            scratch::start(handle.clone());
            // Settings sync through the person's own cloud folder (off by default).
            sync::start(handle.clone());
            // Pause sites nobody has used for a while (off by default).
            idle::start(handle.clone());
            // Admin logins saved by older versions move into the keychain.
            if let Ok(dir) = handle.path().app_data_dir() {
                sites::Logins::new(&dir).migrate();
            }
            if devmode::sandbox_wanted(settings.sandbox_ddev) {
                if let Ok(dir) = handle.path().app_data_dir() {
                    let home = dir.join("ddev-sandbox");
                    log::info!("DDEV sandbox on: {}", home.display());
                    devmode::enable_sandbox(home);
                }
            }
            if settings.builtin_engine && cfg!(target_os = "macos") {
                lima::set_active(true);
                log::info!("Built-in engine on: Docker from {}", lima::docker_host());
                tauri::async_runtime::spawn(lima::ensure_running(handle.clone()));
            } else if settings.builtin_engine {
                wsl::set_active(true);
                if wsl::active() {
                    log::info!(
                        "Built-in engine on: DDEV runs in WSL distro {}",
                        wsl::DISTRO
                    );
                    // tokio processes need the async runtime.
                    let handle = handle.clone();
                    tauri::async_runtime::spawn(wsl::ensure_current(handle));
                }
            }
            // Sandbox sites keep the addresses and router ports the
            // developer's own DDEV gives them.
            devmode::inherit_global_settings();
            app.manage(SettingsState(Mutex::new(settings.clone())));
            app.manage(logs::LogStreams::default());
            app.manage(terminal::Terminals::default());
            // A missing tray (e.g. a Linux desktop without tray support) must
            // never stop Portside starting: fall back to a normal window.
            if let Err(e) = shell::build_tray(handle) {
                log::warn!("Tray icon unavailable: {e}");
                eprintln!("Portside: tray icon unavailable ({e}); continuing without it.");
            }
            shell::apply_visibility(handle, &settings);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                shell::handle_close_requested(window, api);
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::get_settings,
            commands::update_settings,
            commands::export_settings,
            commands::sync_status,
            commands::docker_overview,
            commands::docker_container_action,
            commands::docker_remove_volume,
            commands::sync_turn_on,
            commands::sync_turn_off,
            commands::sync_now,
            commands::import_settings,
            commands::ddev_info,
            commands::engine_status,
            commands::engine_recommendation,
            commands::run_doctor,
            commands::sites_folder,
            commands::create_site,
            commands::unfinished_setups,
            commands::finish_setup,
            commands::add_existing_site,
            commands::site_login,
            commands::site_password,
            commands::list_subfolders,
            commands::site_tools,
            commands::network_share,
            commands::set_network_share,
            commands::set_tray_sites,
            commands::scratch_sites,
            commands::mark_scratch,
            commands::keep_site,
            commands::servers_list,
            commands::server_save,
            commands::server_remove,
            commands::server_upload,
            commands::server_plan,
            commands::server_parity,
            commands::open_preview,
            commands::speed_compare,
            commands::site_passport,
            commands::save_site_passport,
            commands::custom_actions,
            commands::set_custom_actions,
            commands::run_custom_action,
            commands::server_backups,
            commands::server_rollback,
            commands::server_pull,
            commands::ssh_auth,
            commands::site_environments,
            commands::environment_sync,
            commands::open_db_web,
            commands::site_statuses,
            commands::licence_list,
            commands::licence_save,
            commands::licence_forget,
            commands::licence_apply,
            commands::auto_backup_now,
            commands::site_extras,
            commands::set_site_note,
            commands::backup_site,
            commands::site_action_run,
            commands::library_list,
            commands::library_add,
            commands::library_remove,
            commands::library_install,
            commands::database_version,
            commands::set_database_version,
            commands::import_sources,
            commands::import_from_source,
            commands::php_limits,
            commands::set_php_limits,
            commands::git_status,
            commands::git_diff,
            commands::git_commit,
            commands::git_sync,
            commands::git_init,
            commands::git_link_remote,
            commands::git_branches,
            commands::git_switch,
            commands::git_scan,
            commands::git_ignore_suggestions,
            commands::git_ignore_add,
            commands::site_tool_rows,
            commands::site_tool_run,
            commands::site_form_preview,
            commands::site_form_apply,
            commands::resume_site,
            commands::list_starters,
            commands::admin_links,
            commands::start_logs,
            commands::stop_logs,
            commands::remove_site,
            commands::trash_removed_site,
            commands::open_logs_folder,
            commands::cancel_job,
            commands::scan_folder,
            commands::register_sites,
            commands::sync_watched_folders,
            commands::builtin_engine_off,
            commands::created_sites,
            commands::unlist_site,
            commands::diagnostics,
            commands::frontend_log,
            commands::apply_fix,
            commands::list_packs,
            commands::set_pack_enabled,
            commands::open_packs_folder,
            commands::list_projects,
            commands::run_action,
            commands::command_preview,
            commands::open_project_folder,
            commands::installed_apps,
            commands::open_site_url,
            commands::open_in_editor,
            commands::site_details,
            commands::resources,
            commands::list_snapshots,
            commands::take_snapshot,
            commands::restore_snapshot,
            commands::delete_snapshot,
            commands::set_snapshot_note,
            commands::export_database,
            commands::import_database,
            commands::site_config_choices,
            commands::site_config,
            commands::pack_site_settings,
            commands::apply_pack_setting,
            commands::xdebug_status,
            commands::set_xdebug,
            commands::addons_installed,
            commands::addons_available,
            commands::addon_install,
            commands::addon_remove,
            commands::global_settings,
            commands::set_global_settings,
            commands::import_backup,
            commands::duplicate_site,
            commands::setup_editor_debugging,
            commands::all_snapshots,
            commands::term_open,
            commands::term_write,
            commands::term_resize,
            commands::term_close,
            commands::list_kits,
            commands::delete_kit,
            commands::save_kit,
            commands::db_apps,
            commands::open_db_app,
            commands::set_site_config,
            commands::set_site_browser,
            commands::rename_site,
            commands::admin_login_types,
            commands::admin_login,
            commands::mail_list,
            commands::mail_message,
            commands::mail_clear,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Portside")
        .run(|app, event| {
            // macOS: clicking the Dock icon when no window is visible reopens it.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows,
                ..
            } = event
            {
                if !has_visible_windows {
                    shell::show_main_window(app);
                }
            }
            if let tauri::RunEvent::Exit = event {
                // Terminals end with the app.
                if let Some(t) = app.try_state::<terminal::Terminals>() {
                    t.close_all();
                }
            }
            let _ = (app, event);
        });
}
