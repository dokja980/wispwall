//! Power state: wall power, battery, and Windows' battery saver.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerState {
    /// Running on wall power (or on a desktop with no battery).
    pub on_ac: bool,
    /// Windows' battery saver is active.
    pub battery_saver: bool,
}

impl Default for PowerState {
    fn default() -> Self {
        Self {
            on_ac: true,
            battery_saver: false,
        }
    }
}

#[cfg(windows)]
pub fn query() -> PowerState {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    unsafe {
        let mut status: SYSTEM_POWER_STATUS = std::mem::zeroed();
        if GetSystemPowerStatus(&mut status) == 0 {
            return PowerState::default();
        }
        PowerState {
            // ACLineStatus: 0 offline, 1 online, 255 unknown.
            on_ac: status.ACLineStatus != 0,
            // SystemStatusFlag: 1 while Windows battery saver is on.
            battery_saver: status.SystemStatusFlag == 1,
        }
    }
}

#[cfg(not(windows))]
pub fn query() -> PowerState {
    PowerState::default()
}
