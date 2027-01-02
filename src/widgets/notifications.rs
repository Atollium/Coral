pub mod toast;

use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

use jiff::ZonedDateTime;
use smithay_client_toolkit::{
    activation::{ActivationHandler, RequestDataExt},
    delegate_activation,
    reexports::{
        calloop::{
            timer::{TimeoutAction, Timer},
            RegistrationToken,
        },
        client::{
            protocol::{wl_seat, wl_surface},
            QueueHandle,
        },
    },
    shell::wlr_layer::Anchor,
};

use crate::{
    app::Coral,
    popup::{bell_name, Action, Kind, Tool},
    services::{
        apps,
        notifications::{Control, Event, Note, Reason},
        obex,
    },
    ui::{
        button::Button,
        icon::Icon,
        layout::{icon, label, parted, Element},
        popup::{Key, Popup},
        sheet::{Scroll, Sheet, LISTED, NAME},
        state::Fade,
        text::Text,
        theme,
    },
    widgets::clock,
};

const KEPT: usize = 50;
const SHOWN: usize = 3;
const LASTS: Duration = Duration::from_secs(5);
const PANEL: u32 = 640;
const TITLE: u32 = NAME - theme::CONTROL_S;
const RULED: u32 = 2 * theme::SPACE_S + theme::DIVIDER;

struct Entry {
    note: Note,
    picture: Option<PathBuf>,
    at: ZonedDateTime,
}

struct Countdown {
    left: Duration,
    since: Option<Instant>,
    timer: Option<RegistrationToken>,
    held: Fade,
}

impl Countdown {
    fn remaining(&self, now: Instant) -> Duration {
        self.since.map_or(self.left, |since| {
            self.left
                .saturating_sub(now.saturating_duration_since(since))
        })
    }
}

pub struct Invocation {
    seat: wl_seat::WlSeat,
    serial: u32,
    surface: wl_surface::WlSurface,
    id: u32,
    action: String,
}

impl RequestDataExt for Invocation {
    fn app_id(&self) -> Option<&str> {
        None
    }

    fn seat_and_serial(&self) -> Option<(&wl_seat::WlSeat, u32)> {
        Some((&self.seat, self.serial))
    }

    fn surface(&self) -> Option<&wl_surface::WlSurface> {
        Some(&self.surface)
    }
}

impl ActivationHandler for Coral {
    type RequestData = Invocation;

    fn new_token(&mut self, token: String, data: &Invocation) {
        if let Some(widget) = &self.notifications {
            widget.control.activation(data.id, &token);
            widget.control.invoke(data.id, &data.action);
            widget.control.closed(data.id, Reason::Dismissed);
        }
    }
}

delegate_activation!(Coral, Invocation);

pub type Click = Option<(wl_surface::WlSurface, u32)>;

pub struct Widget {
    control: Control,
    entries: Vec<Entry>,
    shown: Vec<u32>,
    countdowns: HashMap<u32, Countdown>,
    quiet: bool,
    unread: bool,
    clearing: bool,
    hovered: Option<u32>,
    scroll: Scroll,
}

impl Widget {
    fn new(control: Control) -> Self {
        Self {
            control,
            entries: Vec::new(),
            shown: Vec::new(),
            countdowns: HashMap::new(),
            quiet: false,
            unread: false,
            clearing: false,
            hovered: None,
            scroll: Scroll::default(),
        }
    }

    pub fn quiet(&self) -> bool {
        self.quiet
    }

    fn history(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|entry| !entry.note.transient)
    }

    fn entry(&self, id: u32) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.note.id == id)
    }
}

fn picture(note: &Note) -> Option<PathBuf> {
    if let Some(path) = obex::local(&note.image) {
        return Some(path);
    }
    if note.image.starts_with('/') {
        return Some(PathBuf::from(&note.image));
    }
    [
        Some(note.image.as_str()),
        note.entry.as_deref(),
        Some(note.app.as_str()),
    ]
    .into_iter()
    .flatten()
    .filter(|name| !name.is_empty())
    .find_map(|name| apps::info(name).icon)
}

