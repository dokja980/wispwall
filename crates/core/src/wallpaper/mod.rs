//! Applying wallpapers to the Windows desktop.
//!
//! Phase 1 handles static images through the native Windows mechanism:
//! the OS itself draws the wallpaper, so nothing of ours runs afterwards.
//! Animated/video hosting arrives in Phase 2 as a separate native host.

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::apply_static;

#[cfg(not(windows))]
pub fn apply_static(_path: &std::path::Path) -> Result<(), crate::error::AppError> {
    Err(crate::error::AppError::Message(
        "applying a wallpaper requires Windows".into(),
    ))
}
