mod commands;
mod state;

use state::AppState;
use tauri::Manager;

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let state = AppState::initialize(app.handle())?;
            app.manage(state);
            Ok(())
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
