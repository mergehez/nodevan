mod ca_server;
mod commands;
mod control;
mod dns;
mod logbuf;
mod paths;
mod services;
mod settings;
mod sites;
mod state;
mod support;
mod tray;
mod tunnel;

use tauri::{Manager, WindowEvent};

use state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let state =
                AppState::load(app.handle().clone()).map_err(|err| std::io::Error::other(err))?;
            app.manage(state);
            tray::setup(app.handle())?;
            commands::bootstrap(app.handle().clone());

            // The compact UI is designed for the popover; scale it up a little
            // in the regular window so the small type stays readable.
            if let Some(window) = app.get_webview_window("app") {
                let _ = window.set_zoom(1.25);
            }

            if let Some(window) = app.get_webview_window("main") {
                // Keep the native window and webview fully transparent so only
                // the rounded panel paints. Without this some macOS versions
                // paint an opaque black rectangle around the CSS radius.
                let _ = window.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
                let _ = window.set_shadow(false);
            }

            #[cfg(debug_assertions)]
            if std::env::var("NODEVAN_SHOW_WINDOW").ok().as_deref() == Some("1") {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(900)).await;
                    if let Some(window) = handle.get_webview_window("main") {
                        let _ = window.set_position(tauri::LogicalPosition::new(40.0, 80.0));
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                });
            }

            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::Focused(false) if window.label() == "main" => {
                let suppress = window
                    .app_handle()
                    .try_state::<AppState>()
                    .map(|state| {
                        state
                            .suppress_hide
                            .load(std::sync::atomic::Ordering::Relaxed)
                    })
                    .unwrap_or(false);
                if !suppress {
                    let _ = window.hide();
                }
            }
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
                // Closing the regular window drops the Dock icon but keeps the
                // app alive in the menu bar.
                if window.label() == "app" {
                    let _ = window
                        .app_handle()
                        .set_activation_policy(tauri::ActivationPolicy::Accessory);
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::refresh_onboarding,
            commands::add_site,
            commands::update_site,
            commands::remove_site,
            commands::inspect_port,
            commands::kill_port_owner,
            commands::start_site,
            commands::stop_site,
            commands::restart_site,
            commands::start_service,
            commands::stop_service,
            commands::restart_service,
            commands::save_settings,
            commands::inspect_project,
            commands::open_site,
            commands::open_site_in_editor,
            commands::set_site_exposed,
            commands::start_tunnel,
            commands::stop_tunnel,
            commands::open_url,
            commands::open_path,
            commands::open_data_dir,
            commands::get_logs,
            commands::clear_logs,
            commands::hide_window,
            commands::show_window,
            commands::show_app_window,
            commands::hide_app_window,
            commands::quit_app,
            commands::install_dns_resolver,
            commands::remove_dns_resolver,
            commands::trust_ca,
            commands::export_ca,
            commands::restart_dns,
            commands::set_suppress_hide,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Nodevan");

    app.run(|app_handle, event| match event {
        // Opening Nodevan from Finder, Spotlight or the Dock should reveal the
        // panel next to the menu-bar icon instead of doing nothing.
        tauri::RunEvent::Ready => {
            let handle = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(600)).await;
                tray::show_app_window(&handle);
            });
        }
        tauri::RunEvent::Reopen { .. } => tray::show_app_window(app_handle),
        tauri::RunEvent::Exit => {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.shutdown();
            }
        }
        _ => {}
    });
}