fn stamp(at: &ZonedDateTime) -> String {
    if at.date() == ZonedDateTime::now().date() {
        clock::hours_and_minutes(at)
    } else {
        at.strftime("%-d %b").to_string()
    }
}

fn about(text: &mut Text, entry: &Entry) -> Element {
    let mut parts = vec![Element::Caption(stamp(&entry.at))];
    if entry.note.critical {
        parts.push(Element::Rule);
        parts.push(Element::Alert("Critical".into(), theme::CAPTION));
    }
    if !entry.note.body.is_empty() {
        let lead = Element::Row(parts.clone()).size(text).0;
        let room = TITLE.saturating_sub(lead + RULED);
        let body = entry.note.body.replace('\n', " ");
        parts.push(Element::Rule);
        parts.push(Element::Detail(text.truncate_at(
            &body,
            room,
            theme::CAPTION,
        )));
    }
    Element::Row(parts)
}

fn title(note: &Note) -> &str {
    if note.summary.is_empty() {
        &note.app
    } else {
        &note.summary
    }
}

impl Coral {
    pub fn show_bell(&mut self, index: usize) {
        let widget = self.notifications.as_ref();
        let quiet = widget.is_some_and(Widget::quiet);
        let unread = widget.is_some_and(|widget| widget.unread);
        let slot = &mut self.bars[index].bell;
        let symbol = if quiet { Icon::BellOff } else { Icon::Bell };
        let button = slot.get_or_insert_with(|| Button::tray(0, icon(symbol)));
        button.content = icon(symbol);
        button.badge = Some(Icon::Dot);
        button.badged.set(unread, Instant::now());
    }

    fn update_bells(&mut self, qh: &QueueHandle<Self>) {
        for index in 0..self.bars.len() {
            self.show_bell(index);
            self.update_taskbar(index);
            self.draw(qh, index);
        }
    }

    fn browsing_notes(&self) -> bool {
        self.popup
            .as_ref()
            .is_some_and(|open| open.kind == Kind::Notifications)
    }

    pub fn notified(&mut self, qh: &QueueHandle<Self>, event: Event) {
        match event {
            Event::Ready(control) => self.notifications = Some(Widget::new(control)),
            Event::Posted(note) => self.post(qh, note),
            Event::Withdrawn(id) => return self.remove_note(qh, id, Some(Reason::Withdrawn)),
            Event::Lost => {
                self.notifications = None;
                self.toast = None;
                if self.browsing_notes() {
                    self.close_popup(qh);
                }
            }
        }
        self.update_bells(qh);
    }

    fn post(&mut self, qh: &QueueHandle<Self>, note: Note) {
        let browsing = self.browsing_notes();
        let Some(widget) = &mut self.notifications else {
            return;
        };
        let id = note.id;
        let popping = !browsing && (!widget.quiet || note.critical);
        let picture = picture(&note);
        let lasting = !note.transient;
        widget.entries.retain(|entry| entry.note.id != id);
        widget.entries.insert(
            0,
            Entry {
                note,
                picture,
                at: ZonedDateTime::now(),
            },
        );
        let mut dropped = Vec::new();
        for old in widget.entries.drain(KEPT.min(widget.entries.len())..) {
            widget.control.closed(old.note.id, Reason::Expired);
            dropped.push(old.note.id);
        }
        widget.unread |= !browsing && lasting;
        if popping && !widget.shown.contains(&id) {
            widget.shown.insert(0, id);
            dropped.extend(widget.shown.drain(SHOWN.min(widget.shown.len())..));
        }
        widget.shown.retain(|shown| !dropped.contains(shown));
        for old in dropped {
            self.disarm(old);
        }
        if popping {
            self.arm(qh, id);
        }
        self.sweep();
        self.update_toast(qh);
        self.refresh_notification_panel(qh);
    }

