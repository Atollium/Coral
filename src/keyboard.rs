use std::{fs::File, os::unix::fs::FileExt, time::Duration};

use kbvm::{
    lookup::LookupTable,
    syms,
    xkb::{
        compose::{ComposeTable, FeedResult, State as ComposeState},
        diagnostic::Diagnostic,
        Context,
    },
    Components, GroupIndex, Keycode, ModifierMask,
};
use smithay_client_toolkit::reexports::{
    calloop::{
        timer::{TimeoutAction, Timer},
        RegistrationToken,
    },
    client::{
        protocol::wl_keyboard::{self, KeyState, KeymapFormat, WlKeyboard},
        Connection, Dispatch, QueueHandle, WEnum,
    },
};

use crate::{
    app::Coral,
    ui::{popup::Key, text_input::Edit},
};

#[derive(Default)]
pub struct Keyboard {
    table: Option<LookupTable>,
    components: Components,
    repeat: Option<(Duration, Duration)>,
    repeating: Option<(u32, RegistrationToken)>,
    compose: Option<Option<(ComposeTable, ComposeState)>>,
}

impl Keyboard {
    pub fn shift(&self) -> bool {
        (self.components.mods.0 & 1) != 0
    }

    fn ctrl(&self) -> bool {
        (self.components.mods.0 & 4) != 0
    }

    fn load(&mut self, file: File, size: usize) {
        let mut bytes = vec![0; size];
        if file.read_exact_at(&mut bytes, 0).is_err() {
            return;
        }
        let text = bytes.split(|&b| b == 0).next().unwrap_or_default();
        let mut diagnostics = Vec::<Diagnostic>::new();
        self.table = Context::default()
            .keymap_from_bytes(&mut diagnostics, None, text)
            .ok()
            .map(|keymap| keymap.to_builder().build_lookup_table());
    }

    fn key(&self, code: u32) -> Option<Key> {
        let table = self.table.as_ref()?;
        table
            .lookup(
                self.components.group,
                self.components.mods,
                Keycode::from_evdev(code),
            )
            .into_iter()
            .find_map(|props| match props.keysym() {
                syms::Escape => Some(Key::Close),
                syms::Tab | syms::Down => Some(Key::Next),
                syms::Page_Up => Some(Key::PageUp),
                syms::Page_Down => Some(Key::PageDown),
                syms::Home => Some(Key::Home),
                syms::End => Some(Key::End),
                syms::Left => Some(Key::Left),
                syms::Right => Some(Key::Right),
                syms::Menu => Some(Key::Menu),
                syms::F10 if self.shift() => Some(Key::Menu),
                syms::ISO_Left_Tab | syms::Up => Some(Key::Previous),
                syms::Return | syms::KP_Enter | syms::space => Some(Key::Activate),
                _ => None,
            })
    }
}

fn compose_table() -> Option<(ComposeTable, ComposeState)> {
    let mut diagnostics = Vec::<Diagnostic>::new();
    let table = Context::default()
        .compose_table_builder()
        .build(&mut diagnostics)?;
    let state = table.create_state();
    Some((table, state))
}

impl Keyboard {
    pub fn reset_compose(&mut self) {
        if let Some(Some((table, state))) = &mut self.compose {
            *state = table.create_state();
        }
    }

    fn edits(&mut self, code: u32) -> Vec<Edit> {
        let Some(table) = self.table.as_ref() else {
            return Vec::new();
        };
        let ctrl = self.ctrl();
        let shift = self.shift();
        let shortcut = (self.components.mods.0 & (4 | 8 | 64)) != 0;
        let found: Vec<_> = table
            .lookup(
                self.components.group,
                self.components.mods,
                Keycode::from_evdev(code),
            )
            .into_iter()
            .map(|props| (props.keysym(), props.char()))
            .collect();
        let compose = self.compose.get_or_insert_with(compose_table);
        let mut edits = Vec::new();
        for (sym, character) in found {
            if let (false, Some((table, state))) = (shortcut, compose.as_mut()) {
                match table.feed(state, sym) {
                    Some(FeedResult::Pending | FeedResult::Aborted) => continue,
                    Some(FeedResult::Composed { string, .. }) => {
                        edits.extend(string.into_iter().flat_map(str::chars).map(Edit::Insert));
                        continue;
                    }
                    None => {}
                }
            }
            edits.extend(match sym {
                syms::Escape => Some(Edit::Cancel),
                syms::Return | syms::KP_Enter => Some(Edit::Submit),
                syms::Up => Some(Edit::Up),
                syms::ISO_Left_Tab => Some(Edit::PreviousTab),
                syms::Down => Some(Edit::Down),
                syms::Tab => Some(Edit::NextTab),
                syms::Page_Up => Some(Edit::PageUp),
                syms::Page_Down => Some(Edit::PageDown),
                syms::Left => Some(Edit::Left(shift)),
                syms::Right => Some(Edit::Right(shift)),
                syms::Home => Some(Edit::Home(shift)),
                syms::End => Some(Edit::End(shift)),
                syms::Delete => Some(Edit::Delete),
                syms::Menu => Some(Edit::Menu),
                syms::F10 if shift => Some(Edit::Menu),
                syms::BackSpace if ctrl => Some(Edit::DeleteWord),
                syms::BackSpace => Some(Edit::Backspace),
                syms::w if ctrl => Some(Edit::DeleteWord),
                syms::u if ctrl => Some(Edit::Clear),
                syms::p if ctrl => Some(Edit::Pin),
                syms::a | syms::A if ctrl => Some(Edit::SelectAll),
                syms::c | syms::C if ctrl => Some(Edit::Copy),
                syms::x | syms::X if ctrl => Some(Edit::Cut),
                syms::v | syms::V if ctrl => Some(Edit::Paste),
                _ if shortcut => None,
                _ => character.filter(|c| !c.is_control()).map(Edit::Insert),
            });
        }
        edits
    }
}

