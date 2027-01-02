use std::time::Duration;

use crate::ui::layout::ELAPSED_LIMIT;

const SECOND: Duration = Duration::from_secs(1);
const MINUTE_SECONDS: u64 = 60;
const HOUR_SECONDS: u64 = 60 * MINUTE_SECONDS;
const DEFAULT_LENGTH: Duration = Duration::from_secs(5 * MINUTE_SECONDS);
const LONGEST_SECONDS: u64 = 100 * HOUR_SECONDS - 1;
const LONGEST: Duration = Duration::from_secs(LONGEST_SECONDS);
const UNIT_LIMITS: [u64; 3] = [99, 59, 59];
pub const UNIT_SECONDS: [u64; 3] = [HOUR_SECONDS, MINUTE_SECONDS, 1];
pub const LAST_UNIT: usize = 2;

#[derive(Default)]
pub struct Stopwatch {
    banked: Duration,
    since: Option<Duration>,
}

impl Stopwatch {
    pub fn parts(&self) -> (Duration, Option<Duration>) {
        (self.banked, self.since)
    }

    pub fn elapsed(&self, now: Duration) -> Duration {
        let current = self.since.map(|since| now.saturating_sub(since));
        (self.banked + current.unwrap_or_default()).min(ELAPSED_LIMIT)
    }

    pub fn running(&self) -> bool {
        self.since.is_some()
    }

    pub fn started(&self) -> bool {
        self.running() || !self.banked.is_zero()
    }

    pub fn toggle(&mut self, now: Duration) {
        if self.running() {
            self.banked = self.elapsed(now);
            self.since = None;
        } else if !self.full(now) {
            self.since = Some(now);
        }
    }

    pub fn full(&self, now: Duration) -> bool {
        self.elapsed(now) >= ELAPSED_LIMIT
    }

