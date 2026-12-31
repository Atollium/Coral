pub mod toast;

use std::{collections::HashMap, path::PathBuf, time::Instant};

use smithay_client_toolkit::{
    reexports::{
        calloop::{
            timer::{TimeoutAction, Timer},
            RegistrationToken,
        },
        client::QueueHandle,
    },
    shell::wlr_layer::Anchor,
};

use crate::{
    app::Coral,
    popup::{Action, Kind},
    services::{
        apps,
        notifications::{Control, Event, Note, Reason},
        obex,
    },
    ui::{
        button,
        button::Button,
        icon::Icon,
        layout::{icon, label, Element},
        popup::{Key, Popup},
        sheet::{Scroll, Sheet, LISTED, NAME},
        state::Fade,
        theme,
    },
};

const KEPT: usize = 50;
const SHOWN: usize = 3;
const LASTS: std::time::Duration = std::time::Duration::from_secs(5);
const TITLE: u32 = NAME - theme::CONTROL_S;

struct Entry {
    note: Note,
    picture: Option<PathBuf>,
}

pub struct Widget {
    control: Control,
    entries: Vec<Entry>,
    shown: Vec<u32>,
    timers: HashMap<u32, RegistrationToken>,
    quiet: bool,
    unread: bool,
    hovered: bool,
    scroll: Scroll,
}

impl Widget {
    fn new(control: Control) -> Self {
        Self {
            control,
            entries: Vec::new(),
            shown: Vec::new(),
            timers: HashMap::new(),
            quiet: false,
            unread: false,
            hovered: false,
            scroll: Scroll::default(),
        }
    }

