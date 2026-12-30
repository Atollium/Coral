//! The date and time, in 24-hour form.

use std::time::Duration;

use jiff::ZonedDateTime;

/// What the clock shows now.
pub fn text() -> String {
    format(&ZonedDateTime::now())
}

fn format(time: &ZonedDateTime) -> String {
    time.strftime("%H:%M\n%a %-d %b").to_string()
}

/// How long until the shown minute changes.
// shortcut: after a suspend or a clock change it can lag by up to a minute.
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
