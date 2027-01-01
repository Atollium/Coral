pub mod calendar;

use std::time::Duration;

use jiff::ZonedDateTime;

use crate::ui::{text::Text, theme};

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn widest<'a>(text: &mut Text, names: &[&'a str], style: theme::Type) -> &'a str {
    let width = |name: &&str| text.measure(name, style).0;
    names.iter().copied().max_by_key(width).unwrap_or_default()
}

pub fn widest_width(text: &mut Text, time: theme::Type, date: theme::Type) -> u32 {
    let weekday = widest(text, &WEEKDAYS, date);
    let month = widest(text, &MONTHS, date);
    let longest_date = format!("{weekday} 00 {month}");
    let time_width = text.measure("00:00", time).0;
    time_width.max(text.measure(&longest_date, date).0)
}

pub fn text() -> String {
    format(&ZonedDateTime::now())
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
