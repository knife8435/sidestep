//! Read power on startup and Windows power broadcasts only. The pet and
//! Settings preview share a timer and use wall time for motion and frame IDs.
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

fn on_battery(status: &SYSTEM_POWER_STATUS) -> bool {
    // ACLineStatus 255 is unknown. BatteryFlag 128 means no system battery.
    status.ACLineStatus == 0 && status.BatteryFlag != 128
}

pub fn unplugged() -> bool {
    if cfg!(test) {
        return false;
    }
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) != 0 && on_battery(&status) }
}

pub use sidestep_core::cadence::interval;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_dc_power_enables_saving() {
        for (line, flag, expected) in [
            (0, 1, true),
            (0, 4, true),
            (0, 128, false),
            (255, 1, false),
            (1, 8, false),
        ] {
            let status = SYSTEM_POWER_STATUS {
                ACLineStatus: line,
                BatteryFlag: flag,
                ..Default::default()
            };
            assert_eq!(on_battery(&status), expected);
        }
    }
}
