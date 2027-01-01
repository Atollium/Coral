use std::time::Duration;

use jiff::{civil::Date, ToSpan, ZonedDateTime};
use smithay_client_toolkit::reexports::{
    calloop::{
        timer::{TimeoutAction, Timer},
        RegistrationToken,
    },
    client::QueueHandle,
};

use crate::{
    app::Coral,
    popup::{Action, Kind},
    ui::{
        button::Button,
        icon::Icon,
        layout::{icon, label, Element},
        popup::{Key, Popup, PADDING},
        state::Rect,
        theme,
    },
};

const COLUMNS: u32 = 7;
const WEEKS: u32 = 6;
const CELL: u32 = theme::CONTROL;
const GRID_WIDTH: u32 = COLUMNS * CELL;
const HEADER_HEIGHT: u32 = theme::CONTROL_L;
const WEEKDAY_HEIGHT: u32 = theme::CONTROL_S;
const DIVIDER_Y: u32 = PADDING + HEADER_HEIGHT + theme::SPACE_XS;
const MONTH_Y: u32 = DIVIDER_Y + theme::DIVIDER + theme::SPACE_XS;
const WEEKDAY_Y: u32 = MONTH_Y + CELL;
const DAYS_Y: u32 = WEEKDAY_Y + WEEKDAY_HEIGHT;
const SIZE: (u32, u32) = (GRID_WIDTH + 2 * PADDING, DAYS_Y + WEEKS * CELL + PADDING);
const WEEKDAYS: [&str; COLUMNS as usize] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

#[derive(Default)]
pub struct Calendar {
    browsed: Option<Date>,
    scrolled: f64,
    tick: Option<RegistrationToken>,
}

fn until_next_second() -> Duration {
    let into = ZonedDateTime::now().subsec_nanosecond();
    Duration::from_secs(1).saturating_sub(Duration::from_nanos(into as u64))
}

fn grid_days(month: Date) -> impl Iterator<Item = Date> {
    let first = month.first_of_month();
    let leading = i32::from(first.weekday().to_monday_zero_offset());
    let start = first.checked_sub(leading.days()).unwrap_or(first);
    start.series(1.day()).take((COLUMNS * WEEKS) as usize)
}

fn cell(column: u32, y: u32, height: u32, content: Element) -> Button {
    let area = Rect {
        x: PADDING + column * CELL,
        y,
        width: CELL,
        height,
    };
    Button::sized(area, content)
}

fn header(now: &ZonedDateTime) -> Button {
    let area = Rect {
        x: PADDING,
        y: PADDING,
        width: GRID_WIDTH,
        height: HEADER_HEIGHT,
    };
    let time = now.strftime("%H:%M:%S").to_string();
    let date = now.strftime("%A, %-d %B %Y").to_string();
    let content = Element::Stack(vec![label(&time), Element::Muted(date)]);
    let mut header = Button::sized(area, content);
    header.left = true;
    header
}

fn day_cell(position: u32, day: Date, month: Date, today: Date) -> Button {
    let number = day.day().to_string();
    let within = day.first_of_month() == month;
    let content = if within {
        label(&number)
    } else {
        Element::Muted(number)
    };
    let y = DAYS_Y + position / COLUMNS * CELL;
    let mut button = cell(position % COLUMNS, y, CELL, content);
    if within && day == today {
        button.state.show_active();
    }
    button
}

fn month_controls(month: Date) -> (Vec<Button>, Vec<Action>) {
    let area = Rect {
        x: PADDING,
        y: MONTH_Y,
        width: GRID_WIDTH - 2 * CELL,
        height: CELL,
    };
    let mut title = Button::sized(area, label(&month.strftime("%B %Y").to_string()));
    title.left = true;
    let previous = cell(COLUMNS - 2, MONTH_Y, CELL, icon(Icon::Back));
    let next = cell(COLUMNS - 1, MONTH_Y, CELL, icon(Icon::Next));
    (
        vec![title, previous, next],
        vec![
            Action::ThisMonth,
            Action::StepMonth(-1),
            Action::StepMonth(1),
        ],
    )
}

impl Coral {
    fn shown_month(&self) -> Date {
        let today = ZonedDateTime::now().date();
        self.calendar.browsed.unwrap_or(today).first_of_month()
    }

    pub fn calendar_panel(&self) -> (Popup, Vec<Action>) {
        let now = ZonedDateTime::now();
        let month = self.shown_month();
        let (items, actions) = month_controls(month);
        let mut content = Popup::placed(items, SIZE);
        content.dividers.push(DIVIDER_Y);
        content.fixed.push(header(&now));
        let weekdays = (0..).zip(WEEKDAYS).map(|(column, name)| {
            let name = Element::Caption(name.into());
            cell(column, WEEKDAY_Y, WEEKDAY_HEIGHT, name)
        });
        content.fixed.extend(weekdays);
        let days = (0..)
            .zip(grid_days(month))
            .map(|(position, day)| day_cell(position, day, month, now.date()));
        content.fixed.extend(days);
        (content, actions)
    }

    fn refresh_calendar(&mut self, qh: &QueueHandle<Self>) {
        if self.popup.as_ref().is_none_or(|p| p.kind != Kind::Calendar) {
            return;
        }
        let (content, actions) = self.calendar_panel();
        self.replace_panel(qh, content, actions, 0.0);
    }

    fn browse(&mut self, qh: &QueueHandle<Self>, month: Date) {
        let current = ZonedDateTime::now().date().first_of_month();
        self.calendar.browsed = Some(month).filter(|&month| month != current);
        self.refresh_calendar(qh);
    }

    pub fn step_month(&mut self, qh: &QueueHandle<Self>, months: i32) {
        let shown = self.shown_month();
        let month = shown.checked_add(months.months()).unwrap_or(shown);
        self.browse(qh, month);
    }

    pub fn show_this_month(&mut self, qh: &QueueHandle<Self>) {
        self.browse(qh, ZonedDateTime::now().date().first_of_month());
    }

    pub fn scroll_calendar(&mut self, qh: &QueueHandle<Self>, notches: f64) {
        self.calendar.scrolled += notches;
        let months = self.calendar.scrolled.trunc();
        self.calendar.scrolled -= months;
        if months != 0.0 {
            self.step_month(qh, months as i32);
        }
    }

    pub fn scroll_calendar_for_key(&mut self, qh: &QueueHandle<Self>, key: Key) {
        if self.popup.as_ref().is_none_or(|p| p.kind != Kind::Calendar) {
            return;
        }
        match key {
            Key::PageUp => self.step_month(qh, -1),
            Key::PageDown => self.step_month(qh, 1),
            Key::Home => self.show_this_month(qh),
            _ => {}
        }
    }

    pub fn watch_time(&mut self, qh: &QueueHandle<Self>) {
        let qh = qh.clone();
        let timer = Timer::from_duration(until_next_second());
        let added = self.handle.insert_source(timer, move |_, _, coral| {
            coral.refresh_calendar(&qh);
            TimeoutAction::ToDuration(until_next_second())
        });
        self.calendar.tick = added.ok();
    }

    pub fn stop_calendar(&mut self) {
        if let Some(tick) = self.calendar.tick.take() {
            self.handle.remove(tick);
        }
        self.calendar = Calendar::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn grid_starts_on_monday_and_covers_six_weeks() {
        let days: Vec<_> = grid_days(date(2026, 12, 31)).collect();
        assert_eq!(days.len(), 42);
        assert_eq!(days[0], date(2026, 11, 30));
        assert_eq!(days[41], date(2027, 1, 10));
    }
}
