//! Shared application state managed by Tauri.

use std::path::PathBuf;
use std::sync::Mutex;

use rusqlite::Connection;
use tauri::{AppHandle, Manager};
use wispwall_core::error::AppError;

pub struct AppState {
    /// SQLite connection to the wallpaper library.
    pub db: Mutex<Connection>,
    /// Path of the persisted settings JSON file.
    pub settings_path: PathBuf,
    /// Directory holding cached thumbnails.
    pub thumb_dir: PathBuf,
}

impl AppState {
    pub fn initialize(app: &AppHandle) -> Result<Self, AppError> {
        let data_dir = app
            .path()
            .app_data_dir()
            .map_err(|e| AppError::Message(format!("cannot resolve app data directory: {e}")))?;
        std::fs::create_dir_all(&data_dir)?;
        let thumb_dir = data_dir.join("thumbnails");
        std::fs::create_dir_all(&thumb_dir)?;
        let db = wispwall_core::library::open(&data_dir.join("library.db"))?;
        Ok(Self {
            db: Mutex::new(db),
            settings_path: data_dir.join("settings.json"),
            thumb_dir,
        })
    }
}
