use std::time::Duration;

use smithay_client_toolkit::reexports::{
    calloop::{
        timer::{TimeoutAction, Timer},
        RegistrationToken,
    },
    client::QueueHandle,
};

use super::{
    calendar::{GRID_WIDTH, INSET, ROWS_Y, TEXT_INSET},
    meters::{Meters, Readout},
    timing::{face, units, Countdown, Entry, Stopwatch, LAST_UNIT, UNIT_SECONDS},
};
use crate::{
    app::Coral,
    popup::Action,
    ui::{
        boot_clock::since_boot,
        button::Button,
        icon::Icon,
        layout::{icon, label, Element},
        popup::Key,
        state::Fade,
        state::Rect,
        text_input::Edit,
        theme,
    },
    widgets::osd::Notice,
};

const SQUARE: u32 = theme::CONTROL;
const UNIT_WIDTH: u32 = theme::CONTROL_S;
const COLON_WIDTH: u32 = theme::SPACE_S;
const UNIT_SPACING: u32 = UNIT_WIDTH + COLON_WIDTH;
const FIELD_WIDTH: u32 = 3 * UNIT_WIDTH + 2 * COLON_WIDTH;
const ROW_SPACING: u32 = SQUARE + theme::ROW_GAP;
const RIGHT: u32 = INSET + GRID_WIDTH;
const START_X: u32 = RIGHT - SQUARE;
const RESET_X: u32 = START_X - SQUARE;
const LONGER_X: u32 = RESET_X - SQUARE;
const FIELD_X: u32 = LONGER_X - FIELD_WIDTH;
const SHORTER_X: u32 = FIELD_X - SQUARE;
const NAME_WIDTH: u32 = SHORTER_X - INSET;
const STOPWATCH_Y: u32 = ROWS_Y + ROW_SPACING;
pub const ROWS_HEIGHT: u32 = ROW_SPACING + SQUARE;
const MINUTES: usize = 1;
const HOUR: Duration = Duration::from_secs(60 * 60);
const MINUTE: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Timing {
    countdown: Countdown,
    stopwatch: Stopwatch,
    tick: Option<RegistrationToken>,
    pub meters: Meters,
}

impl Timing {
    fn readouts(&self) -> [Option<Readout>; 2] {
        let now = since_boot();
        let countdown = self.countdown.started().then(|| Readout {
            symbol: Icon::Hourglass,
            time: face(self.countdown.seconds_left(now)),
            running: self.countdown.running(),
            done: self.countdown.finished(now),
        });
        let stopwatch = self.stopwatch.started().then(|| Readout {
            symbol: Icon::Stopwatch,
            time: face(self.stopwatch.elapsed(now).as_secs()),
            running: self.stopwatch.running(),
            done: false,
        });
        [countdown, stopwatch]
    }
}

fn unit_area(unit: usize) -> Rect {
    Rect {
        x: FIELD_X + unit as u32 * UNIT_SPACING,
        y: ROWS_Y,
        width: UNIT_WIDTH,
        height: SQUARE,
    }
}

fn control(x: u32, y: u32, content: Element, enabled: bool) -> Button {
    let area = Rect {
        x,
        y,
        width: SQUARE,
        height: SQUARE,
    };
    let mut button = Button::sized(area, content);
    button.state.subtle = true;
    button.state.disabled = !enabled;
    button
}

fn restart(y: u32, started: bool) -> Button {
    let mut button = control(RESET_X, y, icon(Icon::Restart), started);
    button.concealed = Fade::at(!started);
    button
}

fn readable(area: Rect, content: Element) -> Button {
    let mut button = Button::sized(area, content);
    button.state.subtle = true;
    button.state.readable = true;
    button
}

fn inert(x: u32, y: u32, width: u32, content: Element) -> Button {
    let area = Rect {
        x,
        y,
        width,
        height: SQUARE,
    };
    let mut button = readable(area, content);
    button.state.disabled = true;
    button
}

fn name(y: u32, symbol: Icon) -> Button {
    let mut name = inert(INSET, y, NAME_WIDTH, icon(symbol));
    name.left = true;
    name.inset = TEXT_INSET;
    name
}

fn separator(before: usize, y: u32, mark: &str) -> Button {
    let x = unit_area(before).x - COLON_WIDTH;
    inert(x, y, COLON_WIDTH, label(mark))
}

fn countdown_labels(alarmed: bool) -> [Button; 3] {
    let mut labels = [
        name(ROWS_Y, Icon::Hourglass),
        separator(1, ROWS_Y, ":"),
        separator(LAST_UNIT, ROWS_Y, ":"),
    ];
    for label in &mut labels {
        label.danger = Fade::at(alarmed);
    }
    labels
}

fn start_symbol(running: bool) -> Element {
    icon(if running { Icon::Pause } else { Icon::Play })
}

