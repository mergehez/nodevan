use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, Rect, WebviewWindow};

use crate::services::{self, ServiceId};
use crate::settings::url_with_port;
use crate::state::AppState;
use crate::support;

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show Nodevan", true, None::<&str>)?;
    let add_site = MenuItem::with_id(app, "add-site", "Add Site…", true, None::<&str>)?;
    let mailpit = MenuItem::with_id(app, "mailpit", "Open Mailpit", true, None::<&str>)?;
    let restart_caddy =
        MenuItem::with_id(app, "restart-caddy", "Restart Caddy", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Nodevan", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &show,
            &separator,
            &add_site,
            &mailpit,
            &restart_caddy,
            &separator,
            &quit,
        ],
    )?;

    TrayIconBuilder::with_id("nodevan")
        .icon(tray_image(false))
        .icon_as_template(true)
        .tooltip("Nodevan")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| handle_menu(app, event.id.as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                position,
                ..
            } = event
            {
                toggle_popover(tray.app_handle(), Some((rect, position.x, position.y)));
            }
        })
        .build(app)?;
    Ok(())
}

fn toggle_popover(app: &AppHandle, anchor: Option<(Rect, f64, f64)>) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
        return;
    }
    if let Some((rect, x, y)) = anchor {
        position_under_tray(&window, rect, x, y);
    }
    let _ = window.show();
    let _ = window.set_focus();
}

/// Shows the panel. Used by the tray menu and when macOS reopens the app
/// (Dock click, Finder, Spotlight), where the menu-bar icon is the anchor.
pub fn show_popover(app: &AppHandle, event: Option<&str>) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if !window.is_visible().unwrap_or(false) {
        match tray_anchor(app) {
            Some((rect, x, y)) => position_under_tray(&window, rect, x, y),
            None => position_top_right(&window),
        }
    }
    let _ = window.show();
    let _ = window.set_focus();
    if let Some(event) = event {
        let _ = app.emit(event, ());
    }
}

/// Shows the regular app window (480×680, native title bar) used when Nodevan
/// is opened from the Dock, Finder or Spotlight.
pub fn show_app_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("app") else {
        return;
    };
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

fn tray_anchor(app: &AppHandle) -> Option<(Rect, f64, f64)> {
    let rect = app.tray_by_id("nodevan")?.rect().ok()??;
    let scale = app
        .get_webview_window("main")
        .and_then(|window| window.scale_factor().ok())
        .unwrap_or(2.0);
    let position = rect.position.to_physical::<f64>(scale);
    let size = rect.size.to_physical::<f64>(scale);
    Some((
        rect,
        position.x + size.width / 2.0,
        position.y + size.height / 2.0,
    ))
}

/// Fallback for when the tray icon has no rect yet (e.g. right after launch).
fn position_top_right(window: &WebviewWindow) {
    let Ok(Some(monitor)) = window.current_monitor() else {
        let _ = window.center();
        return;
    };
    let scale = window.scale_factor().unwrap_or(2.0);
    let outer = window
        .outer_size()
        .unwrap_or(tauri::PhysicalSize::new(550, 800));
    let origin = monitor.position();
    let size = monitor.size();
    let x = origin.x as f64 + size.width as f64 - outer.width as f64 - 10.0;
    let y = origin.y as f64 + 26.0 * scale;
    let _ = window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
}

fn handle_menu(app: &AppHandle, id: &str) {
    match id {
        "show" => {
            if let Some(window) = app.get_webview_window("main") {
                if window.is_visible().unwrap_or(false) {
                    let _ = window.hide();
                } else {
                    show_popover(app, None);
                }
            }
        }
        "add-site" => show_popover(app, Some("open-add-site")),
        "mailpit" => {
            let state = app.state::<AppState>().inner().clone();
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let ui_port = state.inner.lock().settings.mailpit_ui_port;
                if state.service_status(ServiceId::Mailpit)
                    != Some(services::ServiceStatus::Running)
                {
                    let _ = services::start(&state, ServiceId::Mailpit).await;
                    for _ in 0..30 {
                        if support::port_open(ui_port) {
                            break;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    }
                }
                let _ = support::open_external(&url_with_port("http", "127.0.0.1", ui_port));
                let _ = app;
            });
        }
        "restart-caddy" => {
            let state = app.state::<AppState>().inner().clone();
            tauri::async_runtime::spawn(async move {
                if let Err(err) = services::restart(&state, ServiceId::Caddy).await {
                    state.notice("warn", format!("Caddy restart failed: {err}"));
                }
            });
        }
        "quit" => app.exit(0),
        _ => {}
    }
}

fn position_under_tray(window: &WebviewWindow, rect: Rect, click_x: f64, click_y: f64) {
    let scale = window.scale_factor().unwrap_or(2.0);
    let position = rect.position.to_physical::<f64>(scale);
    let size = rect.size.to_physical::<f64>(scale);
    let outer = window
        .outer_size()
        .unwrap_or(tauri::PhysicalSize::new(550, 800));

    let mut x = position.x + (size.width / 2.0) - (outer.width as f64 / 2.0);
    let mut y = position.y + size.height + 6.0;

    if let Ok(Some(monitor)) = window.app_handle().monitor_from_point(click_x, click_y) {
        let monitor_position = monitor.position();
        let monitor_size = monitor.size();
        let min_x = monitor_position.x as f64 + 8.0;
        let max_x =
            monitor_position.x as f64 + monitor_size.width as f64 - outer.width as f64 - 8.0;
        x = x.clamp(min_x, max_x.max(min_x));
        let max_y =
            monitor_position.y as f64 + monitor_size.height as f64 - outer.height as f64 - 8.0;
        if y > max_y {
            y = max_y;
        }
    }

    let _ = window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
}

/// A 44×44 template image: a terminal chevron with an underscore.
fn tray_image(active: bool) -> Image<'static> {
    let bytes = if active {
        include_bytes!("../icons/nodevan-tray-active.png").as_slice()
    } else {
        include_bytes!("../icons/nodevan-tray-template.png").as_slice()
    };
    Image::from_bytes(bytes).expect("embedded tray icon")
}

/// Swaps the menu-bar icon between the template (idle) and colored (active)
/// variants without rebuilding the tray.
pub fn set_active(app: &AppHandle, active: bool) {
    if let Some(tray) = app.tray_by_id("nodevan") {
        let _ = tray.set_icon_with_as_template(Some(tray_image(active)), !active);
    }
}
