//! What the popups with pages have in common: changing page in place, and
//! their text field.

use std::time::Instant;

use smithay_client_toolkit::reexports::client::QueueHandle;

use crate::{
    app::Coral,
    popup::{Action, Kind},
    ui::{
        popup::{Key, Popup},
        state::{Fade, Input},
        text_input::{Edit, TextInput},
    },
};

impl Coral {
    /// Puts `content` in the open popup, keeping what should not restart.
    /// `side` is where a new page comes from: 1 is the right, -1 the left, and
    /// 0 is the same page.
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
        // Rows move, so they are matched by what they do.
        for (item, action) in content.items.iter_mut().zip(&actions) {
            let Some(at) = open.actions.iter().position(|old| old == action) else {
                continue;
            };
            if *action == Action::Nothing {
                continue;
            }
            let old = &mut open.content.items[at];
            item.state.carry(&old.state);
            // Rows that moved glide to their new place.
            if side == 0.0 {
                item.glide_from(old.shown_y(now), now);
            }
            if let (Some(switch), Some(mut kept)) = (item.switch, old.switch) {
                kept.set(switch == Fade::at(true), now);
                item.switch = Some(kept);
            }
        }
        // What is typed stays.
        if let (Some(new), Some(mut old)) = (&mut content.field, open.content.field.take()) {
            old.set_y(new.area().y);
            *new = old;
        }
        if let Some(focused) = focused {
            let same = actions.iter().position(|action| *action == focused);
            // A new page starts at its top, or in its field.
            content.set_focus(same.or(content.field.is_none().then_some(0)));
        }
        content.turn_from(&open.content, side, now);
        if let Some((x, y)) = open.content.pointer {
            content.handle(Input::At(x, y));
        }
        open.content = content;
        open.actions = actions;
        self.draw_popup(qh);
    }

    /// What is in the text field of an open popup of this kind.
    pub fn field_value(&self, kind: &Kind) -> Option<&str> {
        let open = self.popup.as_ref().filter(|open| open.kind == *kind)?;
        Some(open.content.field.as_ref()?.value())
    }

    /// Whether keys go to a popup's text field.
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
            // A password or PIN is not put on the clipboard.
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
            // No popup opens from here, so the serial is not used.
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
        // Buttons may depend on what is typed.
        match self.popup.as_ref().map(|open| open.kind.clone()) {
            Some(Kind::Network) => self.refresh_network_panel(qh),
            Some(Kind::Bluetooth) => self.refresh_bluetooth_panel(qh),
            _ => {}
        }
    }

    /// Goes back a page. False where there is none to go back to.
    pub fn panel_back(&mut self, qh: &QueueHandle<Self>) -> bool {
        self.network_back(qh) || self.bluetooth_back(qh)
    }
}
