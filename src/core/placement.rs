//! Pet centers in desktop coordinates. An odd side leaves the extra pixel
//! to the right and below the center on all three hosts.
use crate::{
    config::{Preferences, Profile},
    platform::OverlayRect,
};

/// The cleared square is the latch. No pointer samples are retained.
#[derive(Default)]
pub struct HoverClear(Option<OverlayRect>);

impl HoverClear {
    pub fn enabled(prefs: &Preferences, reduced_motion: bool) -> bool {
        prefs.clear_on_hover && (reduced_motion || !prefs.primary.dodge)
    }

    pub fn reset(&mut self) {
        self.0 = None;
    }

    /// Pass None on pointer loss, interaction, or when clearing is disabled.
    /// The entry rectangle is half-open, just like the painted pixels.
    pub fn update(
        &mut self,
        square: OverlayRect,
        work: OverlayRect,
        scale: f64,
        pointer: Option<(i32, i32)>,
    ) -> bool {
        let margin = if self.0 == Some(square) {
            i64::from((8. * scale).round_ties_even().max(1.) as i32)
        } else {
            0
        };
        let inside = |value: i32, origin: i32, size: i32, start: i32, length: i32| {
            let value = i64::from(value);
            let origin = i64::from(origin);
            let start = i64::from(start);
            (start..start + i64::from(length)).contains(&value)
                && (origin - margin..origin + i64::from(size) + margin).contains(&value)
        };
        let clear = pointer.is_some_and(|(x, y)| {
            inside(x, square.x, square.width, work.x, work.width)
                && inside(y, square.y, square.height, work.y, work.height)
        });
        self.0 = clear.then_some(square);
        clear
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Home {
    pub x: i32,
    pub y: i32,
    pub min_x: i32,
    pub max_x: i32,
    pub side: i32,
}

impl Home {
    /// Offset the saved center in logical pixels, independently of animation.
    /// A completely blocked step must leave a dock preset intact.
    pub fn offset(
        area: OverlayRect,
        scale: f64,
        profile: &Profile,
        dx: i32,
        dy: i32,
    ) -> Option<(i32, i32)> {
        let home = Self::new(area, scale, profile);
        let pixels = |delta: i32| {
            let distance = (f64::from(delta).abs() * scale).round_ties_even() as i32;
            delta.signum() * distance.max(1)
        };
        let half = home.side / 2;
        let x = home
            .x
            .saturating_add(pixels(dx))
            .clamp(home.min_x, home.max_x);
        let y = home.y.saturating_add(pixels(dy)).clamp(
            area.y.saturating_add(half),
            area.y.saturating_add(area.height.max(1) - home.side + half),
        );
        ((x, y) != (home.x, home.y)).then_some((x, y))
    }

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
    fn clear_hover_rechecks_entry_after_geometry_change_loss_and_visibility_reset() {
        let square = OverlayRect {
            x: -60,
            y: 10,
            width: 41,
            height: 41,
        };
        let work = OverlayRect {
            x: -100,
            y: 5,
            width: 100,
            height: 100,
        };
        let mut latch = HoverClear::default();
        let check = |latch: &mut HoverClear, x, y| latch.update(square, work, 1.25, Some((x, y)));
        assert!(!check(&mut latch, -19, 10));
        assert!(check(&mut latch, -20, 50));
        assert!(check(&mut latch, -10, 60));
        assert!(!check(&mut latch, -9, 60));
        assert!(!check(&mut latch, -19, 10));
        assert!(check(&mut latch, -60, 10));
        assert!(!check(&mut latch, -60, 4)); // other monitor, inside the margin
        assert!(check(&mut latch, -60, 10));
        assert!(!latch.update(square, work, 1.25, None));
        assert!(!check(&mut latch, -61, 10));
        assert!(check(&mut latch, -60, 10));
        assert!(!latch.update(
            OverlayRect { x: -59, ..square },
            work,
            1.25,
            Some((-60, 10))
        ));
        assert!(check(&mut latch, -60, 10));
        latch.reset();
        assert!(!check(&mut latch, -61, 10));
    }

    #[test]
    fn home_steps_scale_once_and_clamp_odd_sides_to_small_work_areas() {
        let mut p = Profile::default();
        p.set_size(113);
        let area = OverlayRect {
            x: -1000,
            y: -800,
            width: 800,
            height: 650,
        };
        for (scale, step, fine) in [
            (0.75, 6, 1),
            (1., 8, 1),
            (1.25, 10, 1),
            (1.5, 12, 2),
            (2., 16, 2),
        ] {
            let home = Home::new(area, scale, &p);
            assert_eq!(
                Home::offset(area, scale, &p, -8, 0),
                Some((home.x - step, home.y))
            );
            assert_eq!(
                Home::offset(area, scale, &p, 0, -1),
                Some((home.x, home.y - fine))
            );
        }
        let tiny = OverlayRect {
            width: 5,
            height: 5,
            ..area
        };
        assert_eq!(Home::offset(tiny, 1., &p, 8, 0), None);
        assert_eq!(Home::offset(tiny, 1., &p, 0, -8), None);
        let odd = OverlayRect {
            width: 115,
            height: 119,
            ..area
        };
        assert_eq!(Home::offset(odd, 1., &p, 8, 8), Some((-942, -738)));
    }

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
