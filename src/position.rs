//! Map logical profile settings to a single monitor's physical work area.
//! Centers account for odd sprite sides as well as negative screen origins.
use crate::{config::Profile, motion::Motion};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::*,
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::*,
    },
};

#[derive(Debug, Clone)]
pub struct Monitor {
    pub name: String,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub scale: f64,
}
impl Monitor {
    fn read(handle: HMONITOR) -> Option<Self> {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(handle, &mut info.monitorInfo) } == 0 {
            return None;
        }
        let mut r = info.monitorInfo.rcWork;
        if r.right <= r.left || r.bottom <= r.top {
            r = info.monitorInfo.rcMonitor;
        }
        if r.right <= r.left || r.bottom <= r.top {
            return None;
        }
        let (mut dx, mut dy) = (0, 0);
        let scale = if unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) } == 0
            && (72..=576).contains(&dx)
        {
            dx as f64 / 96.
        } else {
            1.
        };
        let n = info
            .szDevice
            .iter()
            .position(|&v| v == 0)
            .unwrap_or(info.szDevice.len());
        Some(Self {
            name: String::from_utf16_lossy(&info.szDevice[..n]),
            left: r.left,
            right: r.right,
            top: r.top,
            bottom: r.bottom,
            scale,
        })
    }
    pub fn at(point: POINT) -> Self {
        if let Some(m) = Self::read(unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) }) {
            return m;
        }
        Self {
            name: String::new(),
            left: 0,
            top: 0,
            right: unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1),
            bottom: unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1),
            scale: 1.,
        }
    }
    pub fn selected(name: &str) -> Self {
        if !name.is_empty() {
            unsafe extern "system" fn visit(
                h: HMONITOR,
                _: HDC,
                _: *mut RECT,
                param: isize,
            ) -> i32 {
                // EnumDisplayMonitors calls this synchronously on the caller's stack.
                let list = &mut *(param as *mut Vec<Monitor>);
                if let Some(item) = Monitor::read(h) {
                    list.push(item);
                }
                1
            }
            let mut all = Vec::<Monitor>::new();
            unsafe {
                EnumDisplayMonitors(null_mut(), null(), Some(visit), &mut all as *mut _ as isize);
            }
            if let Some(m) = all.into_iter().find(|m| m.name == name) {
                return m;
            }
        }
        Self::at(POINT::default())
    }
    pub fn decode(&self, logical: i32) -> i32 {
        ((logical.max(120) as f64 * self.scale).ceil() as i32).min(384)
    }
    pub fn side(&self, logical: i32) -> i32 {
        ((logical as f64 * self.scale).round_ties_even() as i32)
            .clamp(1, (self.right - self.left).min(self.bottom - self.top))
    }
    pub fn center(&self, point: POINT, side: i32) -> POINT {
        let half = side / 2;
        POINT {
            x: point.x.clamp(self.left + half, self.right - side + half),
            y: point.y.clamp(self.top + half, self.bottom - side + half),
        }
    }
    /// Overlay origin and pointer direction for a caption near a pet.
    pub fn caption(&self, pet: POINT, side: i32, width: i32, height: i32) -> (POINT, bool) {
        let w = width.min(self.right - self.left);
        let h = height.min(self.bottom - self.top);
        let x = (pet.x + (side - w) / 2)
            .min(self.right - w - 2)
            .max(self.left + 2)
            .min(self.right - w);
        let above = pet.y - h - 1;
        let below = above < self.top && self.bottom - pet.y - side > pet.y - self.top;
        let y = if below { pet.y + side + 1 } else { above };
        (
            POINT {
                x,
                y: y.clamp(self.top, self.bottom - h),
            },
            below,
        )
    }
    pub fn save_drop(&self, profile: &mut Profile, at: POINT) {
        profile.screen = self.name.clone();
        profile.dock = 3;
        profile.custom_x =
            ((at.x - self.left) as f64 / (self.right - self.left) as f64).clamp(0., 1.);
        profile.custom_y =
            ((at.y - self.top) as f64 / (self.bottom - self.top) as f64).clamp(0., 1.);
    }
}

pub struct Placement {
    pub area: Monitor,
    pub side: i32,
    pub y: i32,
    pub motion: Motion,
}
impl Placement {
    pub fn new(area: Monitor, p: &Profile) -> Self {
        let side = area.side(p.size());
        let half = side / 2;
        let inset = (24. * area.scale).round_ties_even() as i32;
        let x = match p.dock {
            0 => area.left + half + inset,
            1 => area.left + (area.right - area.left) / 2,
            2 => area.right - side + half - inset,
            _ => {
                area.left + ((area.right - area.left) as f64 * p.custom_x).round_ties_even() as i32
            }
        };
        let y = if p.dock == 3 {
            area.top + ((area.bottom - area.top) as f64 * p.custom_y).round_ties_even() as i32
        } else {
            area.bottom - side + half - (8. * area.scale).round_ties_even() as i32
        };
        let center = area.center(POINT { x, y }, side);
        let mut motion = Motion::default();
        motion.reset(
            center.x as f64,
            (area.left + half) as f64,
            (area.right - side + half) as f64,
        );
        Self {
            area,
            side,
            y: center.y,
            motion,
        }
    }
    pub fn point(&self) -> POINT {
        POINT {
            x: self.motion.x.round_ties_even() as i32,
            y: self.y,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bubble_flips_and_clamps_on_secondary_monitor() {
        let screen = Monitor {
            name: String::new(),
            left: -1600,
            right: -100,
            top: -80,
            bottom: 760,
            scale: 1.0,
        };
        let (at, below) = screen.caption(POINT { x: -1600, y: -77 }, 100, 230, 72);
        assert!(below && at.x == -1598 && at.y == 24);
        let (at, below) = screen.caption(POINT { x: -200, y: 660 }, 100, 230, 72);
        assert!(!below && at.x == -332 && at.y == 587);
        let (at, _) = screen.caption(POINT { x: -200, y: 660 }, 100, 3000, 1800);
        assert_eq!((at.x, at.y), (-1600, -80));
    }
    #[test]
    fn drag_clamp_and_dpi_restore() {
        let mut p = Profile::default();
        for scale in [0.75, 1., 1.25, 1.5, 2., 3.] {
            for (left, top, width, height) in [
                (-1536, -480, 1536, 824),
                (0, 0, 1920, 1040),
                (1920, 0, 117, 83),
            ] {
                let m = Monitor {
                    name: format!("{left}"),
                    left,
                    top,
                    right: left + width,
                    bottom: top + height,
                    scale,
                };
                for size in [56, 57, 112, 193, 279, 280] {
                    p.set_size(size);
                    for dock in 0..=3 {
                        p.dock = dock;
                        for (x, y) in [
                            (left - 5, top + 9),
                            (left + width / 3, top + height / 2),
                            (m.right + 5, m.bottom + 5),
                        ] {
                            if dock == 3 {
                                m.save_drop(&mut p, POINT { x, y });
                            }
                            let position = Placement::new(m.clone(), &p);
                            let c = position.point();
                            let w = position.side;
                            assert!(c.x - w / 2 >= m.left && c.x - w / 2 + w <= m.right);
                            assert!(c.y - w / 2 >= m.top && c.y - w / 2 + w <= m.bottom);
                            if dock == 3 {
                                let expected = m.center(POINT { x, y }, w);
                                assert_eq!((c.x, c.y), (expected.x, expected.y));
                                assert_eq!(p.screen, m.name);
                            }
                        }
                    }
                }
            }
        }
    }
}
