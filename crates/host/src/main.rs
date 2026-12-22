//! Wispwall wallpaper host.
//!
//! A native process (no WebView) that renders live wallpapers on the Windows
//! desktop behind the icons. It is spawned by the Wispwall app and controlled
//! through a line-delimited JSON protocol on stdin/stdout.
//!
//! Phases: GIF and video playback, then smart performance (fullscreen
//! detection, battery awareness, adaptive FPS, static fallback).

// The render loop only runs on Windows; on other platforms these modules are
// exercised by the unit tests instead.
#![cfg_attr(not(windows), allow(dead_code))]
// A wallpaper host must never show a console window. Logs go to stderr,
// which the app redirects into a log file.
#![windows_subsystem = "windows"]

mod clock;
mod gif_player;
#[cfg(windows)]
mod metrics;
mod performance;
mod pixels;
mod power;
#[cfg(windows)]
mod video;
#[cfg(windows)]
mod windows;

use gif_player::GifPlayer;
#[cfg(windows)]
use pixels::PixelOrder;
use protocol::{HostCommand, HostEvent};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
#[cfg(windows)]
use std::time::Duration;
use wispwall_core::host_protocol as protocol;
use wispwall_core::settings::PerformanceMode;

/// The decoded media behind a running wallpaper.
enum Media {
    Gif(GifPlayer),
    #[cfg(windows)]
    Video(video::VideoPlayer),
}

fn open_media(path: &Path, fps: u32) -> Result<Media, String> {
    // Used by the video player on Windows only.
    let _ = fps;
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "gif" => Ok(Media::Gif(GifPlayer::open(path)?)),
        #[cfg(windows)]
        "mp4" | "webm" | "mkv" => Ok(Media::Video(video::VideoPlayer::open(path, fps)?)),
        #[cfg(not(windows))]
        "mp4" | "webm" | "mkv" => Err("video wallpapers require Windows".into()),
        other => Err(format!("unsupported wallpaper type: .{other}")),
    }
}

struct Options {
    wallpaper: PathBuf,
    fps: u32,
    performance_mode: PerformanceMode,
    pause_during_fullscreen: bool,
    smart_performance: bool,
    /// Where static fallback frames are cached.
    cache_dir: Option<PathBuf>,
    /// Render only on this monitor (per-monitor wallpapers).
    monitor_index: Option<u32>,
}

fn parse_options(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut wallpaper = None;
    let mut fps = 30u32;
    let mut performance_mode = PerformanceMode::Balanced;
    let mut pause_during_fullscreen = true;
    let mut smart_performance = true;
    let mut cache_dir = None;
    let mut monitor_index = None;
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
            "--performance-mode" => {
                performance_mode = parse_performance_mode(
                    args.next()
                        .ok_or("--performance-mode needs a value")?
                        .as_str(),
                )?
            }
            "--pause-fullscreen" => {
                pause_during_fullscreen = parse_flag(
                    args.next()
                        .ok_or("--pause-fullscreen needs a value")?
                        .as_str(),
                )?
            }
            "--smart-performance" => {
                smart_performance = parse_flag(
                    args.next()
                        .ok_or("--smart-performance needs a value")?
                        .as_str(),
                )?
            }
            "--cache-dir" => {
                cache_dir = Some(PathBuf::from(
                    args.next().ok_or("--cache-dir needs a value")?,
                ))
            }
            "--monitor-index" => {
                monitor_index = Some(
                    args.next()
                        .ok_or("--monitor-index needs a value")?
                        .parse()
                        .map_err(|_| "invalid --monitor-index".to_string())?,
                )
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
        performance_mode,
        pause_during_fullscreen,
        smart_performance,
        cache_dir,
        monitor_index,
    })
}

fn parse_performance_mode(value: &str) -> Result<PerformanceMode, String> {
    match value {
        "batterySaver" | "battery_saver" => Ok(PerformanceMode::BatterySaver),
        "balanced" => Ok(PerformanceMode::Balanced),
        "performance" => Ok(PerformanceMode::Performance),
        other => Err(format!("invalid performance mode: {other}")),
    }
}

fn parse_flag(value: &str) -> Result<bool, String> {
    match value {
        "1" | "true" => Ok(true),
        "0" | "false" => Ok(false),
        other => Err(format!("invalid flag value: {other}")),
    }
}