    fn sweep(&mut self) {
        let Some(widget) = &mut self.notifications else {
            return;
        };
        let (shown, control) = (&widget.shown, &widget.control);
        widget.entries.retain(|entry| {
            let gone = entry.note.transient && !shown.contains(&entry.note.id);
            if gone {
                control.closed(entry.note.id, Reason::Expired);
            }
            !gone
        });
    }

    fn disarm(&mut self, id: u32) {
        let timer = self
            .notifications
            .as_mut()
            .and_then(|widget| widget.countdowns.remove(&id))
            .and_then(|countdown| countdown.timer);
        if let Some(timer) = timer {
            self.handle.remove(timer);
        }
    }

    fn arm(&mut self, qh: &QueueHandle<Self>, id: u32) {
        self.disarm(id);
        let Some(widget) = &mut self.notifications else {
            return;
        };
        if widget.entry(id).is_none_or(|entry| entry.note.stays) {
            return;
        }
        let hovered = widget.hovered == Some(id);
        widget.countdowns.insert(
            id,
            Countdown {
                left: LASTS,
                since: None,
                timer: None,
                held: Fade::at(hovered),
            },
        );
        if !hovered {
            self.run_countdown(qh, id);
        }
    }

    fn run_countdown(&mut self, qh: &QueueHandle<Self>, id: u32) {
        let Some(countdown) = self
            .notifications
            .as_mut()
            .and_then(|widget| widget.countdowns.get_mut(&id))
            .filter(|countdown| countdown.since.is_none())
        else {
            return;
        };
        let qh = qh.clone();
        let timer = Timer::from_duration(countdown.left);
        let added = self.handle.insert_source(timer, move |_, _, coral| {
            if let Some(widget) = &mut coral.notifications {
                widget.countdowns.remove(&id);
                widget.shown.retain(|&shown| shown != id);
            }
            coral.sweep();
            coral.update_toast(&qh);
            TimeoutAction::Drop
        });
        let now = Instant::now();
        countdown.since = Some(now);
        countdown.timer = added.ok();
        countdown.held.set(false, now);
    }

    fn pause_countdown(&mut self, id: u32) {
        let Some(countdown) = self
            .notifications
            .as_mut()
            .and_then(|widget| widget.countdowns.get_mut(&id))
            .filter(|countdown| countdown.since.is_some())
        else {
            return;
        };
        let now = Instant::now();
        countdown.left = countdown.remaining(now);
        countdown.since = None;
        countdown.held.set(true, now);
        if let Some(timer) = countdown.timer.take() {
            self.handle.remove(timer);
        }
    }

    fn hover_toast(&mut self, qh: &QueueHandle<Self>, over: Option<u32>) {
        let Some(widget) = &mut self.notifications else {
            return;
        };
        if widget.hovered == over {
            return;
        }
        let before = std::mem::replace(&mut widget.hovered, over);
        if let Some(id) = before {
            self.run_countdown(qh, id);
        }
        if let Some(id) = over {
            self.pause_countdown(id);
        }
    }

    fn remove_note(&mut self, qh: &QueueHandle<Self>, id: u32, reason: Option<Reason>) {
        self.disarm(id);
        let Some(widget) = &mut self.notifications else {
            return;
        };
        if widget.entry(id).is_none() {
            return;
        }
        widget.entries.retain(|entry| entry.note.id != id);
        widget.shown.retain(|&shown| shown != id);
        let count = widget.history().count();
        widget.unread &= count > 0;
        widget.scroll.clamp(count);
        if let Some(reason) = reason {
            widget.control.closed(id, reason);
        }
        self.update_toast(qh);
        self.refresh_notification_panel(qh);
        self.update_bells(qh);
    }

