use smithay_client_toolkit::reexports::client::{
    globals::GlobalList, protocol::wl_seat::WlSeat, Connection, Dispatch, QueueHandle,
};
use wayland_protocols::wp::text_input::zv3::client::{
    zwp_text_input_manager_v3::ZwpTextInputManagerV3,
    zwp_text_input_v3::{self, ZwpTextInputV3},
};

use crate::{app::Coral, ui::theme};

pub struct Ime {
    manager: Option<ZwpTextInputManagerV3>,
    input: Option<ZwpTextInputV3>,
    commit: String,
    preedit: String,
}

impl Ime {
    pub fn bind(globals: &GlobalList, qh: &QueueHandle<Coral>) -> Self {
        Self {
            manager: globals.bind(qh, 1..=1, ()).ok(),
            input: None,
            commit: String::new(),
            preedit: String::new(),
        }
    }

    pub fn disable(&mut self) {
        self.commit.clear();
        self.preedit.clear();
        if let Some(input) = &self.input {
            input.disable();
            input.commit();
        }
    }

    pub fn attach(&mut self, seat: &WlSeat, qh: &QueueHandle<Coral>) {
        if self.input.is_none() {
            self.input = self
                .manager
                .as_ref()
                .map(|manager| manager.get_text_input(seat, qh, ()));
        }
    }
}

impl Dispatch<ZwpTextInputManagerV3, ()> for Coral {
    fn event(
        _: &mut Self,
        _: &ZwpTextInputManagerV3,
        _: <ZwpTextInputManagerV3 as smithay_client_toolkit::reexports::client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpTextInputV3, ()> for Coral {
    fn event(
        coral: &mut Self,
        input: &ZwpTextInputV3,
        event: zwp_text_input_v3::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            zwp_text_input_v3::Event::Enter { .. } => {
                if let Some((x, y)) = coral.cursor_area() {
                    input.enable();
                    input.set_cursor_rectangle(x, y, 1, theme::CONTROL_L as i32);
                    input.commit();
                }
            }
            zwp_text_input_v3::Event::Leave { .. } => {
                input.disable();
                input.commit();
                coral.ime.commit.clear();
                coral.ime.preedit.clear();
            }
            zwp_text_input_v3::Event::PreeditString { text, .. } => {
                coral.ime.preedit = text.unwrap_or_default();
            }
            zwp_text_input_v3::Event::CommitString { text } => {
                coral.ime.commit = text.unwrap_or_default();
            }
            zwp_text_input_v3::Event::Done { .. } => {
                let commit = std::mem::take(&mut coral.ime.commit);
                let preedit = std::mem::take(&mut coral.ime.preedit);
                coral.compose(qh, &commit, preedit);
            }
            _ => {}
        }
    }
}
