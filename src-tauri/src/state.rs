//! Shared application state managed by Tauri.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use tauri::{AppHandle, Manager};
use wispwall_core::error::AppError;
use wispwall_core::host_protocol::{HostCommand, HostEvent, HostStatus};
use wispwall_core::settings::PerformanceMode;

pub struct AppState {
    /// SQLite connection to the wallpaper library.
    pub db: Mutex<Connection>,
    /// Path of the persisted settings JSON file.
    pub settings_path: PathBuf,
    /// Directory holding cached thumbnails.
    pub thumb_dir: PathBuf,
    /// Directory for static fallback frames and other caches.
    pub cache_dir: PathBuf,
    /// Directory for the wallpaper-host log.
    pub log_dir: PathBuf,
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
        let cache_dir = data_dir.join("cache");
        std::fs::create_dir_all(&cache_dir)?;
        let log_dir = data_dir.join("logs");
        std::fs::create_dir_all(&log_dir)?;
        let db = wispwall_core::library::open(&data_dir.join("library.db"))?;
        Ok(Self {
            db: Mutex::new(db),
            settings_path: data_dir.join("settings.json"),
            thumb_dir,
            cache_dir,
            log_dir,
            host: Mutex::new(None),
        })
    }
}

/// The policy the host should run with, derived from persisted settings.
pub struct HostPolicy {
    pub mode: PerformanceMode,
    pub fps: u32,
    pub pause_during_fullscreen: bool,
    pub smart_performance: bool,
}

/// Handle to the separate wallpaper host process that renders live wallpapers.
pub struct HostProcess {
    child: Child,
    stdin: ChildStdin,
    status: Arc<Mutex<Option<HostStatus>>>,
    last_error: Arc<Mutex<Option<String>>>,
}

impl HostProcess {
    pub fn spawn(
        wallpaper_path: &str,
        policy: &HostPolicy,
        volume: u8,
        cache_dir: &Path,
        log_dir: &Path,
    ) -> Result<Self, AppError> {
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
        let mode = match policy.mode {
            PerformanceMode::BatterySaver => "batterySaver",
            PerformanceMode::Balanced => "balanced",
            PerformanceMode::Performance => "performance",
        };

        // Keep the host's stderr: it is the only window into a failing run.
        let log_path = log_dir.join("host.log");
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .map_err(|e| AppError::Message(format!("cannot open the host log: {e}")))?;

        let mut child = Command::new(&host_path)
            .arg("--wallpaper")
            .arg(wallpaper_path)
            .arg("--fps")
            .arg(policy.fps.to_string())
            .arg("--volume")
            .arg(volume.to_string())
            .arg("--performance-mode")
            .arg(mode)
            .arg("--pause-fullscreen")
            .arg(if policy.pause_during_fullscreen {
                "1"
            } else {
                "0"
            })
            .arg("--smart-performance")
            .arg(if policy.smart_performance { "1" } else { "0" })
            .arg("--cache-dir")
            .arg(cache_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(log))
            .spawn()
            .map_err(|e| AppError::Message(format!("cannot start the wallpaper host: {e}")))?;
        let stdin = child.stdin.take().ok_or_else(|| {
            AppError::Message("cannot open the wallpaper host control pipe".into())
        })?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::Message("cannot read the wallpaper host status".into()))?;

        // Consume status events on a side thread; the UI polls the latest.
        let status: Arc<Mutex<Option<HostStatus>>> = Arc::new(Mutex::new(None));
        let last_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let shared_status = Arc::clone(&status);
        let shared_error = Arc::clone(&last_error);
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                match serde_json::from_str::<HostEvent>(&line) {
                    Ok(HostEvent::Status { status }) => {
                        if let Ok(mut current) = shared_status.lock() {
                            *current = Some(status);
                        }
                    }
                    Ok(HostEvent::Error { message }) => {
                        if let Ok(mut current) = shared_error.lock() {
                            *current = Some(message);
                        }
                    }
                    _ => {}
                }
            }
        });

        Ok(Self {
            child,
            stdin,
            status,
            last_error,
        })
    }

    pub fn status(&self) -> Option<HostStatus> {
        self.status.lock().ok().and_then(|status| status.clone())
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.lock().ok().and_then(|error| error.clone())
    }

    /// Exit code when the host process has already ended.
    pub fn exited(&mut self) -> Option<i32> {
        match self.child.try_wait() {
            Ok(Some(status)) => status.code(),
            _ => None,
        }
    }

    pub fn send(&mut self, command: &HostCommand) -> Result<(), AppError> {
        let line = serde_json::to_string(command)?;
        writeln!(self.stdin, "{line}")
            .and_then(|()| self.stdin.flush())
            .map_err(|e| AppError::Message(format!("cannot reach the wallpaper host: {e}")))
    }

    /// Ask the host to exit and wait for it (it cleans up its window), with a
    /// deadline so a hung host can never freeze the app.
    pub fn stop(&mut self) {
        let _ = self.send(&HostCommand::Stop);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
                Err(_) => break,
            }
        }
        let _ = self.child.kill();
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
