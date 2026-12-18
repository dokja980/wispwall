//! Applying wallpapers to the Windows desktop.
//!
//! Static images use the native Windows mechanism: the OS itself draws the
//! wallpaper, so nothing of ours runs afterwards. Animated/video wallpapers
//! are hosted by the separate native `wispwall-host` process.

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::{apply_static, apply_static_per_monitor, list_monitor_ids};

#[cfg(not(windows))]
pub fn apply_static(_path: &std::path::Path) -> Result<(), crate::error::AppError> {
    Err(crate::error::AppError::Message(
        "applying a wallpaper requires Windows".into(),
    ))
}

#[cfg(not(windows))]
pub fn apply_static_per_monitor(
    _assignments: &[(String, String)],
) -> Result<(), crate::error::AppError> {
    Err(crate::error::AppError::Message(
        "applying a wallpaper requires Windows".into(),
    ))
}

#[cfg(not(windows))]
pub fn list_monitor_ids() -> Result<Vec<String>, crate::error::AppError> {
    Err(crate::error::AppError::Message(
        "listing monitors requires Windows".into(),
    ))
}
