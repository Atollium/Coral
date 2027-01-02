use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub const QUICK: Duration = Duration::from_millis(120);
pub const SLOW: Duration = Duration::from_millis(180);
pub const ROLL: Duration = Duration::from_millis(250);

pub const TOOLTIP_DELAY: Duration = Duration::from_millis(400);
pub const SETTLE: Duration = Duration::from_millis(400);

#[derive(Clone, Copy)]
pub struct Curve {
    first: (f32, f32),
    second: (f32, f32),
}

pub const STATE: Curve = Curve {
    first: (0.59, 0.01),
    second: (0.1, 1.0),
};
const MOVE: Curve = Curve {
    first: (0.205, 0.06),
    second: (0.05, 0.965),
};
const HALVINGS: u32 = 20;

fn bezier(first: f32, second: f32, at: f32) -> f32 {
    let left = 1.0 - at;
    3.0 * left * left * at * first + 3.0 * left * at * at * second + at * at * at
}

impl Curve {
    pub fn ease(self, time: f32) -> f32 {
        if time <= 0.0 {
            return 0.0;
        }
        if time >= 1.0 {
            return 1.0;
        }
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..HALVINGS {
            let middle = (low + high) / 2.0;
            if bezier(self.first.0, self.second.0, middle) < time {
                low = middle;
            } else {
                high = middle;
            }
        }
        bezier(self.first.1, self.second.1, low)
    }
}

static REDUCED: AtomicBool = AtomicBool::new(false);

pub fn set_reduced(reduced: bool) {
    REDUCED.store(reduced, Ordering::Relaxed);
}

pub fn reduced() -> bool {
    REDUCED.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, Default)]
pub struct Tween {
    from: f32,
    to: f32,
    run: Option<(Instant, Duration)>,
    chasing: bool,
}

impl Tween {
    pub fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            ..Self::default()
        }
    }

    pub fn appear(now: Instant) -> Self {
        let mut tween = Self::new(0.0);
        tween.go(1.0, SLOW, now);
        tween
    }

    pub fn vanish(&mut self, now: Instant) {
        self.go(0.0, SLOW, now);
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn go(&mut self, to: f32, length: Duration, now: Instant) {
        if to != self.to {
            self.chasing = self.animating(now);
            self.from = self.value(now);
            self.to = to;
            self.run = (!reduced()).then_some((now, length));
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
        let eased = if self.chasing {
            1.0 - (1.0 - t).powi(3)
        } else {
            MOVE.ease(t)
        };
        self.from + (self.to - self.from) * eased
    }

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
