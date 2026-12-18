//! The performance policy: decides, from the current system state, whether a
//! live wallpaper should render, at what FPS, and whether a static frame
//! should stand in for it.
//!
//! This module is deliberately pure so every rule is unit-tested without
//! Windows. The host feeds it real measurements once per second.

use wispwall_core::settings::PerformanceMode;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PerformanceInput {
    pub mode: PerformanceMode,
    /// A fullscreen app or game is in the foreground.
    pub fullscreen: bool,
    /// The machine is running on wall power.
    pub on_ac: bool,
    /// Windows' own battery saver is active.
    pub battery_saver: bool,
    /// Whole-system CPU usage, percent.
    pub system_cpu_percent: f32,
    /// CPU usage of the wallpaper host itself, percent of one core.
    pub own_cpu_percent: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseReason {
    Fullscreen,
    LowPower,
}

impl PauseReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fullscreen => "fullscreen",
            Self::LowPower => "lowPower",
        }
    }
}

/// User-configured policy knobs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    pub mode: PerformanceMode,
    pub fps: u32,
    pub pause_during_fullscreen: bool,
    pub smart_performance: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decision {
    /// Whether the media loop should keep decoding/drawing.
    pub render: bool,
    pub pause_reason: Option<PauseReason>,
    pub fps_cap: u32,
    /// Show a cached still frame instead of the live wallpaper.
    pub static_fallback: bool,
}

/// FPS cap floor when the system is under heavy load.
const LOADED_FPS_CAP: u32 = 15;
/// FPS cap in battery saver while plugged in.
const BATTERY_SAVER_FPS_CAP: u32 = 24;
/// System CPU at or above this counts as heavy load.
const SYSTEM_LOAD_THRESHOLD: f32 = 85.0;
/// Host CPU at or above this counts as heavy load (percent of one core).
const HOST_LOAD_THRESHOLD: f32 = 60.0;

pub fn decide(input: &PerformanceInput, policy: &Policy) -> Decision {
    // Fullscreen apps always win in saver/balanced modes; in Performance
    // mode only when the user asked for it.
    if input.fullscreen
        && (input.mode != PerformanceMode::Performance || policy.pause_during_fullscreen)
    {
        return Decision {
            render: false,
            pause_reason: Some(PauseReason::Fullscreen),
            fps_cap: policy.fps,
            static_fallback: true,
        };
    }

    // Battery saver: stop live rendering when unplugged or when Windows is
    // conserving power, and fall back to a still frame.
    if input.mode == PerformanceMode::BatterySaver && (!input.on_ac || input.battery_saver) {
        return Decision {
            render: false,
            pause_reason: Some(PauseReason::LowPower),
            fps_cap: policy.fps.min(BATTERY_SAVER_FPS_CAP),
            static_fallback: true,
        };
    }

    let mut fps_cap = policy.fps;
    if input.mode == PerformanceMode::BatterySaver {
        fps_cap = fps_cap.min(BATTERY_SAVER_FPS_CAP);
    }

    // Adaptive FPS: when the machine (or the host itself) is busy, back off.
    if policy.smart_performance
        && (input.system_cpu_percent >= SYSTEM_LOAD_THRESHOLD
            || input.own_cpu_percent >= HOST_LOAD_THRESHOLD)
    {
        fps_cap = fps_cap.min(LOADED_FPS_CAP);
    }

    Decision {
        render: true,
        pause_reason: None,
        fps_cap,
        static_fallback: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(mode: PerformanceMode) -> Policy {
        Policy {
            mode,
            fps: 60,
            pause_during_fullscreen: true,
            smart_performance: true,
        }
    }

    fn input(mode: PerformanceMode) -> PerformanceInput {
        PerformanceInput {
            mode,
            fullscreen: false,
            on_ac: true,
            battery_saver: false,
            system_cpu_percent: 10.0,
            own_cpu_percent: 5.0,
        }
    }

    #[test]
    fn normal_conditions_render_at_the_configured_fps() {
        let decision = decide(
            &input(PerformanceMode::Balanced),
            &policy(PerformanceMode::Balanced),
        );
        assert!(decision.render);
        assert_eq!(decision.pause_reason, None);
        assert_eq!(decision.fps_cap, 60);
        assert!(!decision.static_fallback);
    }

    #[test]
    fn fullscreen_pauses_in_balanced_and_falls_back() {
        let mut state = input(PerformanceMode::Balanced);
        state.fullscreen = true;
        let decision = decide(&state, &policy(PerformanceMode::Balanced));
        assert!(!decision.render);
        assert_eq!(decision.pause_reason, Some(PauseReason::Fullscreen));
        assert!(decision.static_fallback);
    }

    #[test]
    fn performance_mode_keeps_rendering_fullscreen_unless_asked() {
        let mut state = input(PerformanceMode::Performance);
        state.fullscreen = true;
        let mut policy = policy(PerformanceMode::Performance);
        policy.pause_during_fullscreen = false;
        let decision = decide(&state, &policy);
        assert!(decision.render);

        policy.pause_during_fullscreen = true;
        let decision = decide(&state, &policy);
        assert!(!decision.render);
    }

    #[test]
    fn battery_saver_pauses_on_battery_with_fallback() {
        let mut state = input(PerformanceMode::BatterySaver);
        state.on_ac = false;
        let decision = decide(&state, &policy(PerformanceMode::BatterySaver));
        assert!(!decision.render);
        assert_eq!(decision.pause_reason, Some(PauseReason::LowPower));
        assert!(decision.static_fallback);
    }

    #[test]
    fn battery_saver_honors_windows_battery_saver_on_ac() {
        let mut state = input(PerformanceMode::BatterySaver);
        state.battery_saver = true;
        let decision = decide(&state, &policy(PerformanceMode::BatterySaver));
        assert!(!decision.render);
        assert!(decision.static_fallback);
    }

    #[test]
    fn battery_saver_on_ac_caps_fps_instead_of_pausing() {
        let decision = decide(
            &input(PerformanceMode::BatterySaver),
            &policy(PerformanceMode::BatterySaver),
        );
        assert!(decision.render);
        assert_eq!(decision.fps_cap, 24);
    }

    #[test]
    fn high_system_load_reduces_fps_when_smart() {
        let mut state = input(PerformanceMode::Balanced);
        state.system_cpu_percent = 90.0;
        assert_eq!(
            decide(&state, &policy(PerformanceMode::Balanced)).fps_cap,
            15
        );

        let mut lenient = policy(PerformanceMode::Balanced);
        lenient.smart_performance = false;
        assert_eq!(decide(&state, &lenient).fps_cap, 60);
    }

    #[test]
    fn busy_host_reduces_fps_when_smart() {
        let mut state = input(PerformanceMode::Balanced);
        state.own_cpu_percent = 70.0;
        assert_eq!(
            decide(&state, &policy(PerformanceMode::Balanced)).fps_cap,
            15
        );
    }

    #[test]
    fn fullscreen_takes_priority_over_battery_saver_rules() {
        let mut state = input(PerformanceMode::BatterySaver);
        state.fullscreen = true;
        state.on_ac = true;
        let decision = decide(&state, &policy(PerformanceMode::BatterySaver));
        assert_eq!(decision.pause_reason, Some(PauseReason::Fullscreen));
    }
}
