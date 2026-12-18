//! Line-delimited JSON control protocol between the Wispwall app and the
//! wallpaper host process.
//!
//! The app writes [`HostCommand`] lines to the host's stdin; the host writes
//! [`HostEvent`] lines to stdout. Keeping the protocol in a plain module makes
//! it unit-testable on any platform.

use crate::settings::PerformanceMode;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum HostCommand {
    Pause,
    Resume,
    Stop,
    SetVolume {
        volume: u8,
    },
    SetMuted {
        muted: bool,
    },
    SetFps {
        fps: u32,
    },
    /// Replace the whole performance policy at once.
    UpdatePolicy {
        mode: PerformanceMode,
        fps: u32,
        pause_during_fullscreen: bool,
        smart_performance: bool,
    },
}

/// Live state reported by the wallpaper host once per second while it runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HostStatus {
    pub paused: bool,
    pub pause_reason: Option<String>,
    pub fullscreen: bool,
    pub fallback_active: bool,
    pub fps_cap: u32,
    /// CPU usage of the host process itself (percent of one core).
    pub cpu_percent: f32,
    /// Working set of the host process in megabytes.
    pub memory_mb: f32,
    pub monitor_count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum HostEvent {
    Ready { pid: u32 },
    Paused,
    Resumed,
    Stopped,
    Error { message: String },
    Status { status: HostStatus },
}

pub fn parse_command(line: &str) -> Option<HostCommand> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    serde_json::from_str(line).ok()
}

pub fn encode_event(event: &HostEvent) -> String {
    serde_json::to_string(event).unwrap_or_default()
}

/// Write one event line to stdout. Errors are ignored: losing the log stream
/// must never crash the wallpaper.
pub fn emit(event: &HostEvent) {
    use std::io::Write;
    let line = encode_event(event);
    let mut stdout = std::io::stdout().lock();
    let _ = writeln!(stdout, "{line}");
    let _ = stdout.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_command() {
        assert_eq!(
            parse_command(r#"{"cmd":"pause"}"#),
            Some(HostCommand::Pause)
        );
        assert_eq!(
            parse_command(r#"{"cmd":"resume"}"#),
            Some(HostCommand::Resume)
        );
        assert_eq!(parse_command(r#"{"cmd":"stop"}"#), Some(HostCommand::Stop));
        assert_eq!(
            parse_command(r#"{"cmd":"set_volume","volume":35}"#),
            Some(HostCommand::SetVolume { volume: 35 })
        );
        assert_eq!(
            parse_command(r#"{"cmd":"set_muted","muted":true}"#),
            Some(HostCommand::SetMuted { muted: true })
        );
        assert_eq!(
            parse_command(r#"{"cmd":"set_fps","fps":60}"#),
            Some(HostCommand::SetFps { fps: 60 })
        );
        assert_eq!(
            parse_command(
                r#"{"cmd":"update_policy","mode":"batterySaver","fps":30,"pause_during_fullscreen":true,"smart_performance":false}"#
            ),
            Some(HostCommand::UpdatePolicy {
                mode: crate::settings::PerformanceMode::BatterySaver,
                fps: 30,
                pause_during_fullscreen: true,
                smart_performance: false,
            })
        );
    }

    #[test]
    fn rejects_garbage_and_empty_lines() {
        assert_eq!(parse_command(""), None);
        assert_eq!(parse_command("   "), None);
        assert_eq!(parse_command("not json"), None);
        assert_eq!(parse_command(r#"{"cmd":"explode"}"#), None);
        assert_eq!(parse_command(r#"{"cmd":"set_volume"}"#), None);
    }

    #[test]
    fn events_round_trip() {
        for event in [
            HostEvent::Ready { pid: 42 },
            HostEvent::Paused,
            HostEvent::Resumed,
            HostEvent::Stopped,
            HostEvent::Error {
                message: "boom".into(),
            },
            HostEvent::Status {
                status: HostStatus {
                    paused: true,
                    pause_reason: Some("fullscreen".into()),
                    fullscreen: true,
                    fallback_active: true,
                    fps_cap: 15,
                    cpu_percent: 2.5,
                    memory_mb: 42.0,
                    monitor_count: 2,
                },
            },
        ] {
            let line = encode_event(&event);
            let parsed: HostEvent = serde_json::from_str(&line).unwrap();
            assert_eq!(parsed, event);
        }
    }
}