fn main() {
    // Must run before any window or monitor query: the desktop uses physical
    // pixels and a DPI-unaware host would be scaled against them.
    #[cfg(windows)]
    windows::init_process();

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
    let media = open_media(&options.wallpaper, options.fps)?;
    let clock = clock::FrameClock::new(options.fps);
    let policy = performance::Policy {
        mode: options.performance_mode,
        fps: options.fps,
        pause_during_fullscreen: options.pause_during_fullscreen,
        smart_performance: options.smart_performance,
    };

    #[cfg(windows)]
    {
        use performance::Decision;

        let mut media = media;
        let mut clock = clock;
        let mut policy = policy;
        let mut surface = windows::DesktopSurface::attach(options.monitor_index)?;
        eprintln!(
            "host: desktop attached ({} window(s)), mode {:?}, fps {}, pause-fullscreen {}, smart {}",
            surface.monitor_count(),
            policy.mode,
            policy.fps,
            policy.pause_during_fullscreen,
            policy.smart_performance
        );
        protocol::emit(&HostEvent::Ready {
            pid: std::process::id(),
        });

        let mut paused = false;
        let mut decision = Decision {
            render: true,
            pause_reason: None,
            fps_cap: policy.fps,
            static_fallback: false,
        };
        let mut sampler = metrics::Sampler::new();
        let mut next_maintenance = std::time::Instant::now();
        let mut fallback_active = false;
        let mut want_fallback = false;
        // When the next frame is due. Waiting for it happens in short,
        // message-pumping slices instead of one long sleep, so the shell
        // (the windows are its children) and the control pipe stay served.
        let mut next_frame_at = std::time::Instant::now();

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
                    HostCommand::SetFps { fps } => {
                        let fps = fps.clamp(1, 240);
                        clock.set_fps(fps);
                        policy.fps = fps;
                    }
                    HostCommand::UpdatePolicy {
                        mode,
                        fps,
                        pause_during_fullscreen,
                        smart_performance,
                    } => {
                        policy = performance::Policy {
                            mode,
                            fps,
                            pause_during_fullscreen,
                            smart_performance,
                        };
                        clock.set_fps(fps.clamp(1, 240));
                    }
                    // Audio arrives with video playback.
                    HostCommand::SetVolume { .. } | HostCommand::SetMuted { .. } => {}
                }
            }

            // Once-per-second maintenance: measure, decide, transition. This
            // is the only place that talks to the system, so the render loop
            // stays event-driven and cheap.
            let now = std::time::Instant::now();
            if now >= next_maintenance {
                next_maintenance = now + Duration::from_secs(1);
                surface.maintain();
                sampler.sample();
                let power = power::query();
                let fullscreen = metrics::fullscreen();
                let input = performance::PerformanceInput {
                    mode: policy.mode,
                    fullscreen,
                    on_ac: power.on_ac,
                    battery_saver: power.battery_saver,
                    system_cpu_percent: sampler.system_cpu(),
                    own_cpu_percent: sampler.own_cpu(),
                };
                let next = performance::decide(&input, &policy);

                if next.render != decision.render || next.fps_cap != decision.fps_cap {
                    eprintln!(
                        "host: policy -> render {}, fps {}, reason {:?}, fullscreen {}, on-ac {}, battery-saver {}",
                        next.render,
                        next.fps_cap,
                        next.pause_reason,
                        input.fullscreen,
                        input.on_ac,
                        input.battery_saver
                    );
                }
                if next.static_fallback && !fallback_active {
                    want_fallback = true;
                }
                if !next.static_fallback {
                    // Conditions cleared before a fallback frame was cached:
                    // cancel the pending swap.
                    want_fallback = false;
                }
                if !next.static_fallback && fallback_active {
                    // The live window still covers the desktop; just show it
                    // again. No wallpaper swap, no flicker.
                    surface.set_visible(true);
                    fallback_active = false;
                }
                if next.fps_cap != decision.fps_cap {
                    clock.set_fps(next.fps_cap);
                }
                decision = next;

                protocol::emit(&HostEvent::Status {
                    status: protocol::HostStatus {
                        paused: paused || !decision.render,
                        pause_reason: if paused {
                            Some("manual".into())
                        } else {
                            decision
                                .pause_reason
                                .map(|reason| reason.as_str().to_string())
                        },
                        fullscreen,
                        fallback_active,
                        fps_cap: decision.fps_cap,
                        cpu_percent: sampler.own_cpu(),
                        memory_mb: sampler.memory_mb(),
                        monitor_count: surface.monitor_count() as u32,
                    },
                });
            }

            // While fallback is being entered we still need one frame to
            // cache, so do not skip decoding in that case.
            if paused || (!decision.render && !want_fallback) {
                surface.wait(Duration::from_millis(50));
                continue;
            }

            // Not time for the next frame yet.
            let now = std::time::Instant::now();
            if now < next_frame_at {
                surface.wait((next_frame_at - now).min(Duration::from_millis(50)));
                continue;
            }

            // Pace from the start of each iteration so the work of decoding
            // never adds to the delay: the loop stays in real time.
            let frame_started = std::time::Instant::now();

            match &mut media {
                Media::Gif(player) => match player.next_frame()? {
                    Some(frame) => {
                        if want_fallback {
                            enter_static_fallback(
                                &options,
                                &mut surface,
                                frame.rgba,
                                PixelOrder::Rgba,
                                frame.width,
                                frame.height,
                            )?;
                            want_fallback = false;
                            fallback_active = true;
                            continue;
                        }
                        surface.present(frame.rgba, frame.width, frame.height, PixelOrder::Rgba)?;
                        // The GIF's own delay paces the animation; the FPS
                        // setting caps it so slow GIFs keep their timing.
                        next_frame_at = frame_started + frame.delay.max(clock.interval());
                    }
                    None => return Ok(()),
                },
                Media::Video(player) => match player.next_frame()? {
                    Some(frame) => {
                        if want_fallback {
                            enter_static_fallback(
                                &options,
                                &mut surface,
                                frame.bgra,
                                PixelOrder::Bgra,
                                frame.width,
                                frame.height,
                            )?;
                            want_fallback = false;
                            fallback_active = true;
                            continue;
                        }
                        // FPS is a cap: decode in real time, present only
                        // when the clock is due, so high-fps video never
                        // outruns the user's setting.
                        if clock.wait_time(std::time::Instant::now()).is_zero() {
                            surface.present(
                                frame.bgra,
                                frame.width,
                                frame.height,
                                PixelOrder::Bgra,
                            )?;
                        }
                        next_frame_at = frame_started + frame.delay;
                    }
                    None => return Ok(()),
                },
            }
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (media, clock, policy, commands, options.monitor_index);
        Err("wallpaper hosting is only supported on Windows".into())
    }
}