impl Coral {
    fn press(&mut self, qh: &QueueHandle<Self>, code: u32, serial: u32) {
        if self.overlay.is_none() && self.settings.as_ref().is_some_and(|s| s.focused) {
            if let Some(key) = self.keyboard.key(code) {
                self.settings_key(qh, key);
            }
        } else if self.overlay.is_none() && self.entering_duration() {
            for edit in self.keyboard.edits(code) {
                self.enter_duration(qh, edit, serial);
            }
        } else if self.overlay.is_some() || self.typing() {
            for edit in self.keyboard.edits(code) {
                match edit {
                    Edit::Copy | Edit::Cut => {
                        if let Some(text) = self.overlay.as_ref().and_then(|o| o.selection()) {
                            self.clipboard.copy(text, serial, qh);
                        }
                    }
                    Edit::Paste => self.paste(),
                    _ => {}
                }
                self.edit(qh, edit);
                if !matches!(
                    edit,
                    Edit::Submit
                        | Edit::Cancel
                        | Edit::Menu
                        | Edit::Pin
                        | Edit::Copy
                        | Edit::Cut
                        | Edit::Paste
                ) {
                    self.start_repeat(qh, code, edit);
                }
            }
        } else if let Some(key) = self.keyboard.key(code) {
            self.key(qh, key, serial);
        }
    }

    fn start_repeat(&mut self, qh: &QueueHandle<Self>, code: u32, edit: Edit) {
        let Some((delay, interval)) = self.keyboard.repeat else {
            return;
        };
        self.stop_repeat();
        let qh = qh.clone();
        let timer = self
            .handle
            .insert_source(Timer::from_duration(delay), move |_, _, coral| {
                if coral.overlay.is_some() || coral.typing() {
                    coral.edit(&qh, edit);
                    TimeoutAction::ToDuration(interval)
                } else {
                    coral.keyboard.repeating = None;
                    TimeoutAction::Drop
                }
            });
        self.keyboard.repeating = timer.ok().map(|token| (code, token));
    }

    fn stop_repeat(&mut self) {
        if let Some((_, token)) = self.keyboard.repeating.take() {
            self.handle.remove(token);
        }
    }
}

impl Dispatch<WlKeyboard, ()> for Coral {
    fn event(
        coral: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap {
                format: WEnum::Value(KeymapFormat::XkbV1),
                fd,
                size,
            } => coral.keyboard.load(File::from(fd), size as usize),
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                let components = &mut coral.keyboard.components;
                components.mods_pressed = ModifierMask(mods_depressed);
                components.mods_latched = ModifierMask(mods_latched);
                components.mods_locked = ModifierMask(mods_locked);
                components.group_locked = GroupIndex(group);
                components.update_effective();
            }
            wl_keyboard::Event::Key {
                serial,
                key,
                state: WEnum::Value(KeyState::Pressed),
                ..
            } => {
                coral.stop_repeat();
                coral.press(qh, key, serial);
            }
            wl_keyboard::Event::Key { key, .. } => {
                if coral
                    .keyboard
                    .repeating
                    .as_ref()
                    .is_some_and(|r| r.0 == key)
                {
                    coral.stop_repeat();
                }
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                coral.keyboard.repeat = (rate > 0 && delay >= 0).then(|| {
                    (
                        Duration::from_millis(delay as u64),
                        Duration::from_secs(1) / rate as u32,
                    )
                });
            }
            wl_keyboard::Event::Enter { surface, .. } => coral.settings_focus(&surface, true),
            wl_keyboard::Event::Leave { surface, .. } => {
                coral.settings_focus(&surface, false);
                coral.stop_repeat();
                coral.keyboard.components = Components::default();
            }
            _ => {}
        }
    }
}
