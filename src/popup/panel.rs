use std::time::Instant;

use smithay_client_toolkit::reexports::client::QueueHandle;

use crate::{
    app::Coral,
    popup::{Action, Kind},
    ui::{
        motion,
        popup::{Key, Popup},
        state::{Fade, Input},
        text_input::{Edit, TextInput},
        theme,
    },
};

impl Coral {
    pub fn replace_panel(
        &mut self,
        qh: &QueueHandle<Self>,
        mut content: Popup,
        actions: Vec<Action>,
        side: f32,
    ) {
        let now = Instant::now();
        let Some(open) = &mut self.popup else {
            return;
        };
        let focused = open.content.focus().map(|i| open.actions[i].clone());
        let opening = open.appear.animating(now);
        content.scrollbar.follow(open.content.scrollbar, now);
        let moving = side == 0.0 && !opening;
        let scrolled = match (&open.content.list, &content.list) {
            (Some(old), Some(new)) if moving => {
                let rows = new.first as f32 - old.first as f32;
                let first = content.items.get(new.items.start);
                let height = first.map_or(theme::ROW, |row| row.area().height);
                let by = rows * (height + theme::ROW_GAP) as f32;
                let fits = by.abs() <= (new.bottom - new.top) as f32;
                if fits {
                    by
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        let resized =
            content.visible.map(|area| area.height) != open.content.visible.map(|area| area.height);
        if moving && content.paged.is_none() {
            for heading in &mut content.fixed {
                let shown = open.content.fixed.iter();
                let mut alike = shown.filter(|old| old.content == heading.content);
                if let Some(old) = alike.next() {
                    heading.glide_from(old.shown_y(now), motion::SLOW, now);
                }
            }
        }
        let informed = open.actions.iter().filter(|a| **a == Action::Nothing);
        let (informed, mut informing) = (informed.count(), 0);
        for (i, (item, action)) in content.items.iter_mut().zip(&actions).enumerate() {
            let listed = content.list.as_ref().is_some_and(|l| l.items.contains(&i));
            let length = if listed && !resized {
                motion::QUICK
            } else {
                motion::SLOW
            };
            let nth = actions[..i].iter().filter(|new| *new == action).count();
            let alike = open.actions.iter().enumerate();
            let found = alike.filter(|(_, old)| *old == action).nth(nth);
            let Some((at, _)) = found else {
                if listed && scrolled != 0.0 {
                    item.glide_from(item.area().y as f32 + scrolled, length, now);
                } else if moving {
                    item.arrive(now);
                }
                continue;
            };
            if *action == Action::Nothing {
                let shown = open.content.items.iter();
                let updated = shown
                    .filter(|_| side == 0.0)
                    .find(|old| item.content.updates(&old.content));
                if let Some(old) = updated {
                    item.carry(old, now);
                    informing += 1;
                    continue;
                }
                if moving && informing >= informed {
                    item.arrive(now);
                }
                informing += 1;
                continue;
            }
            let old = &mut open.content.items[at];
            item.carry(old, now);
            if moving {
                item.glide_from(old.shown_y(now), length, now);
            }
            if let (Some(switch), Some(mut kept)) = (item.switch, old.switch) {
                kept.set(switch == Fade::at(true), now);
                item.switch = Some(kept);
            }
        }
        if let (Some(list), true) = (&open.content.list, content.list.is_some() && side == 0.0) {
            let range = list.items.clone();
            let out = open.content.items.drain(range.clone());
            let gone = out
                .zip(&open.actions[range])
                .filter(|(_, action)| !actions.contains(action))
                .map(|(row, _)| row);
            let mut leaving: Vec<_> = gone.chain(open.content.leaving.drain(..)).collect();
            for row in &mut leaving {
                row.scroll_out(scrolled, now);
            }
            leaving.retain(|row| row.animating(now));
            content.leaving = leaving;
        }
        if let (Some(new), Some(mut old)) = (&mut content.field, open.content.field.take()) {
            old.set_y(new.area().y);
            *new = old;
        }
        if let Some(focused) = focused {
            let same = actions.iter().position(|action| *action == focused);
            let entry = content.entry().filter(|_| content.field.is_none());
            content.set_focus(same.or(entry));
        }
        if !opening {
            content.turn_from(&open.content, side, now);
        }
        if let Some((x, y)) = open.content.pointer {
            content.handle(Input::At(x, y));
        }
        open.content = content;
        open.actions = actions;
        self.draw_popup(qh);
    }

    pub fn field_value(&self, kind: &Kind) -> Option<&str> {
        let open = self.popup.as_ref().filter(|open| open.kind == *kind)?;
        Some(open.content.field.as_ref()?.value())
    }

    pub fn typing(&self) -> bool {
        self.popup
            .as_ref()
            .is_some_and(|open| open.content.field.is_some())
    }

    pub fn field_edit(&mut self, qh: &QueueHandle<Self>, edit: Edit) {
        if !self.typing() {
            return;
        }
        let key = match edit {
            Edit::NextTab | Edit::Down => Key::Next,
            Edit::PreviousTab | Edit::Up => Key::Previous,
            Edit::Cancel => Key::Close,
            Edit::Submit => Key::Activate,
            Edit::Copy | Edit::Cut => return,
            _ => {
                self.change_field(qh, |field| field.edit(edit));
                return;
            }
        };
        let focused = self.popup.as_ref().and_then(|open| open.content.focus());
        if key == Key::Activate && focused.is_none() {
            match self.popup.as_ref().map(|open| open.kind.clone()) {
                Some(Kind::Network) => self.submit_password(),
                Some(Kind::Bluetooth) => self.submit_bluetooth(qh),
                _ => {}
            }
        } else {
            self.key(qh, key, 0);
        }
    }

    pub fn field_compose(&mut self, qh: &QueueHandle<Self>, commit: &str) {
        if self.typing() {
            self.change_field(qh, |field| field.compose(commit, String::new()));
        }
    }

    fn change_field(&mut self, qh: &QueueHandle<Self>, change: impl FnOnce(&mut TextInput)) {
        let Some(open) = &mut self.popup else {
            return;
        };
        if let Some(field) = &mut open.content.field {
            change(field);
            open.content.set_focus(None);
        }
        match self.popup.as_ref().map(|open| open.kind.clone()) {
            Some(Kind::Network) => self.refresh_network_panel(qh),
            Some(Kind::Bluetooth) => self.refresh_bluetooth_panel(qh),
            _ => {}
        }
    }

    pub fn panel_back(&mut self, qh: &QueueHandle<Self>) -> bool {
        self.network_back(qh)
            || self.bluetooth_back(qh)
            || self.notification_back(qh)
            || self.clipboard_back(qh)
    }
}