    pub fn open_note(&mut self, qh: &QueueHandle<Self>, id: u32, click: Click) -> bool {
        let has_default = self
            .notifications
            .as_ref()
            .and_then(|widget| widget.entry(id))
            .is_some_and(|entry| entry.note.actions.iter().any(|(key, _)| key == "default"));
        if has_default {
            self.invoke_note(qh, id, "default", click);
        } else {
            self.dismiss_note(qh, id);
        }
        has_default
    }

    pub fn invoke_note(&mut self, qh: &QueueHandle<Self>, id: u32, action: &str, click: Click) {
        if let (Some(activation), Some((surface, serial)), Some(seat)) =
            (&self.activation, click, &self.seat)
        {
            let invocation = Invocation {
                seat: seat.clone(),
                serial,
                surface,
                id,
                action: action.into(),
            };
            activation.request_token_with_data(qh, invocation);
            self.remove_note(qh, id, None);
        } else {
            if let Some(widget) = &self.notifications {
                widget.control.invoke(id, action);
            }
            self.dismiss_note(qh, id);
        }
    }

    pub fn dismiss_note(&mut self, qh: &QueueHandle<Self>, id: u32) {
        self.remove_note(qh, id, Some(Reason::Dismissed));
    }

    pub fn clear_notes(&mut self, qh: &QueueHandle<Self>) {
        let Some(widget) = &mut self.notifications else {
            return;
        };
        for entry in widget.entries.drain(..) {
            widget.control.closed(entry.note.id, Reason::Dismissed);
        }
        widget.unread = false;
        widget.clearing = false;
        widget.scroll = Scroll::default();
        for id in std::mem::take(&mut widget.shown) {
            self.disarm(id);
        }
        self.update_toast(qh);
        self.refresh_notification_panel(qh);
        self.update_bells(qh);
    }

    pub fn toggle_quiet(&mut self, qh: &QueueHandle<Self>) {
        let Some(widget) = &mut self.notifications else {
            return;
        };
        widget.quiet = !widget.quiet;
        let named = bell_name(widget.quiet);
        let mut hushed = Vec::new();
        if widget.quiet {
            let entries = &widget.entries;
            widget.shown.retain(|&id| {
                let critical = entries
                    .iter()
                    .any(|entry| entry.note.id == id && entry.note.critical);
                if !critical {
                    hushed.push(id);
                }
                critical
            });
        }
        for id in hushed {
            self.disarm(id);
        }
        self.sweep();
        self.update_toast(qh);
        self.refresh_notification_panel(qh);
        self.update_bells(qh);
        self.retitle_tip(qh, Tool::Notifications, Some(parted(named)));
    }

    pub fn read_notes(&mut self, qh: &QueueHandle<Self>) {
        let Some(widget) = &mut self.notifications else {
            return;
        };
        widget.unread = false;
        widget.hovered = None;
        for id in std::mem::take(&mut widget.shown) {
            self.disarm(id);
        }
        self.sweep();
        self.update_toast(qh);
        self.update_bells(qh);
    }

    pub fn rewind_notes(&mut self) {
        if let Some(widget) = &mut self.notifications {
            widget.scroll = Scroll::default();
            widget.clearing = false;
        }
    }

    pub fn ask_to_clear(&mut self, qh: &QueueHandle<Self>, clearing: bool) {
        let Some(widget) = &mut self.notifications else {
            return;
        };
        widget.clearing = clearing;
        if !self.browsing_notes() {
            return;
        }
        if let Some((content, actions)) = self.notification_panel() {
            let side = if clearing { 1.0 } else { -1.0 };
            self.replace_panel(qh, content, actions, side);
        }
    }

    pub fn notification_back(&mut self, qh: &QueueHandle<Self>) -> bool {
        let clearing = self
            .notifications
            .as_ref()
            .is_some_and(|widget| widget.clearing);
        if !clearing || !self.browsing_notes() {
            return false;
        }
        self.ask_to_clear(qh, false);
        true
    }

