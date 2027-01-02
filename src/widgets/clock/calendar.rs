use std::time::{Duration, Instant};

use jiff::{civil::Date, ToSpan, ZonedDateTime};
use smithay_client_toolkit::reexports::{
    calloop::{
        timer::{TimeoutAction, Timer},
        RegistrationToken,
    },
    client::QueueHandle,
};

use super::{timer::ROWS_HEIGHT, timing::Entry};
use crate::{
    app::Coral,
    popup::{Action, Kind},
    ui::{
        button::Button,
        icon::Icon,
        layout::{icon, label, Element},
        popup::{Key, Paged, Popup},
        state::Rect,
        theme,
        turn::{Axis, Turn},
    },
};

const COLUMNS: u32 = 7;
const WEEKS: u32 = 6;
const CELL: u32 = theme::CONTROL_L;
const DAY: u32 = theme::CONTROL;
const DAY_MARGIN: u32 = (CELL - DAY) / 2;
pub(super) const INSET: u32 = theme::SPACE_S;
pub(super) const TEXT_INSET: u32 = theme::SPACE_S;
pub(super) const GRID_WIDTH: u32 = COLUMNS * CELL;
const CLOCK_HEIGHT: u32 = theme::CONTROL;
const MONTH_HEIGHT: u32 = theme::CONTROL;
const ARROW: u32 = MONTH_HEIGHT;
const ARROW_MARGIN: u32 = (CELL - ARROW) / 2;
const WEEKDAY_HEIGHT: u32 = theme::CONTROL_S;
const DIVIDER_Y: u32 = INSET + CLOCK_HEIGHT + theme::SPACE_S;
const MONTH_Y: u32 = DIVIDER_Y + theme::DIVIDER + theme::SPACE_S;
const WEEKDAY_Y: u32 = MONTH_Y + MONTH_HEIGHT + theme::SPACE_S;
const DAYS_Y: u32 = WEEKDAY_Y + WEEKDAY_HEIGHT;
const ROWS_DIVIDER_Y: u32 = DAYS_Y + WEEKS * CELL + theme::SPACE_XS;
pub(super) const ROWS_Y: u32 = ROWS_DIVIDER_Y + theme::DIVIDER + theme::SPACE_S;
const SIZE: (u32, u32) = (GRID_WIDTH + 2 * INSET, ROWS_Y + ROWS_HEIGHT + INSET);
const WEEKDAYS: [&str; COLUMNS as usize] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

#[derive(Default)]
pub struct Calendar {
    browsed: Option<Date>,
    scrolled: f64,
    turn: Option<Turn>,
    tick: Option<RegistrationToken>,
    wound: f64,
    pub(super) entry: Option<Entry>,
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
        x: INSET + column * CELL,
        y,
        width: CELL,
        height,
    };
    Button::sized(area, content)
}

fn clock(now: &ZonedDateTime) -> Button {
    let area = Rect {
        x: INSET,
        y: INSET,
        width: GRID_WIDTH,
        height: CLOCK_HEIGHT,
    };
    let time = Element::RollingDisplay(now.strftime("%H:%M:%S").to_string());
    let mut line = Button::sized(area, time);
    line.left = true;
    line.inset = TEXT_INSET;
    line
}

fn day_cell(position: u32, day: Date, month: Date, today: Date) -> Button {
    let number = day.day().to_string();
    let within = day.first_of_month() == month;
    let content = if within {
        label(&number)
    } else {
        Element::Caption(number)
    };
    let area = Rect {
        x: INSET + position % COLUMNS * CELL + DAY_MARGIN,
        y: DAYS_Y + position / COLUMNS * CELL + DAY_MARGIN,
        width: DAY,
        height: DAY,
    };
    let mut button = Button::sized(area, content);
    if within && day == today {
        button.state.show_active();
    }
    button
}