    pub fn quiet(&self) -> bool {
        self.quiet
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

fn title(note: &Note) -> &str {
    if note.summary.is_empty() {
        &note.app
    } else {
        &note.summary
    }
}

impl Coral {
    pub fn show_bell(&mut self, index: usize) {
        let slot = &mut self.bars[index].bell;
        let Some(widget) = &self.notifications else {
            *slot = None;
            return;
        };
        let symbol = if widget.quiet {
            Icon::BellOff
        } else {
            Icon::Bell
        };
        let y = (theme::BAR_HEIGHT - button::TILE) / 2;
        let button = slot.get_or_insert_with(|| Button::tile(0, y, icon(symbol)));
        button.content = icon(symbol);
        button.badge = Some(Icon::Dot);
        button.badged.set(widget.unread, Instant::now());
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
            Event::Withdrawn(id) => return self.remove_note(qh, id, Reason::Withdrawn),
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
        widget.entries.retain(|entry| entry.note.id != id);
        widget.entries.insert(0, Entry { note, picture });
        let mut dropped = Vec::new();
        for old in widget.entries.drain(KEPT.min(widget.entries.len())..) {
            widget.control.closed(old.note.id, Reason::Expired);
            dropped.push(old.note.id);
        }
        widget.unread |= !browsing;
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
        self.update_toast(qh);
        self.refresh_notification_panel(qh);
    }

    fn disarm(&mut self, id: u32) {
        let timer = self
            .notifications
            .as_mut()
            .and_then(|widget| widget.timers.remove(&id));
        if let Some(timer) = timer {
            self.handle.remove(timer);
        }
    }

    fn arm(&mut self, qh: &QueueHandle<Self>, id: u32) {
        self.disarm(id);
        let waits = self.notifications.as_ref().is_some_and(|widget| {
            !widget.hovered && widget.entry(id).is_some_and(|entry| !entry.note.stays)
        });
        if !waits {
            return;
        }
        let qh = qh.clone();
        let timer = self
            .handle
            .insert_source(Timer::from_duration(LASTS), move |_, _, coral| {
                if let Some(widget) = &mut coral.notifications {
                    widget.timers.remove(&id);
                    widget.shown.retain(|&shown| shown != id);
                }
                coral.update_toast(&qh);
                TimeoutAction::Drop
            });
        if let (Ok(timer), Some(widget)) = (timer, &mut self.notifications) {
            widget.timers.insert(id, timer);
        }
    }

    pub fn hover_toasts(&mut self, qh: &QueueHandle<Self>, hovered: bool) {
        let Some(widget) = &mut self.notifications else {
            return;
        };
        if widget.hovered == hovered {
            return;
        }
        widget.hovered = hovered;
        for id in widget.shown.clone() {
            if hovered {
                self.disarm(id);
            } else {
                self.arm(qh, id);
            }
        }
    }

    fn remove_note(&mut self, qh: &QueueHandle<Self>, id: u32, reason: Reason) {
        self.disarm(id);
        let Some(widget) = &mut self.notifications else {
            return;
        };
        if widget.entry(id).is_none() {
            return;
        }
        widget.entries.retain(|entry| entry.note.id != id);
        widget.shown.retain(|&shown| shown != id);
        widget.unread &= !widget.entries.is_empty();
        widget.scroll.clamp(widget.entries.len());
        widget.control.closed(id, reason);
        self.update_toast(qh);
        self.refresh_notification_panel(qh);
        self.update_bells(qh);
    }

    pub fn open_note(&mut self, qh: &QueueHandle<Self>, id: u32) -> bool {
        let has_default = self
            .notifications
            .as_ref()
            .and_then(|widget| widget.entry(id))
            .is_some_and(|entry| entry.note.actions.iter().any(|(key, _)| key == "default"));
        if has_default {
            self.invoke_note(qh, id, "default");
        } else {
            self.dismiss_note(qh, id);
        }
        has_default
    }

    fn invoke_note(&mut self, qh: &QueueHandle<Self>, id: u32, action: &str) {
        if let Some(widget) = &self.notifications {
            widget.control.invoke(id, action);
        }
        self.dismiss_note(qh, id);
    }

    pub fn dismiss_note(&mut self, qh: &QueueHandle<Self>, id: u32) {
        self.remove_note(qh, id, Reason::Dismissed);
    }

    pub fn clear_notes(&mut self, qh: &QueueHandle<Self>) {
        let Some(widget) = &mut self.notifications else {
            return;
        };
        for entry in widget.entries.drain(..) {
            widget.control.closed(entry.note.id, Reason::Dismissed);
        }
        widget.unread = false;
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
        self.update_toast(qh);
        self.refresh_notification_panel(qh);
        self.update_bells(qh);
    }

    pub fn read_notes(&mut self, qh: &QueueHandle<Self>) {
        let Some(widget) = &mut self.notifications else {
            return;
        };
        widget.unread = false;
        widget.hovered = false;
        for id in std::mem::take(&mut widget.shown) {
            self.disarm(id);
        }
        self.update_toast(qh);
        self.update_bells(qh);
    }

    pub fn rewind_notes(&mut self) {
        if let Some(widget) = &mut self.notifications {
            widget.scroll = Scroll::default();
        }
    }

    pub fn notification_panel(&mut self) -> Option<(Popup, Vec<Action>)> {
        let widget = self.notifications.as_ref()?;
        let text = &mut self.assets.text;
        let mut sheet: Sheet<Action> = Sheet::new();
        let row = sheet.push(label("Do not disturb"), theme::CONTROL, Action::ToggleQuiet);
        row.switch = Some(Fade::at(widget.quiet));
        sheet.head();
        if widget.entries.is_empty() {
            sheet.notice(text, "No notifications", theme::CONTROL);
        } else {
            sheet.start_list(widget.scroll.first);
            for entry in widget.entries.iter().skip(widget.scroll.first).take(LISTED) {
                let id = entry.note.id;
                let mut lines = vec![label(&text.truncate(title(&entry.note), TITLE))];
                if !entry.note.body.is_empty() {
                    let body = entry.note.body.replace('\n', " ");
                    let body = text.truncate_at(&body, TITLE, theme::CAPTION_MUTED);
                    lines.push(Element::Caption(body));
                }
                let content = Element::Row(vec![
                    Element::Image(entry.picture.clone(), theme::ICON_L),
                    Element::Stack(lines),
                ]);
                sheet.push(content, theme::ROW, Action::ReadNote(id));
                sheet.corner(Icon::Close, Action::DismissNote(id));
            }
            sheet.end_list();
            sheet.divide();
            sheet.action(Icon::Forget, "Clear all", Action::ClearNotes);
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
        if widget.scroll.wheel(amount, widget.entries.len()) {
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
        if widget.scroll.key(key, ends, widget.entries.len(), |_| true) {
            self.refresh_notification_panel(qh);
        }
    }
}