impl Coral {
    fn stopwatch_readout(&self) -> Vec<Button> {
        let stopwatch = &self.timing.stopwatch;
        let (banked, since) = stopwatch.parts();
        let elapsed = stopwatch.elapsed(since_boot());
        let hours = elapsed >= HOUR;
        let seconds = elapsed.as_secs();
        let last_mark = if hours { ":" } else { "." };
        let units = (0..=LAST_UNIT).map(|unit| {
            let area = Rect {
                y: STOPWATCH_Y,
                ..unit_area(unit)
            };
            let content = if !hours && unit == LAST_UNIT {
                Element::Elapsed(banked, since)
            } else {
                let shown = if hours { unit } else { unit + 1 };
                let value = units(seconds)[shown];
                Element::Counter(format!("{value:02}"), seconds)
            };
            let mut button = readable(area, content);
            button.state.disabled = true;
            button
        });
        let labels = [
            name(STOPWATCH_Y, Icon::Stopwatch),
            separator(1, STOPWATCH_Y, ":"),
            separator(LAST_UNIT, STOPWATCH_Y, last_mark),
        ];
        labels.into_iter().chain(units).collect()
    }

    fn countdown_unit(&self, unit: usize) -> (Button, Action) {
        let countdown = &self.timing.countdown;
        let entry = self.calendar.entry.as_ref();
        let total = entry.map_or_else(
            || countdown.seconds_left(since_boot()),
            |entry| entry.length().as_secs(),
        );
        let text = Element::Counter(format!("{:02}", units(total)[unit]), total);
        let mut button = readable(unit_area(unit), text);
        button.state.disabled = countdown.started();
        button.danger = Fade::at(countdown.finished(since_boot()));
        if entry.is_some_and(|entry| entry.unit == unit) {
            button.state.show_active();
            button.editing = true;
        }
        (button, Action::EnterDuration(unit))
    }

    pub(super) fn timing_controls(&self) -> Vec<(Button, Action)> {
        let countdown = &self.timing.countdown;
        let stopwatch = &self.timing.stopwatch;
        let shortenable = countdown.can_shorten(MINUTE, since_boot());
        let lengthenable = countdown.can_lengthen(since_boot());
        let shorter = control(SHORTER_X, ROWS_Y, icon(Icon::Minus), shortenable);
        let longer = control(LONGER_X, ROWS_Y, icon(Icon::Plus), lengthenable);
        let rewind = restart(ROWS_Y, countdown.started());
        let finished = countdown.finished(since_boot());
        let symbol = start_symbol(countdown.running());
        let run = control(START_X, ROWS_Y, symbol, true);
        let clear = restart(STOPWATCH_Y, stopwatch.started());
        let resumable = stopwatch.running() || !stopwatch.full(since_boot());
        let time_it = control(
            START_X,
            STOPWATCH_Y,
            start_symbol(stopwatch.running()),
            resumable,
        );
        let mut controls = vec![(shorter, Action::StepDuration(-1))];
        controls.extend((0..=LAST_UNIT).map(|unit| self.countdown_unit(unit)));
        controls.extend([
            (longer, Action::StepDuration(1)),
            (rewind, Action::ResetCountdown),
            (run, Action::ToggleCountdown),
            (clear, Action::ResetStopwatch),
            (time_it, Action::ToggleStopwatch),
        ]);
        let labels = countdown_labels(finished).into_iter();
        let readouts = labels.chain(self.stopwatch_readout());
        controls.extend(readouts.map(|button| (button, Action::Readout)));
        controls
    }

    pub(super) fn keep_entry(&mut self) {
        if let Some(entry) = self.calendar.entry.take() {
            self.timing.countdown.set_length(entry.length());
        }
    }

    pub fn step_duration(&mut self, qh: &QueueHandle<Self>, minutes: i32) {
        self.keep_entry();
        let seconds = i64::from(minutes) * UNIT_SECONDS[MINUTES] as i64;
        self.timing.countdown.step(seconds, since_boot());
        self.hush_countdown(qh);
        self.timing_changed(qh);
    }

    pub(super) fn wind_unit(&mut self, qh: &QueueHandle<Self>, unit: usize, by: i64) {
        if self.timing.countdown.started() {
            return;
        }
        self.keep_entry();
        let seconds = by * UNIT_SECONDS[unit] as i64;
        self.timing.countdown.step(seconds, since_boot());
        self.refresh_calendar(qh);
    }

    pub fn select_unit(&mut self, qh: &QueueHandle<Self>, unit: usize) {
        if self.timing.countdown.started() {
            return;
        }
        let length = self.timing.countdown.length();
        let entry = self
            .calendar
            .entry
            .get_or_insert_with(|| Entry::new(length, unit));
        entry.select(unit);
        self.refresh_calendar(qh);
    }

    pub fn toggle_countdown(&mut self, qh: &QueueHandle<Self>) {
        self.keep_entry();
        self.timing.countdown.toggle(since_boot());
        self.hush_countdown(qh);
        self.timing_changed(qh);
    }

    pub fn reset_countdown(&mut self, qh: &QueueHandle<Self>) {
        self.keep_entry();
        self.timing.countdown.reset();
        self.hush_countdown(qh);
        self.timing_changed(qh);
    }

    pub fn start_countdown(&mut self, qh: &QueueHandle<Self>, length: Duration) {
        self.calendar.entry = None;
        self.timing.countdown.start(length, since_boot());
        self.hush_countdown(qh);
        self.timing_changed(qh);
    }

