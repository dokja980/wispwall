//! Per-user Windows startup integration (HKCU Run key, no admin rights).

use crate::error::AppError;
use std::path::Path;

pub const APP_KEY: &str = "Wispwall";

/// Flag the app understands as "start hidden in the tray".
pub const MINIMIZED_FLAG: &str = "--minimized";

/// The command line written to the Run key: quoted path, started minimized.
pub fn command_line(exe: &Path) -> String {
    format!("\"{}\" {MINIMIZED_FLAG}", exe.display())
}

#[cfg(windows)]
pub fn set_launch_at_startup(enabled: bool) -> Result<(), AppError> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    use winreg::RegKey;

    let run = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            KEY_SET_VALUE,
        )
        .map_err(|e| AppError::Message(format!("cannot open the startup registry key: {e}")))?;
    if enabled {
        let exe = std::env::current_exe()?;
        run.set_value(APP_KEY, &command_line(&exe))
            .map_err(|e| AppError::Message(format!("cannot enable startup: {e}")))?;
    } else {
        match run.delete_value(APP_KEY) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(AppError::Message(format!("cannot disable startup: {e}"))),
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_launch_at_startup(_enabled: bool) -> Result<(), AppError> {
    Err(AppError::Message(
        "startup integration is only supported on Windows".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_is_quoted_and_minimized() {
        let line = command_line(Path::new("C:\\Program Files\\Wispwall\\wispwall.exe"));
        assert_eq!(
            line,
            "\"C:\\Program Files\\Wispwall\\wispwall.exe\" --minimized"
        );
    }

    #[test]
    fn non_windows_rejects_startup_changes() {
        #[cfg(not(windows))]
        assert!(set_launch_at_startup(true).is_err());
    }
}
