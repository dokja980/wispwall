//! Line-delimited JSON control protocol between the Wispwall app and the
//! wallpaper host process.
//!
//! The app writes [`HostCommand`] lines to the host's stdin; the host writes
//! [`HostEvent`] lines to stdout. Keeping the protocol in a plain module makes
//! it unit-testable on any platform.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum HostCommand {
    Pause,
    Resume,
    Stop,
    SetVolume { volume: u8 },
    SetMuted { muted: bool },
    SetFps { fps: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum HostEvent {
    Ready { pid: u32 },
    Paused,
    Resumed,
    Stopped,
    Error { message: String },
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
        ] {
            let line = encode_event(&event);
            let parsed: HostEvent = serde_json::from_str(&line).unwrap();
            assert_eq!(parsed, event);
        }
    }
}
