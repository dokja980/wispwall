//! Wispwall core: everything that is not the UI shell.
//!
//! This crate has no dependency on Tauri so the logic can be compiled and
//! tested on any platform, including non-Windows CI and development machines.

pub mod error;
pub mod host_protocol;
pub mod importer;
pub mod library;
pub mod rotation;
pub mod settings;
pub mod startup;
pub mod wallpaper;

/// Current unix time in milliseconds.
pub fn unix_millis() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
