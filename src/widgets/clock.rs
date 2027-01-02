pub mod calendar;
mod meters;
pub mod timer;
mod timing;

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use jiff::ZonedDateTime;

use crate::ui::ticker::Ticker;

static TWELVE_HOURS: AtomicBool = AtomicBool::new(false);
static DATE_HIDDEN: AtomicBool = AtomicBool::new(false);

pub fn hide_date(hidden: bool) {
    DATE_HIDDEN.store(hidden, Ordering::Relaxed);
}

pub fn date_hidden() -> bool {
    DATE_HIDDEN.load(Ordering::Relaxed)
}

pub fn use_twelve_hours(twelve: bool) {
    TWELVE_HOURS.store(twelve, Ordering::Relaxed);
}

pub fn hours_and_minutes(time: &ZonedDateTime) -> String {
    let pattern = if TWELVE_HOURS.load(Ordering::Relaxed) {
        "%-I:%M %p"
    } else {
        "%H:%M"
    };
    time.strftime(pattern).to_string()
}

pub fn with_seconds(time: &ZonedDateTime) -> String {
    let pattern = if TWELVE_HOURS.load(Ordering::Relaxed) {
        "%-I:%M:%S %p"
    } else {
        "%H:%M:%S"
    };
    time.strftime(pattern).to_string()
}

pub fn show([time, date]: &mut [Ticker; 2]) {
    let text = format(&ZonedDateTime::now());
    let (hours, day) = text.split_once('\n').unwrap_or((&text, ""));
    let now = Instant::now();
    time.set(hours, now);
    date.set(if date_hidden() { "" } else { day }, now);
}

fn format(time: &ZonedDateTime) -> String {
    format!(
        "{}\n{}",
        hours_and_minutes(time),
        time.strftime("%a %-d %b")
    )
}

pub fn until_next_minute() -> Duration {
    let now = ZonedDateTime::now();
    let into = Duration::new(now.second() as u64, now.subsec_nanosecond() as u32);
    Duration::from_secs(60).saturating_sub(into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_date_and_24_hour_time() {
        let time: ZonedDateTime = "2026-12-05T21:04:00[UTC]".parse().unwrap();
        assert_eq!(format(&time), "21:04\nSat 5 Dec");
    }
}
