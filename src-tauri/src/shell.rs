//! Desktop integration: menu bar / tray icon, Dock / taskbar visibility,
//! and window show/hide behaviour.

use tauri::menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::settings::{CloseBehaviour, Settings, SettingsState};

pub const TRAY_ID: &str = "portside-tray";
pub const MAIN_WINDOW: &str = "main";
/// Emitted when a tray menu item asks the UI/backend to run an action.
pub const EVENT_TRAY_ACTION: &str = "tray://action";
/// Emitted for a site's tray item: {"action": "open"|"start"|"stop", "name": ...}.
pub const EVENT_TRAY_SITE: &str = "tray://site";
/// Sites listed in the tray menu at most.
const TRAY_SITES: usize = 20;

/// A site as the tray menu shows it.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct TraySite {
    pub name: String,
    pub running: bool,
}

fn tray_menu<R: Runtime>(app: &AppHandle<R>, sites: &[TraySite]) -> tauri::Result<Menu<R>> {
    let open = MenuItem::with_id(app, "open", "Open Portside", true, None::<&str>)?;
    let start_all = MenuItem::with_id(app, "start-all", "Start all sites", true, None::<&str>)?;
    let stop_all = MenuItem::with_id(app, "stop-all", "Stop all sites", true, None::<&str>)?;
    let poweroff = MenuItem::with_id(app, "poweroff", "Power off DDEV", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Portside", true, None::<&str>)?;
    let mut site_menus = Vec::new();
    for site in sites.iter().take(TRAY_SITES) {
        let state = if site.running { "Stop" } else { "Start" };
        let toggle = MenuItem::with_id(
            app,
            format!("site-{}:{}", state.to_lowercase(), site.name),
            state,
            true,
            None::<&str>,
        )?;
        let open_site = MenuItem::with_id(
            app,
            format!("site-open:{}", site.name),
            "Open site",
            site.running,
            None::<&str>,
        )?;
        let label = if site.running {
            format!("● {}", site.name)
        } else {
            site.name.clone()
        };
        site_menus.push(Submenu::with_items(
            app,
            label,
            true,
            &[&open_site, &toggle],
        )?);
    }
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let sep3 = PredefinedMenuItem::separator(app)?;
    let mut items: Vec<&dyn IsMenuItem<R>> = vec![&open, &sep1];
    for m in &site_menus {
        items.push(m);
    }
    if !site_menus.is_empty() {
        items.push(&sep3);
    }
    items.extend([
        &start_all as &dyn IsMenuItem<R>,
        &stop_all,
        &poweroff,
        &sep2,
        &quit,
    ]);
    Menu::with_items(app, &items)
}

/// Rebuild the tray menu with the current sites (pinned ones first).
pub fn set_tray_sites<R: Runtime>(app: &AppHandle<R>, sites: &[TraySite]) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        tray.set_menu(Some(tray_menu(app, sites)?))?;
    }
    Ok(())
}

pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window(MAIN_WINDOW) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

pub fn build_tray<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<TrayIcon<R>> {
    let menu = tray_menu(app, &[])?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Portside")
        .menu(&menu)
        // macOS convention: clicking a menu bar icon opens its menu.
        // Windows/Linux convention: left-click opens the app, right-click the menu.
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main_window(app),
            "quit" => app.exit(0),
            action @ ("start-all" | "stop-all" | "poweroff") => {
                let _ = app.emit(EVENT_TRAY_ACTION, action.to_string());
            }
            id if id.starts_with("site-") => {
                if let Some((action, name)) = id.trim_start_matches("site-").split_once(':') {
                    if crate::ddev::validate_project_name(name).is_ok() {
                        let _ = app.emit(
                            EVENT_TRAY_SITE,
                            serde_json::json!({ "action": action, "name": name }),
                        );
                    }
                }
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if cfg!(target_os = "macos") {
                return;
            }
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    #[cfg(target_os = "macos")]
    {
        // A monochrome template icon adapts to light/dark menu bars.
        let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?;
        builder = builder.icon_templated(icon);
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(icon) = app.default_window_icon() {
        // Full-colour icon: readable on both light and dark taskbars.
        builder = builder.icon(icon.clone());
    }
    builder.build(app)
}

/// True when the menu bar / tray icon was created successfully.
pub fn tray_available<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.tray_by_id(TRAY_ID).is_some()
}

/// Apply the tray / Dock / taskbar visibility settings immediately.
/// If there's no tray on this desktop, the app always stays in the taskbar.
pub fn apply_visibility<R: Runtime>(app: &AppHandle<R>, settings: &Settings) {
    let has_tray = tray_available(app);
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_visible(settings.show_tray_icon);
    }
    let show_in_taskbar = settings.show_in_taskbar || !has_tray || !settings.show_tray_icon;

    #[cfg(target_os = "macos")]
    {
        use tauri::ActivationPolicy;
        let policy = if show_in_taskbar {
            ActivationPolicy::Regular
        } else {
            ActivationPolicy::Accessory
        };
        let _ = app.set_activation_policy(policy);
    }

    #[cfg(not(target_os = "macos"))]
    if let Some(win) = app.get_webview_window(MAIN_WINDOW) {
        let _ = win.set_skip_taskbar(!show_in_taskbar);
    }
}

/// Decide what closing the main window does.
pub fn handle_close_requested<R: Runtime>(window: &tauri::Window<R>, api: &tauri::CloseRequestApi) {
    if window.label() != MAIN_WINDOW {
        return;
    }
    let app = window.app_handle();
    let settings = app
        .state::<SettingsState>()
        .0
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let keep_running = settings.close_behaviour == CloseBehaviour::KeepRunning
        && settings.show_tray_icon
        && tray_available(app);
    if keep_running {
        api.prevent_close();
        let _ = window.hide();
    } else {
        app.exit(0);
    }
}
