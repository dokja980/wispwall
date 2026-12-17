//! Windows static wallpaper integration (Win32 + registry style).

use crate::error::AppError;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETDESKWALLPAPER,
};

/// WallpaperStyle 10 = Fill. (Kept here so Phase 4 can expose fit/center/span.)
const WALLPAPER_STYLE_FILL: &str = "10";

/// Apply a static image as the desktop wallpaper for all monitors.
///
/// Uses the native Windows path: `SystemParametersInfoW` tells the shell to
/// draw the image, so no Wispwall process needs to keep running.
pub fn apply_static(path: &Path) -> Result<(), AppError> {
    if !path.is_file() {
        return Err(AppError::Message(format!(
            "wallpaper file is missing: {}",
            path.display()
        )));
    }
    set_style_fill()?;

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            wide.as_ptr() as *mut std::ffi::c_void,
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    };
    if ok == 0 {
        return Err(AppError::Message(format!(
            "Windows rejected the wallpaper change: {}",
            std::io::Error::last_os_error()
        )));
    }
    Ok(())
}

fn set_style_fill() -> Result<(), AppError> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    use winreg::RegKey;

    let desktop = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags("Control Panel\\Desktop", KEY_SET_VALUE)
        .map_err(|e| {
            AppError::Message(format!("cannot open desktop settings registry key: {e}"))
        })?;
    desktop
        .set_value("WallpaperStyle", &WALLPAPER_STYLE_FILL)
        .map_err(|e| AppError::Message(format!("cannot set wallpaper style: {e}")))?;
    desktop
        .set_value("TileWallpaper", &"0")
        .map_err(|e| AppError::Message(format!("cannot set wallpaper tiling: {e}")))?;
    Ok(())
}