    fn hush_countdown(&mut self, qh: &QueueHandle<Self>) {
        self.retire_osd(qh, Notice::TimerFinished.kind());
    }

    pub fn toggle_stopwatch(&mut self, qh: &QueueHandle<Self>) {
        self.keep_entry();
        self.timing.stopwatch.toggle(since_boot());
        self.timing_changed(qh);
    }

    pub fn reset_stopwatch(&mut self, qh: &QueueHandle<Self>) {
        self.keep_entry();
        self.timing.stopwatch.reset();
        self.timing_changed(qh);
    }

    pub fn entering_duration(&self) -> bool {
        self.calendar.entry.is_some()
    }

    pub fn enter_duration(&mut self, qh: &QueueHandle<Self>, edit: Edit, serial: u32) {
        let Some(entry) = &mut self.calendar.entry else {
            return;
        };
        let key = match edit {
            Edit::Insert(c) => {
                if let Some(digit) = c.to_digit(10) {
                    entry.type_digit(digit.into());
                }
                None
            }
            Edit::Backspace | Edit::Delete | Edit::DeleteWord | Edit::Clear => {
                entry.clear();
                None
            }
            Edit::Left(_) => {
                entry.select(entry.unit.saturating_sub(1));
                None
            }
            Edit::Right(_) => {
                entry.select(entry.unit + 1);
                None
            }
            Edit::Home(_) => {
                entry.select(0);
                None
            }
            Edit::End(_) => {
                entry.select(LAST_UNIT);
                None
            }
            Edit::Up => {
                entry.step(1);
                None
            }
            Edit::Down => {
                entry.step(-1);
                None
            }
            Edit::Cancel => {
                self.calendar.entry = None;
                None
            }
            Edit::Submit => return self.submit_duration(qh),
            Edit::NextTab => Some(Key::Next),
            Edit::PreviousTab => Some(Key::Previous),
            Edit::PageUp => Some(Key::PageUp),
            Edit::PageDown => Some(Key::PageDown),
            _ => return,
        };
        let Some(key) = key else {
            self.refresh_calendar(qh);
            return;
        };
        self.keep_entry();
        self.refresh_calendar(qh);
        self.key(qh, key, serial);
    }

    fn submit_duration(&mut self, qh: &QueueHandle<Self>) {
        let entry = self.calendar.entry.as_ref();
        if entry.is_some_and(|entry| entry.length().is_zero()) {
            self.calendar.entry = None;
            self.refresh_calendar(qh);
            return;
        }
        self.toggle_countdown(qh);
    }

    pub(super) fn unit_under_pointer(&self) -> Option<usize> {
        let (x, y) = self.popup.as_ref()?.content.pointer?;
        (0..=LAST_UNIT).find(|&unit| unit_area(unit).contains(x, y))
    }

    pub(super) fn settle_focus(&mut self, qh: &QueueHandle<Self>) {
        let selected = self.calendar.entry.as_ref().map(|entry| entry.unit);
        let finished = self.timing.countdown.finished(since_boot());
        let Some(open) = &mut self.popup else {
            return;
        };
        let Some(focused) = open.content.focus() else {
            return;
        };
        let wanted = match selected {
            Some(unit) => Action::EnterDuration(unit),
            None if !open.content.items[focused].state.disabled => return,
            None if open.actions[focused] == Action::ResetStopwatch => Action::ToggleStopwatch,
            None if open.actions[focused] == Action::ToggleStopwatch => Action::ResetStopwatch,
            None if finished => Action::ResetCountdown,
            None => Action::ToggleCountdown,
        };
        let next = open.actions.iter().position(|action| *action == wanted);
        open.content.set_focus(next);
        self.draw_popup(qh);
    }

    fn timing_changed(&mut self, qh: &QueueHandle<Self>) {
        if self.timing.countdown.finish(since_boot()) {
            self.show_osd(qh, Notice::TimerFinished);
        }
        self.timing.stopwatch.stop_if_full(since_boot());
        self.schedule_tick(qh);
        self.show_meters(qh);
        self.refresh_calendar(qh);
    }

    fn schedule_tick(&mut self, qh: &QueueHandle<Self>) {
        if let Some(tick) = self.timing.tick.take() {
            self.handle.remove(tick);
        }
        let now = since_boot();
        let countdown = self.timing.countdown.next_change(now);
        let stopwatch = self.timing.stopwatch.next_change(now);
        let Some(wait) = countdown.into_iter().chain(stopwatch).min() else {
            return;
        };
        let qh = qh.clone();
        let timer = Timer::from_duration(wait);
        let added = self.handle.insert_source(timer, move |_, _, coral| {
            coral.timing.tick = None;
            coral.timing_changed(&qh);
            TimeoutAction::Drop
        });
        self.timing.tick = added.ok();
    }

    fn show_meters(&mut self, qh: &QueueHandle<Self>) {
        let readouts = self.timing.readouts();
        self.timing.meters.update(readouts, &mut self.assets.text);
        for index in 0..self.bars.len() {
            self.draw(qh, index);
        }
    }
}
