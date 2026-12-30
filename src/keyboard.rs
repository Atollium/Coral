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

    /// The popup action for an evdev key code, if it has one.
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
                key,
                state: WEnum::Value(KeyState::Pressed),
                ..
            } => {
                if let (Some(key), Some(open)) = (coral.keyboard.key(key), &mut coral.popup) {
                    let response = open.content.key(key);
                    coral.popup_response(qh, response);
                }
            }
            _ => {}
        }
    }
}
