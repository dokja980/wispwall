//! Playlist rotation: periodically applies the next wallpaper from the
//! configured playlist while Wispwall runs.

use std::time::{Duration, Instant};

use tauri::Manager;
use wispwall_core::{library, rotation, settings};

use crate::commands;
use crate::state::AppState;

/// How often the rotation thread wakes up to check whether a rotation is due.
const CHECK_INTERVAL: Duration = Duration::from_secs(30);

pub fn spawn(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut last_rotation = Instant::now();
        loop {
            std::thread::sleep(CHECK_INTERVAL);
            if let Err(error) = rotate_once(&app, &mut last_rotation) {
                eprintln!("wispwall: playlist rotation failed: {error}");
            }
        }
    });
}

fn rotate_once(app: &tauri::AppHandle, last_rotation: &mut Instant) -> Result<(), String> {
    let state = app.state::<AppState>();
    let persisted = settings::load(&state.settings_path).map_err(|e| e.to_string())?;
    let Some(playlist_id) = persisted.playlist_id else {
        return Ok(());
    };
    let interval = Duration::from_secs(u64::from(persisted.playlist_interval_minutes) * 60);
    if last_rotation.elapsed() < interval {
        return Ok(());
    }
    *last_rotation = Instant::now();

    let ids = {
        let conn = state
            .db
            .lock()
            .map_err(|_| "wallpaper database lock was poisoned".to_string())?;
        library::list_playlist_wallpapers(&conn, playlist_id)
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|wallpaper| wallpaper.id)
            .collect::<Vec<_>>()
    };

    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos() as u64)
        .unwrap_or(0);
    if let Some(next) = rotation::pick_next(
        &ids,
        persisted.selected_wallpaper_id,
        persisted.playlist_mode,
        seed,
    ) {
        commands::apply_wallpaper_core(state.inner(), next).map_err(|e| e.to_string())?;
    }
    Ok(())
}