/// Swap to a cached still frame: write it once, ask the shell to draw it,
/// then hide the live window (order matters to minimize flicker).
#[cfg(windows)]
fn enter_static_fallback(
    options: &Options,
    surface: &mut windows::DesktopSurface,
    pixels: &[u8],
    order: PixelOrder,
    width: u32,
    height: u32,
) -> Result<(), String> {
    let cache_file = fallback_cache_path(options);
    if !cache_file.is_file() {
        if let Some(parent) = cache_file.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create the fallback cache directory: {e}"))?;
        }
        // The PNG encoder wants R, G, B, A; video frames arrive as B, G, R, X.
        let converted;
        let rgba: &[u8] = match order {
            PixelOrder::Rgba => pixels,
            PixelOrder::Bgra => {
                converted = pixels::bgra_to_rgba(pixels);
                &converted
            }
        };
        image::save_buffer(
            &cache_file,
            rgba,
            width,
            height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| format!("cannot cache the fallback frame: {e}"))?;
    }
    wispwall_core::wallpaper::apply_static(&cache_file).map_err(|e| e.to_string())?;
    surface.set_visible(false);
    Ok(())
}

/// One cache file per wallpaper path (FNV-1a), so a frame is extracted at
/// most once per wallpaper.
#[cfg(windows)]
fn fallback_cache_path(options: &Options) -> PathBuf {
    let cache_dir = options
        .cache_dir
        .clone()
        .unwrap_or_else(|| std::env::temp_dir().join("wispwall-cache"));
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in options.wallpaper.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    cache_dir.join(format!("fallback-{hash:016x}.png"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_wallpaper(tag: &str) -> PathBuf {
        let file =
            std::env::temp_dir().join(format!("wispwall-opt-{tag}-{}.gif", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        file
    }

    #[test]
    fn parses_wallpaper_and_fps() {
        let file = temp_wallpaper("basic");
        let options = parse_options(
            ["--wallpaper", file.to_str().unwrap(), "--fps", "60"]
                .into_iter()
                .map(String::from),
        )
        .unwrap();
        assert_eq!(options.fps, 60);
        assert_eq!(options.performance_mode, PerformanceMode::Balanced);

        assert!(parse_options(["--fps", "60"].into_iter().map(String::from)).is_err());
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn parses_phase3_options() {
        let file = temp_wallpaper("policy");
        let options = parse_options(
            [
                "--wallpaper",
                file.to_str().unwrap(),
                "--performance-mode",
                "batterySaver",
                "--pause-fullscreen",
                "0",
                "--smart-performance",
                "false",
                "--cache-dir",
                "/tmp/cache",
            ]
            .into_iter()
            .map(String::from),
        )
        .unwrap();
        assert_eq!(options.performance_mode, PerformanceMode::BatterySaver);
        assert!(!options.pause_during_fullscreen);
        assert!(!options.smart_performance);
        assert_eq!(options.cache_dir, Some(PathBuf::from("/tmp/cache")));

        assert!(parse_options(
            [
                "--wallpaper",
                file.to_str().unwrap(),
                "--performance-mode",
                "turbo"
            ]
            .into_iter()
            .map(String::from)
        )
        .is_err());
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn rejects_unknown_arguments() {
        assert!(parse_options(["--explode"].into_iter().map(String::from)).is_err());
    }

    #[test]
    fn clamps_fps() {
        let file = temp_wallpaper("clamp");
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
