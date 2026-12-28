//! Pet centers in desktop coordinates. An odd side leaves the extra pixel
//! to the right and below the center on all three hosts.
use crate::{config::Profile, platform::OverlayRect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Home {
    pub x: i32,
    pub y: i32,
    pub min_x: i32,
    pub max_x: i32,
    pub side: i32,
}

impl Home {
    pub fn new(area: OverlayRect, scale: f64, profile: &Profile) -> Self {
        let w = area.width.max(1);
        let h = area.height.max(1);
        let side =
            ((f64::from(profile.size()) * scale).round_ties_even() as i32).clamp(1, w.min(h));
        let half = side / 2;
        let inset = (24. * scale).round_ties_even() as i32;
        let bottom = (8. * scale).round_ties_even() as i32;
        // Clamp in monitor-local coordinates before adding a possibly
        // negative origin. A small display may have no room for an inset.
        let x = match profile.dock {
            0 => half.saturating_add(inset),
            1 => w / 2,
            2 => (w - side + half).saturating_sub(inset),
            _ => (f64::from(w) * profile.custom_x).round_ties_even() as i32,
        };
        let y = if profile.dock == 3 {
            (f64::from(h) * profile.custom_y).round_ties_even() as i32
        } else {
            (h - side + half).saturating_sub(bottom)
        };
        Self {
            x: area.x.saturating_add(x.clamp(half, w - side + half)),
            y: area.y.saturating_add(y.clamp(half, h - side + half)),
            min_x: area.x.saturating_add(half),
            max_x: area.x.saturating_add(w - side + half),
            side,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_docks_survive_monitor_changes_at_coordinate_limits() {
        let mut seed = 0x5dd1_17ab_u32;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let mut profile = Profile::default();
        for i in 0..20_000 {
            let scale = f64::from(72 + next() % 505) / 96.;
            profile.dock = i % 4;
            profile.custom_x = f64::from(next()) / f64::from(u32::MAX);
            profile.custom_y = f64::from(next()) / f64::from(u32::MAX);
            profile.set_size((56 + next() % 225) as i32);
            let width = (1 + next() % 8192) as i32;
            let height = (1 + next() % 8192) as i32;
            let mut origin = |length| match next() % 3 {
                0 => i32::MIN,
                1 => i32::MAX - length,
                _ => (next() % 100_000) as i32 - 50_000,
            };
            let area = OverlayRect {
                x: origin(width),
                y: origin(height),
                width,
                height,
            };
            let home = Home::new(area, scale, &profile);
            let left = home.x - home.side / 2;
            let top = home.y - home.side / 2;
            assert!((home.min_x..=home.max_x).contains(&home.x));
            assert!(left >= area.x && left + home.side <= area.x + width);
            assert!(top >= area.y && top + home.side <= area.y + height);
            if profile.dock == 3 {
                profile.custom_x = f64::from(home.x - area.x) / f64::from(width);
                profile.custom_y = f64::from(home.y - area.y) / f64::from(height);
                assert_eq!(home, Home::new(area, scale, &profile));
            }
        }
    }

    #[test]
    fn all_docks_and_saved_centers_use_the_hosts_work_area() {
        let mut p = Profile::default();
        p.custom_x = 0.25;
        p.custom_y = 0.25;
        for (dock, x, y) in [(0, 80, 976), (1, 960, 976), (2, 1840, 976), (3, 480, 260)] {
            p.dock = dock;
            for offset in [0, -1920] {
                let area = OverlayRect {
                    x: offset,
                    y: -1040,
                    width: 1920,
                    height: 1040,
                };
                let home = Home::new(area, 1., &p);
                assert_eq!((home.x, home.y), (x + offset, y - 1040));
                assert_eq!((home.min_x, home.max_x), (offset + 56, offset + 1864));
            }
        }
    }
}
