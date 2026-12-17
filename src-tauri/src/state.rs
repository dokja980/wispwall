//! Shared application state managed by Tauri.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;

use rusqlite::Connection;
use tauri::{AppHandle, Manager};
use wispwall_core::error::AppError;
use wispwall_core::host_protocol::HostCommand;

pub struct AppState {
    /// SQLite connection to the wallpaper library.
    pub db: Mutex<Connection>,
    /// Path of the persisted settings JSON file.
    pub settings_path: PathBuf,
    /// Directory holding cached thumbnails.
    pub thumb_dir: PathBuf,
    /// Running live-wallpaper host, if any.
    pub host: Mutex<Option<HostProcess>>,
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
            host: Mutex::new(None),
        })
    }
}

/// Handle to the separate wallpaper host process that renders live wallpapers.
pub struct HostProcess {
    child: Child,
    stdin: ChildStdin,
}

impl HostProcess {
    pub fn spawn(wallpaper_path: &str, fps: u32, volume: u8) -> Result<Self, AppError> {
        let exe_dir = std::env::current_exe()
            .map_err(|e| AppError::Message(format!("cannot locate the app executable: {e}")))?
            .parent()
            .ok_or_else(|| AppError::Message("cannot locate the app directory".into()))?
            .to_path_buf();
        let host_path = exe_dir.join("wispwall-host.exe");
        if !host_path.is_file() {
            return Err(AppError::Message(format!(
                "wallpaper host not found at {} (build it with: cargo build -p wispwall-host)",
                host_path.display()
            )));
        }
        let mut child = Command::new(&host_path)
            .arg("--wallpaper")
            .arg(wallpaper_path)
            .arg("--fps")
            .arg(fps.to_string())
            .arg("--volume")
            .arg(volume.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| AppError::Message(format!("cannot start the wallpaper host: {e}")))?;
        let stdin = child.stdin.take().ok_or_else(|| {
            AppError::Message("cannot open the wallpaper host control pipe".into())
        })?;
        Ok(Self { child, stdin })
    }

    pub fn send(&mut self, command: &HostCommand) -> Result<(), AppError> {
        let line = serde_json::to_string(command)?;
        writeln!(self.stdin, "{line}")
            .and_then(|()| self.stdin.flush())
            .map_err(|e| AppError::Message(format!("cannot reach the wallpaper host: {e}")))
    }

    /// Ask the host to exit and wait for it (it cleans up its window).
    pub fn stop(&mut self) {
        let _ = self.send(&HostCommand::Stop);
        let _ = self.child.wait();
    }
}

impl Drop for HostProcess {
    fn drop(&mut self) {
        // Safety net: never leave an orphan wallpaper process behind.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
