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

pub fn interval(saving: bool, moving: bool, visible: bool, dragging: bool) -> u32 {
    if dragging {
        return 15;
    }
    match (saving, moving, visible) {
        (true, true, _) => 33,
        (true, false, true) => 60,
        (true, false, false) => 100,
        (false, true, _) => 15,
        (false, false, true) => 25,
        (false, false, false) => 60,
    }
}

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

    #[test]
    fn reduce_wakeups_but_keep_drag_responsive() {
        for (moving, visible, normal, saver) in [
            (true, true, 15, 33),
            (false, true, 25, 60),
            (false, false, 60, 100),
        ] {
            assert_eq!(interval(false, moving, visible, false), normal);
            assert_eq!(interval(true, moving, visible, false), saver);
            assert_eq!(interval(true, moving, visible, true), 15);
        }
    }
}
