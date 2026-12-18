//! Windows system measurements for the performance policy: CPU usage (system
//! and this process), process memory, fullscreen detection and monitor count.
//!
//! Everything here is cheap: the sampler only runs once per second from the
//! host's maintenance tick, and fullscreen detection is one shell query.

use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{FILETIME, RECT};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, GetSystemTimes};
use windows_sys::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUERY_USER_NOTIFICATION_STATE, QUNS_BUSY, QUNS_PRESENTATION_MODE,
    QUNS_RUNNING_D3D_FULL_SCREEN,
};

fn filetime_to_u64(time: &FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

/// Samples CPU counters; call [`Sampler::sample`] at most once per second so
/// the deltas stay meaningful and the cost stays negligible.
#[derive(Default)]
pub struct Sampler {
    last_system: Option<(u64, u64, u64)>, // idle, kernel, user
    last_own: Option<(u64, u64)>,         // kernel, user
    last_at: Option<std::time::Instant>,
    system_cpu: f32,
    own_cpu: f32,
}

impl Sampler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sample(&mut self) {
        unsafe {
            // Whole-system CPU from GetSystemTimes deltas.
            let mut idle: FILETIME = std::mem::zeroed();
            let mut kernel: FILETIME = std::mem::zeroed();
            let mut user: FILETIME = std::mem::zeroed();
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
                let (idle, kernel, user) = (
                    filetime_to_u64(&idle),
                    filetime_to_u64(&kernel),
                    filetime_to_u64(&user),
                );
                if let Some((previous_idle, previous_kernel, previous_user)) = self.last_system {
                    let idle_delta = idle.saturating_sub(previous_idle);
                    let kernel_delta = kernel.saturating_sub(previous_kernel);
                    let user_delta = user.saturating_sub(previous_user);
                    let total = kernel_delta + user_delta;
                    if total > 0 {
                        self.system_cpu =
                            ((total.saturating_sub(idle_delta)) as f32 / total as f32) * 100.0;
                    }
                }
                self.last_system = Some((idle, kernel, user));
            }

            // This process's CPU share, from its own times and wall time.
            let process = GetCurrentProcess();
            let mut created: FILETIME = std::mem::zeroed();
            let mut exited: FILETIME = std::mem::zeroed();
            let mut kernel: FILETIME = std::mem::zeroed();
            let mut user: FILETIME = std::mem::zeroed();
            if GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) != 0 {
                let (kernel, user) = (filetime_to_u64(&kernel), filetime_to_u64(&user));
                let now = std::time::Instant::now();
                if let (Some((previous_kernel, previous_user)), Some(previous_at)) =
                    (self.last_own, self.last_at)
                {
                    let elapsed = now.duration_since(previous_at).as_secs_f64();
                    if elapsed > 0.0 {
                        // 100 ns units -> seconds.
                        let used =
                            ((kernel - previous_kernel) + (user - previous_user)) as f64 / 1e7;
                        self.own_cpu = (used / elapsed * 100.0) as f32;
                    }
                }
                self.last_own = Some((kernel, user));
                self.last_at = Some(now);
            }
        }
    }

    pub fn system_cpu(&self) -> f32 {
        self.system_cpu
    }

    pub fn own_cpu(&self) -> f32 {
        self.own_cpu
    }

    pub fn memory_mb(&self) -> f32 {
        unsafe {
            let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            if GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) != 0 {
                counters.WorkingSetSize as f32 / (1024.0 * 1024.0)
            } else {
                0.0
            }
        }
    }
}

/// A fullscreen app or game is in the foreground.
pub fn fullscreen() -> bool {
    unsafe {
        let mut state: QUERY_USER_NOTIFICATION_STATE = 0;
        if SHQueryUserNotificationState(&mut state) < 0 {
            return false;
        }
        matches!(
            state,
            QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
        )
    }
}

static MONITOR_COUNT: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn count_monitor(
    _monitor: HMONITOR,
    _dc: HDC,
    _rect: *mut RECT,
    _data: isize,
) -> i32 {
    MONITOR_COUNT.fetch_add(1, Ordering::Relaxed);
    1 // continue enumeration
}

pub fn monitor_count() -> u32 {
    MONITOR_COUNT.store(0, Ordering::Relaxed);
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(count_monitor),
            0,
        );
    }
    MONITOR_COUNT.load(Ordering::Relaxed).max(1)
}
