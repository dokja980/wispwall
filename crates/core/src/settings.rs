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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PlaylistMode {
    #[default]
    Sequential,
    Random,
}

/// A named snapshot of performance-related settings, switchable quickly
/// (the spec's Gaming / Study / Normal / Custom profiles).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub name: String,
    pub performance_mode: PerformanceMode,
    pub fps: u32,
    pub pause_during_fullscreen: bool,
    pub smart_performance: bool,
    pub static_fallback: bool,
}

impl Profile {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            performance_mode: PerformanceMode::Balanced,
            fps: 30,
            pause_during_fullscreen: true,
            smart_performance: true,
            static_fallback: true,
        }
    }
}

/// Which wallpaper belongs to which monitor (monitor id from the shell's
/// desktop wallpaper interface, e.g. a `\\?\DISPLAY...` device path).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorAssignment {
    pub monitor_id: String,
    pub wallpaper_id: Option<i64>,
}

fn default_profiles() -> Vec<Profile> {
    let mut gaming = Profile::new("Gaming");
    gaming.performance_mode = PerformanceMode::Performance;
    gaming.fps = 60;
    let mut study = Profile::new("Study");
    study.performance_mode = PerformanceMode::BatterySaver;
    study.fps = 24;
    let normal = Profile::new("Normal");
    let mut custom = Profile::new("Custom");
    custom.smart_performance = false;
    vec![gaming, study, normal, custom]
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
    /// Named performance profiles; built-in defaults on first run.
    pub profiles: Vec<Profile>,
    pub active_profile: Option<String>,
    /// Per-monitor wallpaper choice (empty = one wallpaper everywhere).
    pub monitor_wallpapers: Vec<MonitorAssignment>,
    /// Playlist rotation: which playlist, how often, in what order.
    pub playlist_id: Option<i64>,
    pub playlist_interval_minutes: u32,
    pub playlist_mode: PlaylistMode,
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
            profiles: default_profiles(),
            active_profile: None,
            monitor_wallpapers: Vec::new(),
            playlist_id: None,
            playlist_interval_minutes: 60,
            playlist_mode: PlaylistMode::Sequential,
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
        if self.playlist_interval_minutes < 5 {
            return Err(AppError::InvalidSettings(
                "playlist interval must be at least 5 minutes".into(),
            ));
        }
        let mut names = std::collections::HashSet::new();
        for profile in &self.profiles {
            if profile.name.trim().is_empty() {
                return Err(AppError::InvalidSettings(
                    "profile names cannot be empty".into(),
                ));
            }
            if !names.insert(profile.name.trim().to_lowercase()) {
                return Err(AppError::InvalidSettings(format!(
                    "duplicate profile name: {}",
                    profile.name
                )));
            }
            if !SUPPORTED_FPS.contains(&profile.fps) {
                return Err(AppError::InvalidSettings(format!(
                    "profile {} has an unsupported fps: {}",
                    profile.name, profile.fps
                )));
            }
        }
        Ok(())
    }

    /// Copy a profile's values into the live settings.
    pub fn apply_profile(&mut self, name: &str) -> bool {
        let Some(profile) = self
            .profiles
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
            .cloned()
        else {
            return false;
        };
        self.performance_mode = profile.performance_mode;
        self.fps = profile.fps;
        self.pause_during_fullscreen = profile.pause_during_fullscreen;
        self.smart_performance = profile.smart_performance;
        self.static_fallback = profile.static_fallback;
        self.active_profile = Some(profile.name);
        true
    }

    /// Capture the current live values as a named profile (replacing one with
    /// the same name, case-insensitively).
    pub fn save_profile(&mut self, name: &str) {
        let profile = Profile {
            name: name.trim().to_string(),
            performance_mode: self.performance_mode,
            fps: self.fps,
            pause_during_fullscreen: self.pause_during_fullscreen,
            smart_performance: self.smart_performance,
            static_fallback: self.static_fallback,
        };
        self.profiles
            .retain(|p| !p.name.eq_ignore_ascii_case(&profile.name));
        self.profiles.push(profile.clone());
        self.profiles.sort_by_key(|p| p.name.to_lowercase());
        self.active_profile = Some(profile.name);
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
        Ok(settings) if settings.version > SETTINGS_VERSION => Err(AppError::InvalidSettings(format!(
            "settings version {} is newer than this app supports ({SETTINGS_VERSION}); update Wispwall",
            settings.version
        ))),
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
    fn newer_settings_file_is_kept_not_quarantined() {
        let dir = temp_dir("newer");
        let path = dir.join("settings.json");
        let settings = AppSettings {
            version: SETTINGS_VERSION + 1,
            ..Default::default()
        };
        std::fs::write(&path, serde_json::to_vec(&settings).unwrap()).unwrap();
        assert!(load(&path).is_err());
        assert!(
            path.exists(),
            "a newer settings file must never be moved away"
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
    #[test]
    fn defaults_include_the_built_in_profiles() {
        let settings = AppSettings::default();
        let names: Vec<_> = settings.profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Gaming", "Study", "Normal", "Custom"]);
        assert_eq!(settings.playlist_interval_minutes, 60);
    }

    #[test]
    fn applying_a_profile_copies_its_values() {
        let mut settings = AppSettings::default();
        assert!(settings.apply_profile("gaming"));
        assert_eq!(settings.performance_mode, PerformanceMode::Performance);
        assert_eq!(settings.fps, 60);
        assert_eq!(settings.active_profile.as_deref(), Some("Gaming"));

        assert!(!settings.apply_profile("nope"));
    }

    #[test]
    fn saving_a_profile_replaces_by_name() {
        let mut settings = AppSettings {
            fps: 15,
            ..Default::default()
        };
        settings.save_profile("Gaming");
        assert_eq!(
            settings
                .profiles
                .iter()
                .find(|p| p.name == "Gaming")
                .unwrap()
                .fps,
            15
        );
        assert_eq!(
            settings
                .profiles
                .iter()
                .filter(|p| p.name == "Gaming")
                .count(),
            1
        );
    }

    #[test]
    fn rejects_out_of_range_playlist_interval() {
        let settings = AppSettings {
            playlist_interval_minutes: 1,
            ..Default::default()
        };
        assert!(settings.validate().is_err());
    }

    #[test]
    fn rejects_duplicate_profile_names() {
        let mut settings = AppSettings::default();
        settings.profiles.push(Profile::new("gaming"));
        assert!(settings.validate().is_err());
    }
}
