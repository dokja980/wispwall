//! Wispwall wallpaper host.
//!
//! A native process (no WebView) that renders live wallpapers on the Windows
//! desktop behind the icons. It is spawned by the Wispwall app and controlled
//! through a line-delimited JSON protocol on stdin/stdout.
//!
//! Phase 2: animated GIF playback. Video playback joins through the same
//! media loop once the media foundation decoder lands.

// The render loop only runs on Windows; on other platforms these modules are
// exercised by the unit tests instead.
#![cfg_attr(not(windows), allow(dead_code))]

mod clock;
mod gif_player;
#[cfg(windows)]
mod windows;

use gif_player::GifPlayer;
use protocol::{HostCommand, HostEvent};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
#[cfg(windows)]
use std::time::Duration;
use wispwall_core::host_protocol as protocol;

struct Options {
    wallpaper: PathBuf,
    fps: u32,
}

fn parse_options(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut wallpaper = None;
    let mut fps = 30u32;
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--wallpaper" => {
                wallpaper = Some(PathBuf::from(
                    args.next().ok_or("--wallpaper needs a value")?,
                ))
            }
            "--fps" => {
                fps = args
                    .next()
                    .ok_or("--fps needs a value")?
                    .parse()
                    .map_err(|_| "invalid --fps".to_string())?
            }
            // Accepted for the video stage; GIFs have no audio.
            "--volume" | "--muted" => {
                if arg == "--volume" {
                    args.next();
                }
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    let wallpaper = wallpaper.ok_or("--wallpaper is required")?;
    if !wallpaper.is_file() {
        return Err(format!(
            "wallpaper file does not exist: {}",
            wallpaper.display()
        ));
    }
    Ok(Options {
        wallpaper,
        fps: fps.clamp(1, 240),
    })
}

fn main() {
    let options = match parse_options(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(message) => {
            protocol::emit(&HostEvent::Error {
                message: message.clone(),
            });
            eprintln!("wispwall-host: {message}");
            std::process::exit(2);
        }
    };
    let commands = spawn_command_reader();
    if let Err(message) = run(options, commands) {
        protocol::emit(&HostEvent::Error {
            message: message.clone(),
        });
        eprintln!("wispwall-host: {message}");
        std::process::exit(1);
    }
}

/// Read control commands from stdin on a side thread so the render loop
/// never blocks on the parent process.
fn spawn_command_reader() -> Receiver<HostCommand> {
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        use std::io::BufRead;
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            match line {
                Ok(line) => {
                    if let Some(command) = protocol::parse_command(&line) {
                        if sender.send(command).is_err() {
                            break;
                        }
                    }
                }
                Err(_) => break,
            }
        }
    });
    receiver
}

fn run(options: Options, commands: Receiver<HostCommand>) -> Result<(), String> {
    let player = GifPlayer::open(&options.wallpaper)?;
    let clock = clock::FrameClock::new(options.fps);

    #[cfg(windows)]
    {
        let mut player = player;
        let mut clock = clock;
        let mut surface = windows::DesktopSurface::attach()?;
        protocol::emit(&HostEvent::Ready {
            pid: std::process::id(),
        });

        let mut paused = false;
        loop {
            surface.pump_messages();
            while let Ok(command) = commands.try_recv() {
                match command {
                    HostCommand::Stop => {
                        protocol::emit(&HostEvent::Stopped);
                        return Ok(());
                    }
                    HostCommand::Pause => {
                        paused = true;
                        protocol::emit(&HostEvent::Paused);
                    }
                    HostCommand::Resume => {
                        paused = false;
                        protocol::emit(&HostEvent::Resumed);
                    }
                    HostCommand::SetFps { fps } => clock.set_fps(fps.clamp(1, 240)),
                    // Audio arrives with video playback.
                    HostCommand::SetVolume { .. } | HostCommand::SetMuted { .. } => {}
                }
            }

            if paused {
                std::thread::sleep(Duration::from_millis(15));
                continue;
            }

            match player.next_frame()? {
                Some(frame) => {
                    surface.present(frame.rgba, frame.width, frame.height)?;
                    // The GIF's own delay paces the animation; the FPS setting
                    // caps it so slow GIFs keep their timing.
                    std::thread::sleep(frame.delay.max(clock.interval()));
                }
                None => return Ok(()),
            }
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (player, clock, commands);
        Err("wallpaper hosting is only supported on Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wallpaper_and_fps() {
        let dir = std::env::temp_dir();
        let file = dir.join(format!("wispwall-opt-{}.gif", std::process::id()));
        std::fs::write(&file, b"x").unwrap();

        let options = parse_options(
            ["--wallpaper", file.to_str().unwrap(), "--fps", "60"]
                .into_iter()
                .map(String::from),
        )
        .unwrap();
        assert_eq!(options.fps, 60);

        assert!(parse_options(["--fps", "60"].into_iter().map(String::from)).is_err());
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn rejects_unknown_arguments() {
        assert!(parse_options(["--explode"].into_iter().map(String::from)).is_err());
    }

    #[test]
    fn clamps_fps() {
        let dir = std::env::temp_dir();
        let file = dir.join(format!("wispwall-opt-clamp-{}.gif", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        let options = parse_options(
            ["--wallpaper", file.to_str().unwrap(), "--fps", "9999"]
                .into_iter()
                .map(String::from),
        )
        .unwrap();
        assert_eq!(options.fps, 240);
        std::fs::remove_file(file).unwrap();
    }
}
