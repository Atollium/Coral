//! Timing for everything that moves.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// Hover, press, focus and the indicator line.
pub const QUICK: Duration = Duration::from_millis(80);
/// Apps opening and closing, and popups.
pub const SLOW: Duration = Duration::from_millis(120);

/// How long the pointer rests on something before its tooltip or previews
/// open. Not an animation, so reducing motion keeps it.
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(400);

static REDUCED: AtomicBool = AtomicBool::new(false);

/// Turns all animations off.
pub fn reduce() {
    REDUCED.store(true, Ordering::Relaxed);
}

pub fn reduced() -> bool {
    REDUCED.load(Ordering::Relaxed)
}

/// A number that eases to its target.
#[derive(Clone, Copy, Default)]
pub struct Tween {
    from: f32,
    to: f32,
    /// Start and length of the current motion.
    run: Option<(Instant, Duration)>,
    /// Overshoots a little before settling.
    spring: bool,
}

impl Tween {
    pub fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            ..Self::default()
        }
    }

    /// From 0 to 1, for something that has just opened.
    pub fn appear(now: Instant) -> Self {
        let mut tween = Self::new(0.0);
        tween.go(1.0, SLOW, now);
        tween
    }

    /// Back to 0, for something that is closing.
    pub fn vanish(&mut self, now: Instant) {
        self.go(0.0, SLOW, now);
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn go(&mut self, to: f32, length: Duration, now: Instant) {
        if to != self.to {
            self.from = self.value(now);
            self.to = to;
            self.run = (!reduced()).then_some((now, length));
            self.spring = false;
        }
    }

    pub fn spring(&mut self, to: f32, length: Duration, now: Instant) {
        if to != self.to {
            self.go(to, length, now);
            self.spring = true;
        }
    }

    pub fn value(&self, now: Instant) -> f32 {
        let Some((since, length)) = self.run else {
            return self.to;
        };
        let t = now.saturating_duration_since(since).as_secs_f32() / length.as_secs_f32();
        if t >= 1.0 {
            return self.to;
        }
        let u = t - 1.0;
        let eased = if self.spring {
            1.0 + 2.7 * u * u * u + 1.7 * u * u
        } else {
            1.0 + u * u * u
        };
        self.from + (self.to - self.from) * eased
    }

    /// How much of the current motion is left, if any.
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        let (since, length) = self.run?;
        length
            .checked_sub(now.saturating_duration_since(since))
            .filter(|left| !left.is_zero())
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.run
            .is_some_and(|(since, length)| now.saturating_duration_since(since) < length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eases_to_the_target_and_stops() {
        let start = Instant::now();
        let mut tween = Tween::new(0.0);
        tween.go(10.0, SLOW, start);
        assert!(tween.value(start + SLOW / 2) > 5.0);
        assert_eq!(tween.value(start + SLOW), 10.0);
        assert!(!tween.animating(start + SLOW));
    }
}
