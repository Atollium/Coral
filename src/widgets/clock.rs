pub mod calendar;
mod meters;
pub mod timer;
mod timing;

use std::time::{Duration, Instant};

use jiff::ZonedDateTime;

use crate::ui::ticker::Ticker;

pub fn show([time, date]: &mut [Ticker; 2]) {
    let text = format(&ZonedDateTime::now());
    let (hours, day) = text.split_once('\n').unwrap_or((&text, ""));
    let now = Instant::now();
    time.set(hours, now);
    date.set(day, now);
}

fn format(time: &ZonedDateTime) -> String {
    time.strftime("%H:%M\n%a %-d %b").to_string()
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
