//! Horizontal motion in physical pixels, shared by the pet and Settings preview.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum State {
    #[default]
    Home,
    Dodging,
    Waiting,
    Returning,
}
use State::*;

#[derive(Default)]
pub struct Motion {
    pub x: f64,
    pub direction: i32,
    pub state: State,
    home: f64,
    left: f64,
    right: f64,
    start: f64,
    goal: f64,
    elapsed: f64,
    duration: f64,
    clear: f64,
    hover: f64,
}

// Distance from the pointer to the swept rectangle, with rounded corners.
fn near(px: f64, dy: f64, a: f64, b: f64, w: f64, margin: f64) -> bool {
    let dx = ((a.min(b) - px).max(px - a.max(b)) - w).max(0.);
    dx * dx + dy * dy <= margin * margin
}

impl Motion {
    /// Stop immediately at the saved home position for reduced-motion mode.
    pub fn settle_home(&mut self) {
        self.x = self.home;
        self.hover = 0.;
        self.rest();
    }

    pub fn reset(&mut self, home: f64, min: f64, max: f64) {
        // Retain the last usable placement during a bad geometry sample.
        if !home.is_finite() || !min.is_finite() || !max.is_finite() {
            return;
        }
        (self.left, self.right) = if min > max {
            let midpoint = min.midpoint(max);
            (midpoint, midpoint)
        } else {
            (min, max)
        };
        self.x = home.clamp(self.left, self.right);
        self.home = self.x;
        self.hover = 0.;
        self.rest();
    }
    fn rest(&mut self) {
        self.state = if self.x == self.home { Home } else { Waiting };
        self.direction = 0;
        self.clear = 0.;
    }
    fn begin(&mut self, state: State, goal: f64, duration: f64) {
        self.state = state;
        self.start = self.x;
        self.goal = goal;
        self.direction = if goal > self.x {
            1
        } else if goal < self.x {
            -1
        } else {
            0
        };
        self.duration = duration;
        self.elapsed = 0.;
        self.clear = 0.;
        self.hover = 0.;
    }
    fn escape(&mut self, px: f64, radius: f64, stride: f64, slack: f64) -> bool {
        let offset = self.x - px;
        let mut away = if offset.abs() <= slack {
            if self.right - self.x >= self.x - self.left {
                1.
            } else {
                -1.
            }
        } else {
            offset.signum()
        };
        let (edge, other) = if away > 0. {
            (self.right, self.left)
        } else {
            (self.left, self.right)
        };
        let room = (edge - px) * away;
        if (room < radius + 2. * slack || (edge - self.x).abs() < stride * 0.28)
            && (px - other) * away > room + slack
        {
            away = -away;
        }
        let clearance = radius + (3. * slack).max(0.45 * radius);
        let mut target =
            (self.x + away * stride.max(clearance - offset * away)).clamp(self.left, self.right);
        let mut buffer = stride * 0.30;
        if (self.home - self.x) * away > buffer && (target - self.home).abs() < buffer {
            buffer = buffer.min((self.home - px) * away - radius - 2. * slack);
            if buffer >= 1. {
                target = self.home - away * buffer;
            }
        }
        if (target - px).abs() <= offset.abs() + slack {
            return false;
        }
        self.begin(
            Dodging,
            target,
            (0.19 + 0.11 * (target - self.x).abs() / stride).min(0.46),
        );
        true
    }
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        seconds: f64,
        px: f64,
        y_offset: f64,
        w: f64,
        h: f64,
        margin: f64,
        grace: f64,
        speed: i32,
    ) {
        if seconds <= 0.
            || ![seconds, px, y_offset, w, h, margin, grace]
                .into_iter()
                .all(f64::is_finite)
        {
            return;
        }
        let mut dt = seconds.min(0.1);
        let (w, margin) = (w.max(0.), margin.max(0.));
        let radius = w + margin;
        let slack = (radius * 0.07).clamp(1., 12.);
        let stride = (2.2 * w + 0.85 * margin).max(1.35 * radius).max(1.);
        let dy = (y_offset.abs() - h.max(0.)).max(0.);
        if self.state == Dodging
            && self.direction as f64 * (px - self.x) > slack
            && near(px, dy, self.goal, self.goal, w, margin)
            && !near(px, dy, self.start, self.start, w, margin + slack)
        {
            self.rest();
        }
        if self.state != Dodging {
            self.hover = if dy == 0.
                && (self.x - px).abs() <= w
                && (self.right - px).max(px - self.left) > w
            {
                self.hover + dt
            } else {
                0.
            };
            if near(px, dy, self.x, self.x, w, margin) {
                if !self.escape(
                    px,
                    radius,
                    stride,
                    if self.hover >= 0.2 { 0. } else { slack },
                ) {
                    self.rest();
                    return;
                }
            } else if self.state == Home {
                return;
            } else if near(px, dy, self.home, self.x, w, margin + slack) {
                self.rest();
                return;
            } else if self.state == Waiting {
                let remaining = (grace - self.clear).max(0.);
                if remaining > dt + 1e-9 {
                    self.clear += dt;
                    return;
                }
                dt = (dt - remaining).max(0.);
                self.begin(
                    Returning,
                    self.home,
                    (0.30 + 0.25 * (self.home - self.x).abs() / stride).min(2.4),
                );
            }
        }
        if self.state == Dodging {
            let blocked = near(
                px,
                dy,
                self.home.min(self.x.min(self.goal)),
                self.home.max(self.x.max(self.goal)),
                w,
                margin + slack,
            );
            self.clear = if blocked { 0. } else { self.clear + dt };
        }
        // Speed scales only the escape clock, never the grace or return.
        self.elapsed += if self.state == Dodging {
            dt * (speed.clamp(50, 200) as f64 / 100.)
        } else {
            dt
        };
        if self.elapsed + 1e-9 >= self.duration {
            self.x = self.goal;
            if self.state == Dodging
                && near(px, dy, self.x, self.x, w, margin)
                && self.escape(px, radius, stride, slack)
            {
                return;
            }
            self.state = if self.x == self.home { Home } else { Waiting };
            self.direction = 0;
            return;
        }
        let t = self.elapsed / self.duration;
        let u = if self.state == Dodging {
            t * (0.9 + t * (1.2 - 1.1 * t))
        } else {
            t * t * (3. - 2. * t)
        };
        self.x = (self.start + (self.goal - self.start) * u).clamp(self.left, self.right);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scaled_dodge_and_return_remain_inside_the_active_monitor() {
        for scale in [0.75, 1., 1.25, 1.5, 2., 3., 6.] {
            for origin in [-4096., 0., 1920.] {
                let (left, right) = (origin + 56. * scale, origin + 944. * scale);
                for (home, direction) in [(left, 1), (right, -1)] {
                    let mut m = Motion::default();
                    m.reset(home, left, right);
                    for frame in 0..130 {
                        let y = if frame < 20 { 0. } else { 500. * scale };
                        m.step(
                            0.033,
                            home,
                            y,
                            40. * scale,
                            50. * scale,
                            56. * scale,
                            0.25,
                            100,
                        );
                        assert!((left..=right).contains(&m.x));
                        if frame == 0 {
                            assert_eq!((m.state, m.direction), (Dodging, direction));
                        }
                    }
                    assert_eq!((m.x, m.state, m.direction), (home, Home, 0));
                }
            }
        }
    }

    #[test]
    fn settling_clears_pending_hover_and_stops_active_motion() {
        let mut m = Motion::default();
        // On a narrow screen this pointer has room to move the pet only
        // after the continuous 200ms hover threshold.
        m.reset(0., 0., 16.);
        let hover = |m: &mut Motion| m.step(0.1, 5., 0., 10., 10., 100., 1., 100);
        hover(&mut m);
        assert_eq!(m.state, Home);
        m.settle_home();
        hover(&mut m);
        assert_eq!(m.state, Home);
        hover(&mut m);
        assert_eq!(m.state, Dodging);
        m.settle_home();
        assert_eq!((m.x, m.state, m.direction), (0., Home, 0));
    }

    #[test]
    fn unusable_geometry_and_pointer_samples_leave_motion_finite() {
        let mut m = Motion::default();
        m.reset(-100., -200., 0.);
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            m.reset(invalid, -200., 0.);
            m.reset(-100., invalid, 0.);
            m.reset(-100., -200., invalid);
            m.step(invalid, -100., 0., 40., 50., 56., 0.25, 100);
            assert_eq!((m.x, m.state), (-100., Home));
        }
        m.reset(-50., -100., -200.);
        assert_eq!(m.x, -150.);
    }

    #[test]
    fn speeds_change_only_escape() {
        let mut first = vec![];
        for speed in [50, 100, 200] {
            let mut m = Motion::default();
            m.reset(500., 56., 944.);
            m.step(0.05, 500., 0., 40., 50., 56., 1.5, speed);
            first.push(m.x);
            for _ in 0..100 {
                m.step(0.02, 500., 0., 40., 50., 56., 1.5, speed);
            }
            assert_eq!(m.state, Waiting);
            assert!((m.x - 639.2).abs() < 1e-8);
            for _ in 0..74 {
                m.step(0.02, 0., -500., 40., 50., 56., 1.5, speed);
            }
            assert_eq!(m.state, Waiting);
            m.step(0.02, 0., -500., 40., 50., 56., 1.5, speed);
            assert_eq!(m.state, Returning);
            for _ in 0..29 {
                m.step(0.02, 0., -500., 40., 50., 56., 1.5, speed);
            }
            assert_eq!((m.x, m.state), (500., Home));
        }
        assert!(first[0] < first[1] && first[1] < first[2]);
    }
    #[test]
    fn pursuit_on_negative_and_tiny_monitors() {
        let mut m = Motion::default();
        for width in [1., 55., 111., 112., 113., 192., 1080., 3840.] {
            for home in [-9000., -2450., 0.] {
                for speed in [50, 100, 200] {
                    let half = 56.0f64.min(width / 2.);
                    m.reset(home, -3000. + half, -3000. + width - half);
                    let x = m.x;
                    for _ in 0..500 {
                        m.step(0.016, m.x - 1., 0., 41., 50., 56., 0.25, speed);
                        assert!(m.x - half >= -3000. && m.x + half <= -3000. + width);
                    }
                    for _ in 0..250 {
                        m.step(0.016, 0., 800., 41., 50., 56., 0.25, speed);
                    }
                    assert_eq!((m.x, m.state), (x, Home));
                }
            }
        }
    }
}
