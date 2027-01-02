pub mod calendar;
pub mod meters;
pub mod timer;
mod timing;

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use jiff::ZonedDateTime;

static TWELVE_HOURS: AtomicBool = AtomicBool::new(false);
static DATE_HIDDEN: AtomicBool = AtomicBool::new(false);
static SECONDS_SHOWN: AtomicBool = AtomicBool::new(false);

pub fn show_seconds(shown: bool) {
    SECONDS_SHOWN.store(shown, Ordering::Relaxed);
}

pub fn seconds_shown() -> bool {
    SECONDS_SHOWN.load(Ordering::Relaxed)
}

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

pub fn show([time, date]: &mut [String; 2], seconds: &mut String) {
    let now = ZonedDateTime::now();
    *seconds = now.strftime(":%S").to_string();
    let text = format(&now);
    let (hours, day) = text.split_once('\n').unwrap_or((&text, ""));
    *time = hours.into();
    *date = day.into();
}

fn format(time: &ZonedDateTime) -> String {
    format!(
        "{}\n{}",
        hours_and_minutes(time),
        time.strftime("%a %-d %b")
    )
}

pub fn until_next_tick() -> Duration {
    let now = ZonedDateTime::now();
    let into_second = Duration::from_nanos(now.subsec_nanosecond() as u64);
    if seconds_shown() {
        return Duration::from_secs(1).saturating_sub(into_second);
    }
    let into_minute = Duration::from_secs(now.second() as u64) + into_second;
    Duration::from_secs(60).saturating_sub(into_minute)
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