    fn unavailable_panel(&mut self) -> (Popup, Vec<Action>) {
        let mut sheet = Sheet::<Action>::new().tall(PANEL);
        sheet.title("Notifications");
        let reason = "Another notification app may be open";
        sheet.notice(&mut self.assets.text, reason, theme::CONTROL);
        sheet.finish(self.edge == Anchor::TOP)
    }

    pub fn notification_panel(&mut self) -> Option<(Popup, Vec<Action>)> {
        let Some(widget) = self.notifications.as_mut() else {
            return Some(self.unavailable_panel());
        };
        let remembered = widget.history().next().is_some();
        widget.clearing &= remembered;
        let text = &mut self.assets.text;
        let mut sheet = Sheet::<Action>::new().tall(PANEL);
        if widget.clearing {
            sheet.heading(text, "Notifications", Action::AskToClear(false));
            let warning = "All notifications will be removed.";
            sheet.fact(text, warning, theme::CONTROL);
            let clear = sheet.action(Icon::Forget, "Clear all", Action::ClearNotes);
            clear.danger = Fade::at(true);
            sheet.action(Icon::Close, "Cancel", Action::AskToClear(false));
            return Some(sheet.finish(self.edge == Anchor::TOP));
        }
        let heading = Element::Title("Do not disturb".into());
        let row = sheet.push(heading, theme::CONTROL, Action::ToggleQuiet);
        row.switch = Some(Fade::at(widget.quiet));
        sheet.head();
        if widget.history().next().is_none() {
            sheet.notice(text, "No notifications", theme::CONTROL);
        } else {
            sheet.section("History");
            sheet.start_list(widget.scroll.first);
            sheet.scrollable(widget.history().count());
            for entry in widget.history().skip(widget.scroll.first).take(LISTED) {
                let id = entry.note.id;
                let mut lines = vec![label(&text.truncate(title(&entry.note), TITLE))];
                lines.push(about(text, entry));
                let content = Element::Row(vec![
                    Element::Image(entry.picture.clone(), theme::ICON_L),
                    Element::Stack(lines),
                ]);
                let row = sheet.push(content, theme::ROW, Action::ReadNote(id));
                row.critical = entry.note.critical;
                sheet.corner(Icon::Close, Action::DismissNote(id));
                let choices = entry
                    .note
                    .actions
                    .iter()
                    .filter(|(key, _)| key != "default")
                    .take(toast::CHOICES)
                    .map(|(key, name)| (name.as_str(), Action::InvokeNote(id, key.clone())))
                    .collect();
                sheet.choices(text, choices);
            }
            sheet.end_list();
            sheet.divide();
            let ask = Action::AskToClear(true);
            sheet.action(Icon::Forget, "Clear all", ask).warns = true;
        }
        Some(sheet.finish(self.edge == Anchor::TOP))
    }

    pub fn refresh_notification_panel(&mut self, qh: &QueueHandle<Self>) {
        if !self.browsing_notes() {
            return;
        }
        match self.notification_panel() {
            Some((content, actions)) => self.replace_panel(qh, content, actions, 0.0),
            None => self.close_popup(qh),
        }
    }

    pub fn scroll_notes(&mut self, qh: &QueueHandle<Self>, amount: f64) {
        let Some(widget) = &mut self.notifications else {
            return;
        };
        let count = widget.history().count();
        if widget.scroll.wheel(amount, count) {
            self.refresh_notification_panel(qh);
        }
    }

    pub fn scroll_notes_for_key(&mut self, qh: &QueueHandle<Self>, key: Key) {
        let (Some(open), Some(widget)) = (&self.popup, &mut self.notifications) else {
            return;
        };
        if open.kind != Kind::Notifications {
            return;
        }
        let (Some(focus), Some(list)) = (open.content.focus(), &open.content.list) else {
            return;
        };
        let ends = (focus == list.items.start, focus + 1 == list.items.end);
        let count = widget.history().count();
        if widget.scroll.key(key, ends, count, |_| true) {
            self.refresh_notification_panel(qh);
        }
    }
}
