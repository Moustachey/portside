//! Portside — an elegant, cross-platform desktop app for DDEV.

mod commands;
mod ddev;
mod engine;
mod error;
mod paths;
mod process;
mod settings;
mod shell;

use std::sync::Mutex;
use tauri::Manager;

use settings::SettingsState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be first: a second launch focuses the existing window instead.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            shell::show_main_window(app);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let handle = app.handle();
            let settings = settings::load(handle);
            app.manage(SettingsState(Mutex::new(settings.clone())));
            shell::build_tray(handle)?;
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
            commands::import_settings,
            commands::ddev_info,
            commands::engine_status,
            commands::list_projects,
            commands::run_action,
            commands::command_preview,
            commands::open_project_folder,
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
            let _ = (app, event);
        });
}
