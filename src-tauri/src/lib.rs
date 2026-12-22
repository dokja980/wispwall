mod commands;
mod rotation;
mod state;

use state::AppState;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::Manager;
use wispwall_core::host_protocol::HostCommand;

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let state = AppState::initialize(app.handle())?;
            app.manage(state);

            // System tray: quick controls without the window.
            let show = MenuItem::with_id(app, "show", "Open Wispwall", true, None::<&str>)?;
            let pause = MenuItem::with_id(app, "pause", "Pause wallpaper", true, None::<&str>)?;
            let resume = MenuItem::with_id(app, "resume", "Resume wallpaper", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &pause, &resume, &quit])?;
            TrayIconBuilder::with_id("main")
                .icon(tauri::image::Image::from_bytes(include_bytes!(
                    "../icons/32x32.png"
                ))?)
                .tooltip("Wispwall")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                    "pause" => {
                        if let Some(state) = app.try_state::<AppState>() {
                            let _ = commands::send_to_running_host(&state, &HostCommand::Pause);
                        }
                    }
                    "resume" => {
                        if let Some(state) = app.try_state::<AppState>() {
                            let _ = commands::send_to_running_host(&state, &HostCommand::Resume);
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            // "Start with Windows" launches us with --minimized: stay in the
            // tray instead of opening the window at sign-in.
            if std::env::args().any(|arg| arg == "--minimized") {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }

            // The host dies with the app, so bring the last live wallpaper
            // back. At sign-in the shell may still be starting; the host also
            // waits for it, this is just a head start.
            let restore_handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1500));
                if let Some(state) = restore_handle.try_state::<AppState>() {
                    if let Err(error) = commands::restore_live_wallpaper(&state) {
                        eprintln!("wispwall: cannot restore the live wallpaper: {error}");
                    }
                }
            });

            rotation::spawn(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window keeps Wispwall in the tray when configured.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let minimize_to_tray = app
                    .try_state::<AppState>()
                    .and_then(|state| {
                        wispwall_core::settings::load(&state.settings_path)
                            .ok()
                            .map(|settings| settings.minimize_to_tray)
                    })
                    .unwrap_or(true);
                if minimize_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::import_paths,
            commands::list_wallpapers,
            commands::get_thumbnail,
            commands::set_favorite,
            commands::remove_wallpaper,
            commands::apply_wallpaper,
            commands::get_active_wallpaper,
            commands::open_in_explorer,
            commands::stop_host,
            commands::pause_host,
            commands::resume_host,
            commands::get_host_status,
            commands::create_collection,
            commands::list_collections,
            commands::add_to_collection,
            commands::remove_from_collection,
            commands::delete_collection,
            commands::list_collection_wallpapers,
            commands::create_playlist,
            commands::list_playlists,
            commands::add_to_playlist,
            commands::remove_from_playlist,
            commands::delete_playlist,
            commands::list_playlist_wallpapers,
            commands::apply_profile,
            commands::list_monitors,
            commands::set_monitor_wallpaper,
            commands::apply_monitor_wallpapers,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build Wispwall");

    app.run(|app_handle, event| {
        // Never leave the wallpaper host running after the app exits.
        if matches!(event, tauri::RunEvent::Exit) {
            if let Some(state) = app_handle.try_state::<AppState>() {
                if let Ok(mut host) = state.host.lock() {
                    if let Some(mut process) = host.take() {
                        process.stop();
                    }
                }
            }
        }
    });
}
