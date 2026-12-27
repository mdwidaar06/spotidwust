//! Springs for interface motion. Each animated value is a damped spring that
//! can be retargeted mid-flight and still feels physical. The app asks for
//! animation frames only while some spring is moving, so a settled interface
//! costs nothing.
use std::time::Instant;

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    stiffness: f32,
    damping: f32,
}

impl Spring {
    /// A gentle spring with a small overshoot, for selectors and panels.
    pub fn new(value: f32) -> Self {
        Self::with(value, 260.0, 24.0)
    }

    /// A bouncier spring, for the heart and the play button.
    pub fn bouncy(value: f32) -> Self {
        Self::with(value, 420.0, 16.0)
    }

    pub fn with(value: f32, stiffness: f32, damping: f32) -> Self {
        Self { value, velocity: 0.0, target: value, stiffness, damping }
    }

    pub fn set(&mut self, target: f32) {
        self.target = target;
    }

    /// Stiffer or softer from here on; where it is and its speed stay.
    pub fn tune(&mut self, (stiffness, damping): (f32, f32)) {
        self.stiffness = stiffness;
        self.damping = damping;
    }

    /// Jumps straight to the target (reduced motion).
    pub fn snap(&mut self, target: f32) {
        self.target = target;
        self.value = target;
        self.velocity = 0.0;
    }

    pub fn kick(&mut self, velocity: f32) {
        self.velocity += velocity;
    }

    pub fn settled(&self) -> bool {
        (self.value - self.target).abs() < 0.001 && self.velocity.abs() < 0.01
    }

    /// Advances by `dt` seconds (sub-stepped for stability).
    pub fn step(&mut self, dt: f32) {
        if self.settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return;
        }
        // The new design's springs are quicker and stop where they go to.
        let (stiffness, damping) = if super::theme::fresh() {
            let stiffness = self.stiffness * 1.35;
            (stiffness, (self.damping * 1.16).max(2.0 * stiffness.sqrt()))
        } else {
            (self.stiffness, self.damping)
        };
        let steps = (dt / 0.004).ceil().clamp(1.0, 16.0) as usize;
        let h = dt.min(0.064) / steps as f32;
        for _ in 0..steps {
            let force = -stiffness * (self.value - self.target) - damping * self.velocity;
            self.velocity += force * h;
            self.value += self.velocity * h;
        }
    }
}

/// Frame timing for springs: hands out the time since the previous frame.
#[derive(Debug, Default)]
pub struct Clock {
    last: Option<Instant>,
}

impl Clock {
    pub fn tick(&mut self, now: Instant) -> f32 {
        let dt = self.last.map(|l| now.saturating_duration_since(l).as_secs_f32()).unwrap_or(1.0 / 60.0);
        self.last = Some(now);
        dt.min(0.05)
    }
    /// Forget the last frame, so the next animation starts with a normal step.
    pub fn reset(&mut self) {
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_design_never_goes_too_far() {
        let far = |fresh| {
            crate::ui::theme::set_fresh(fresh);
            [Spring::new(0.0), Spring::bouncy(0.0), Spring::with(0.0, 900.0, 56.0)].map(|mut s| {
                s.set(1.0);
                (0..90).fold(0.0f32, |most, _| {
                    s.step(1.0 / 60.0);
                    most.max(s.value)
                })
            })
        };
        assert!(far(false)[1] > 1.1);
        let new = far(true);
        crate::ui::theme::set_fresh(false);
        assert!(new.iter().all(|most| (0.99..1.005).contains(most)), "{new:?}");
    }

    #[test]
    fn settles_on_target() {
        let mut s = Spring::new(0.0);
        s.set(1.0);
        for _ in 0..240 {
            s.step(1.0 / 60.0);
        }
        assert!(s.settled());
        assert!((s.value - 1.0).abs() < 0.001);
    }

    #[test]
    fn snap_is_immediate() {
        let mut s = Spring::bouncy(0.0);
        s.snap(5.0);
        assert!(s.settled());
        assert_eq!(s.value, 5.0);
    }
}
