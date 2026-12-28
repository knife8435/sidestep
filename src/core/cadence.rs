//! Timer policy and animation frame timing in milliseconds.

/// Wake often enough for fluid motion and reduce background wakes on battery.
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

/// Cumulative frame durations for looping a nonempty clip against wall time.
#[derive(Clone, Default)]
pub struct FrameCadence {
    ends: Vec<u64>,
}

impl FrameCadence {
    pub fn push(&mut self, delay_ms: i32) {
        let end = self.ends.last().copied().unwrap_or(0) + delay_ms.clamp(33, 2000) as u64;
        self.ends.push(end);
    }

    pub fn boundaries(&self) -> &[u64] {
        &self.ends
    }

    pub fn index_at(&self, elapsed_ms: u64) -> Option<usize> {
        let t = elapsed_ms % self.ends.last()?;
        Some(self.ends.partition_point(|&end| end <= t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn power_changes_throttle_wakeups_without_resetting_the_animation_clock() {
        let mut clip = FrameCadence::default();
        for delay in [50, 70, 80] {
            clip.push(delay);
        }
        let mut now = 0;
        // AC idle, battery idle and walking, manual drag, AC restore,
        // reduced-motion rest, then idle with the overlay hidden.
        for (saving, moving, visible, drag, expected_time, frame) in [
            (false, false, true, false, 25, 0),
            (true, false, true, false, 85, 1),
            (true, true, true, false, 118, 1),
            (true, true, true, true, 133, 2),
            (false, true, true, false, 148, 2),
            (true, false, true, false, 208, 0),
            (true, false, false, false, 308, 1),
            (false, false, false, false, 368, 2),
        ] {
            now += u64::from(interval(saving, moving, visible, drag));
            assert_eq!(now, expected_time);
            assert_eq!(clip.index_at(now), Some(frame));
        }
        assert_eq!(clip.index_at(u64::MAX), clip.index_at(u64::MAX % 200));
    }

    #[test]
    fn clips_clamp_durations_and_wrap_at_exact_boundaries() {
        let mut cadence = FrameCadence::default();
        assert_eq!(cadence.index_at(100), None);
        for delay in [-1, 80, 30_000] {
            cadence.push(delay);
        }
        assert_eq!(cadence.boundaries(), [33, 113, 2113]);
        for (elapsed, expected) in [
            (0, 0),
            (32, 0),
            (33, 1),
            (113, 2),
            (2112, 2),
            (2113, 0),
            (2146, 1),
        ] {
            assert_eq!(cadence.index_at(elapsed), Some(expected));
        }
    }
}
