//! Windows static wallpaper integration (Win32 + registry style), including
//! per-monitor wallpapers through the shell's `IDesktopWallpaper` interface.

use crate::error::AppError;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::HSTRING;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper, DWPOS_FILL};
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

/// Run `f` with an `IDesktopWallpaper`, managing COM init on this thread.
fn with_desktop_wallpaper<T>(
    f: impl FnOnce(&IDesktopWallpaper) -> windows::core::Result<T>,
) -> Result<T, AppError> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // Already initialized with another threading model is fine to use,
        // but then we must not uninitialize it.
        let initialized_here = hr.is_ok();
        let result = (|| -> windows::core::Result<T> {
            let desktop: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
            f(&desktop)
        })();
        if initialized_here {
            CoUninitialize();
        }
        result.map_err(|e| AppError::Message(format!("desktop wallpaper interface failed: {e}")))
    }
}

fn pwstr_to_string(pointer: *mut u16) -> String {
    if pointer.is_null() {
        return String::new();
    }
    unsafe {
        let mut length = 0usize;
        while *pointer.add(length) != 0 {
            length += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(pointer, length))
    }
}

/// Device paths of the connected monitors, as named by the shell.
pub fn list_monitor_ids() -> Result<Vec<String>, AppError> {
    with_desktop_wallpaper(|desktop| unsafe {
        let count = desktop.GetMonitorDevicePathCount()?;
        let mut ids = Vec::with_capacity(count as usize);
        for index in 0..count {
            let path = desktop.GetMonitorDevicePathAt(index)?;
            ids.push(pwstr_to_string(path.0));
            CoTaskMemFree(Some(path.0 as *const std::ffi::c_void));
        }
        Ok(ids)
    })
}

/// Apply one wallpaper per monitor (`monitor device path`, `image path`).
pub fn apply_static_per_monitor(assignments: &[(String, String)]) -> Result<(), AppError> {
    with_desktop_wallpaper(|desktop| unsafe {
        desktop.SetPosition(DWPOS_FILL)?;
        for (monitor, path) in assignments {
            let monitor = HSTRING::from(monitor.as_str());
            let path = HSTRING::from(path.as_str());
            desktop.SetWallpaper(&monitor, &path)?;
        }
        Ok(())
    })
}
