mod commands;
mod state;

use state::AppState;
use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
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
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Wispwall");
}