fn month_title(month: Date) -> Button {
    let area = Rect {
        x: INSET,
        y: MONTH_Y,
        width: GRID_WIDTH - 2 * CELL,
        height: MONTH_HEIGHT,
    };
    let name = Element::Title(month.strftime("%B %Y").to_string());
    let mut title = Button::sized(area, name);
    title.left = true;
    title.inset = TEXT_INSET;
    title
}

fn arrow(column: u32, symbol: Icon) -> Button {
    let area = Rect {
        x: INSET + column * CELL + ARROW_MARGIN,
        y: MONTH_Y,
        width: ARROW,
        height: ARROW,
    };
    Button::sized(area, icon(symbol))
}

fn month_arrows() -> (Vec<Button>, Vec<Action>) {
    let previous = arrow(COLUMNS - 2, Icon::Back);
    let next = arrow(COLUMNS - 1, Icon::Next);
    (
        vec![previous, next],
        vec![Action::StepMonth(-1), Action::StepMonth(1)],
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
        let (mut items, mut actions) = month_arrows();
        for (button, action) in self.timing_controls() {
            items.push(button);
            actions.push(action);
        }
        let mut content = Popup::placed(items, SIZE);
        content.fixed.push(clock(&now));
        content.fixed.push(month_title(month));
        content.inset = INSET;
        content.dividers.push(DIVIDER_Y);
        content.dividers.push(ROWS_DIVIDER_Y);
        let weekdays = (0..).zip(WEEKDAYS).map(|(column, name)| {
            let name = Element::Caption(name.into());
            cell(column, WEEKDAY_Y, WEEKDAY_HEIGHT, name)
        });
        content.fixed.extend(weekdays);
        content.paged = self.calendar.turn.map(|turn| Paged {
            turn,
            first: content.fixed.len(),
            area: Rect {
                x: INSET,
                y: DAYS_Y,
                width: GRID_WIDTH,
                height: WEEKS * CELL,
            },
        });
        let days = (0..)
            .zip(grid_days(month))
            .map(|(position, day)| day_cell(position, day, month, now.date()));
        content.fixed.extend(days);
        (content, actions)
    }

    pub(super) fn refresh_calendar(&mut self, qh: &QueueHandle<Self>) {
        if self.popup.as_ref().is_none_or(|p| p.kind != Kind::Calendar) {
            return;
        }
        let (mut content, actions) = self.calendar_panel();
        let shown = self
            .popup
            .as_ref()
            .and_then(|open| open.content.fixed.first());
        if let (Some(clock), Some(old)) = (content.fixed.first_mut(), shown) {
            clock.carry(old, Instant::now());
        }
        self.replace_panel(qh, content, actions, 0.0);
        self.settle_focus(qh);
    }

    fn browse(&mut self, qh: &QueueHandle<Self>, month: Date) {
        let current = ZonedDateTime::now().date().first_of_month();
        let shown = self.shown_month();
        if month != shown {
            let (from, to) = (usize::from(month < shown), usize::from(month > shown));
            self.calendar.turn = Some(Turn::new(from, to, Axis::Across, Instant::now()));
        }
        self.calendar.browsed = Some(month).filter(|&month| month != current);
        self.refresh_calendar(qh);
    }

    pub fn step_month(&mut self, qh: &QueueHandle<Self>, months: i32) {
        let shown = self.shown_month();
        let month = shown.checked_add(months.months()).unwrap_or(shown);
        self.browse(qh, month);
    }

    fn show_this_month(&mut self, qh: &QueueHandle<Self>) {
        self.browse(qh, ZonedDateTime::now().date().first_of_month());
    }

    fn wind_countdown(&mut self, qh: &QueueHandle<Self>, unit: usize, notches: f64) {
        self.calendar.wound += notches;
        let steps = self.calendar.wound.trunc();
        self.calendar.wound -= steps;
        if steps != 0.0 {
            self.wind_unit(qh, unit, -steps as i64);
        }
    }

    pub fn scroll_calendar(&mut self, qh: &QueueHandle<Self>, notches: f64) {
        if let Some(unit) = self.unit_under_pointer() {
            self.wind_countdown(qh, unit, notches);
            return;
        }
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
        self.keep_entry();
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