    pub fn stop_if_full(&mut self, now: Duration) {
        if self.running() && self.full(now) {
            self.toggle(now);
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn next_change(&self, now: Duration) -> Option<Duration> {
        let into = Duration::from_nanos(self.elapsed(now).subsec_nanos().into());
        self.running().then(|| SECOND - into)
    }
}

pub struct Countdown {
    length: Duration,
    total: Duration,
    watch: Stopwatch,
}

impl Default for Countdown {
    fn default() -> Self {
        Self {
            length: DEFAULT_LENGTH,
            total: DEFAULT_LENGTH,
            watch: Stopwatch::default(),
        }
    }
}

impl Countdown {
    pub fn remaining(&self, now: Duration) -> Duration {
        self.total.saturating_sub(self.watch.elapsed(now))
    }

    pub fn running(&self) -> bool {
        self.watch.running()
    }

    pub fn started(&self) -> bool {
        self.watch.started()
    }

    pub fn finished(&self, now: Duration) -> bool {
        !self.running() && self.started() && self.remaining(now).is_zero()
    }

    pub fn toggle(&mut self, now: Duration) {
        if self.running() && self.remaining(now).is_zero() {
            return;
        }
        if self.finished(now) {
            self.reset();
        }
        self.watch.toggle(now);
    }

    pub fn start(&mut self, length: Duration, now: Duration) {
        self.reset();
        self.set_length(length);
        self.toggle(now);
    }

    pub fn reset(&mut self) {
        self.total = self.length;
        self.watch.reset();
    }

    pub fn set_length(&mut self, length: Duration) {
        if !self.started() && !length.is_zero() {
            self.length = length.min(LONGEST);
            self.total = self.length;
        }
    }

    pub fn length(&self) -> Duration {
        self.length
    }

    pub fn can_shorten(&self, by: Duration, now: Duration) -> bool {
        self.remaining(now) > by
    }

    pub fn can_lengthen(&self, now: Duration) -> bool {
        self.seconds_left(now) < LONGEST_SECONDS
    }

    pub fn step(&mut self, seconds: i64, now: Duration) {
        let by = Duration::from_secs(seconds.unsigned_abs());
        if seconds < 0 && !self.can_shorten(by, now) {
            return;
        }
        if !self.started() {
            let stepped = self.length.as_secs().saturating_add_signed(seconds);
            self.set_length(Duration::from_secs(stepped));
            return;
        }
        let finished = self.finished(now);
        let stepped = if seconds < 0 {
            self.total.saturating_sub(by)
        } else {
            self.total.saturating_add(by)
        };
        self.total = stepped.min(self.watch.elapsed(now) + LONGEST);
        if finished {
            self.watch.toggle(now);
        }
    }

    pub fn finish(&mut self, now: Duration) -> bool {
        if !self.running() || !self.remaining(now).is_zero() {
            return false;
        }
        self.watch = Stopwatch {
            banked: self.total,
            since: None,
        };
        true
    }

    pub fn seconds_left(&self, now: Duration) -> u64 {
        let left = self.remaining(now);
        left.as_secs() + u64::from(left.subsec_nanos() > 0)
    }

    pub fn next_change(&self, now: Duration) -> Option<Duration> {
        let into = Duration::from_nanos(self.remaining(now).subsec_nanos().into());
        let wait = if into.is_zero() { SECOND } else { into };
        self.running().then_some(wait)
    }
}

pub fn face(seconds: u64) -> String {
    let hours = seconds / HOUR_SECONDS;
    let minutes = seconds % HOUR_SECONDS / MINUTE_SECONDS;
    let seconds = seconds % MINUTE_SECONDS;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

pub fn units(seconds: u64) -> [u64; 3] {
    [
        seconds / HOUR_SECONDS,
        seconds % HOUR_SECONDS / MINUTE_SECONDS,
        seconds % MINUTE_SECONDS,
    ]
}

pub struct Entry {
    units: [u64; 3],
    pub unit: usize,
    half_typed: bool,
}

impl Entry {
    pub fn new(length: Duration, unit: usize) -> Self {
        Self {
            units: units(length.as_secs()),
            unit,
            half_typed: false,
        }
    }

    pub fn length(&self) -> Duration {
        let total: u64 = self
            .units
            .iter()
            .zip(UNIT_SECONDS)
            .map(|(value, seconds)| value * seconds)
            .sum();
        Duration::from_secs(total)
    }

    pub fn select(&mut self, unit: usize) {
        self.unit = unit.min(LAST_UNIT);
        self.half_typed = false;
    }

    pub fn type_digit(&mut self, digit: u64) {
        if self.half_typed {
            self.set(self.units[self.unit] * 10 + digit);
            self.select(self.unit + 1);
            return;
        }
        self.set(digit);
        self.half_typed = true;
    }

    pub fn step(&mut self, by: i64) {
        self.set(self.units[self.unit].saturating_add_signed(by));
        self.half_typed = false;
    }

    pub fn clear(&mut self) {
        self.set(0);
        self.half_typed = false;
    }

    fn set(&mut self, value: u64) {
        self.units[self.unit] = value.min(UNIT_LIMITS[self.unit]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    #[test]
    fn countdown_pauses_and_finishes_once() {
        let mut countdown = Countdown::default();
        countdown.toggle(at(0));
        countdown.toggle(at(100));
        assert_eq!(countdown.seconds_left(at(900)), 200);
        countdown.toggle(at(900));
        assert!(!countdown.finish(at(1099)));
        assert!(countdown.finish(at(1100)));
        assert!(!countdown.finish(at(1101)));
        countdown.toggle(at(1102));
        assert!(countdown.running());
        assert_eq!(countdown.seconds_left(at(1102)), 300);
    }

    #[test]
    fn added_time_restarts_a_finished_countdown_and_reset_forgets_it() {
        let mut countdown = Countdown::default();
        countdown.start(at(120), at(0));
        assert!(countdown.finish(at(120)));
        countdown.step(-60, at(121));
        assert!(countdown.finished(at(121)));
        countdown.step(60, at(130));
        assert!(countdown.running());
        assert_eq!(countdown.seconds_left(at(130)), 60);
        countdown.reset();
        assert_eq!(countdown.seconds_left(at(131)), 120);
    }

    #[test]
    fn stopwatch_stops_at_its_limit() {
        let mut stopwatch = Stopwatch::default();
        stopwatch.toggle(at(0));
        stopwatch.stop_if_full(at(400_000));
        assert!(!stopwatch.running());
        assert_eq!(stopwatch.elapsed(at(400_000)), ELAPSED_LIMIT);
        stopwatch.toggle(at(400_001));
        assert!(!stopwatch.running());
    }

    #[test]
    fn time_can_be_added_until_what_is_left_is_full() {
        let mut countdown = Countdown::default();
        countdown.start(LONGEST, at(0));
        assert!(!countdown.can_lengthen(at(0)));
        assert!(countdown.can_lengthen(at(120)));
        countdown.step(600, at(120));
        assert_eq!(countdown.seconds_left(at(120)), LONGEST_SECONDS);
    }

    #[test]
    fn typing_moves_through_the_units_and_stops_at_each_limit() {
        let mut entry = Entry::new(DEFAULT_LENGTH, 0);
        for digit in [0, 1, 7, 5, 0, 9] {
            entry.type_digit(digit);
        }
        assert_eq!(face(entry.length().as_secs()), "1:59:09");
        entry.select(0);
        for digit in [9, 9] {
            entry.type_digit(digit);
        }
        assert_eq!(face(entry.length().as_secs()), "99:59:09");
    }
}
