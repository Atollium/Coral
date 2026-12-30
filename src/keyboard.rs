//! Keyboard input: the compositor's keymap, read with kbvm.

use std::{fs::File, os::unix::fs::FileExt};

use kbvm::{
    lookup::LookupTable,
    syms,
    xkb::{diagnostic::Diagnostic, Context},
    Components, GroupIndex, Keycode, ModifierMask,
};
use smithay_client_toolkit::reexports::client::{
    protocol::wl_keyboard::{self, KeyState, KeymapFormat, WlKeyboard},
    Connection, Dispatch, QueueHandle, WEnum,
};

use crate::{app::Coral, ui::popup::Key};

#[derive(Default)]
pub struct Keyboard {
    table: Option<LookupTable>,
    components: Components,
}

impl Keyboard {
    /// Only known while one of Coral's surfaces has the keyboard.
    pub fn shift(&self) -> bool {
        // Shift is the first of the fixed modifiers.
        (self.components.mods.0 & 1) != 0
    }

    fn load(&mut self, file: File, size: usize) {
        let mut bytes = vec![0; size];
        if file.read_exact_at(&mut bytes, 0).is_err() {
            return;
        }
        // The compositor ends the text with a zero byte.
        let text = bytes.split(|&b| b == 0).next().unwrap_or_default();
        let mut diagnostics = Vec::<Diagnostic>::new();
        self.table = Context::default()
            .keymap_from_bytes(&mut diagnostics, None, text)
            .ok()
            .map(|keymap| keymap.to_builder().build_lookup_table());
    }

    /// What an evdev key code asks for, if anything.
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
                if let Some(key) = coral.keyboard.key(key) {
                    coral.key(qh, key, serial);
                }
            }
            // Modifiers held elsewhere are unknown.
            wl_keyboard::Event::Leave { .. } => coral.keyboard.components = Components::default(),
            _ => {}
        }
    }
}
