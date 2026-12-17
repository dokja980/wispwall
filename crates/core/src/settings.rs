//! Application settings: versioned, validated JSON persisted with atomic writes.

use crate::error::AppError;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const SETTINGS_VERSION: u32 = 1;

/// The frame rates Wispwall is allowed to run at (see the product spec).
pub const SUPPORTED_FPS: [u32; 4] = [15, 24, 30, 60];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PerformanceMode {
    BatterySaver,
    #[default]
    Balanced,
    Performance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub version: u32,
    /// Playback FPS for live wallpapers; one of [`SUPPORTED_FPS`].
    pub fps: u32,
    pub performance_mode: PerformanceMode,
    pub pause_during_fullscreen: bool,
    pub smart_performance: bool,
    pub launch_at_startup: bool,
    pub minimize_to_tray: bool,
    pub theme: Theme,
    /// Wallpaper currently applied through the app, if any.
    pub selected_wallpaper_id: Option<i64>,
    pub audio_enabled: bool,
    /// 0–100.
    pub volume: u8,
    /// Show a cached still frame instead of the live wallpaper in saver modes.
    pub static_fallback: bool,
    pub default_import_dir: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            fps: 30,
            performance_mode: PerformanceMode::Balanced,
            pause_during_fullscreen: true,
            smart_performance: true,
            launch_at_startup: false,
            minimize_to_tray: true,
            theme: Theme::Dark,
            selected_wallpaper_id: None,
            audio_enabled: false,
            volume: 60,
            static_fallback: true,
            default_import_dir: None,
        }
    }
}

impl AppSettings {
    pub fn validate(&self) -> Result<(), AppError> {
        if !SUPPORTED_FPS.contains(&self.fps) {
            return Err(AppError::InvalidSettings(format!(
                "fps must be one of {SUPPORTED_FPS:?} (got {})",
                self.fps
            )));
        }
        if self.volume > 100 {
            return Err(AppError::InvalidSettings(format!(
                "volume must be between 0 and 100 (got {})",
                self.volume
            )));
        }
        if self.version > SETTINGS_VERSION {
            return Err(AppError::InvalidSettings(format!(
                "settings version {} is newer than this app supports ({SETTINGS_VERSION}); update Wispwall",
                self.version
            )));
        }
        Ok(())
    }
}

/// Load settings, tolerating damage: a missing file yields defaults, and a
/// corrupt or invalid file is quarantined next to the original instead of
/// blocking startup forever.
pub fn load(path: &Path) -> Result<AppSettings, AppError> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(AppSettings::default()),
        Err(e) => return Err(e.into()),
    };
    match serde_json::from_slice::<AppSettings>(&bytes) {
        Ok(settings) if settings.validate().is_ok() => Ok(settings),
        _ => {
            let backup = path.with_extension(format!("json.corrupt-{}", crate::unix_millis()));
            let _ = std::fs::rename(path, &backup);
            Ok(AppSettings::default())
        }
    }
}

/// Persist settings atomically: write a temporary file, then rename over the
/// target so a crash can never leave a half-written config.
pub fn save(path: &Path, settings: &AppSettings) -> Result<(), AppError> {
    settings.validate()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(settings)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "wispwall-settings-{tag}-{}-{}",
            std::process::id(),
            crate::unix_millis()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_are_valid() {
        let settings = AppSettings::default();
        assert_eq!(settings.fps, 30);
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn rejects_unsupported_fps() {
        let mut settings = AppSettings {
            fps: 61,
            ..Default::default()
        };
        assert!(settings.validate().is_err());
        settings.fps = 60;
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn rejects_invalid_volume() {
        let settings = AppSettings {
            volume: 101,
            ..Default::default()
        };
        assert!(settings.validate().is_err());
    }

    #[test]
    fn rejects_newer_settings_version() {
        let settings = AppSettings {
            version: SETTINGS_VERSION + 1,
            ..Default::default()
        };
        assert!(settings.validate().is_err());
    }

    #[test]
    fn missing_file_loads_defaults() {
        let dir = temp_dir("missing");
        let loaded = load(&dir.join("settings.json")).unwrap();
        assert_eq!(loaded, AppSettings::default());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn round_trips() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("settings.json");
        let settings = AppSettings {
            fps: 60,
            theme: Theme::Light,
            volume: 12,
            ..Default::default()
        };
        save(&path, &settings).unwrap();
        assert_eq!(load(&path).unwrap(), settings);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_file_is_quarantined() {
        let dir = temp_dir("corrupt");
        let path = dir.join("settings.json");
        std::fs::write(&path, b"{not valid json").unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded, AppSettings::default());
        assert!(!path.exists());
        let quarantined = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().contains("corrupt"));
        assert!(
            quarantined,
            "corrupt settings file should be kept for inspection"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn save_rejects_invalid_settings() {
        let dir = temp_dir("invalid");
        let settings = AppSettings {
            fps: 7,
            ..Default::default()
        };
        assert!(save(&dir.join("settings.json"), &settings).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
