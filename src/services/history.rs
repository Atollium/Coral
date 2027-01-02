use std::{
    fs::File,
    io::{self, PipeReader, Read, Write},
    os::fd::{AsFd, OwnedFd},
    sync::Mutex,
    thread,
};

use smithay_client_toolkit::reexports::{
    calloop::{generic::Generic, Interest, Mode, PostAction},
    client::{
        event_created_child, globals::GlobalList, protocol::wl_seat::WlSeat, Connection, Dispatch,
        Proxy, QueueHandle,
    },
};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self as device, ZwlrDataControlDeviceV1 as Device},
    zwlr_data_control_manager_v1::{self as manager, ZwlrDataControlManagerV1 as Manager},
    zwlr_data_control_offer_v1::{self as offer, ZwlrDataControlOfferV1 as Offer},
    zwlr_data_control_source_v1::{self as source, ZwlrDataControlSourceV1 as Source},
};

use crate::app::Coral;

const KEPT: usize = 50;
const LARGEST: usize = 64 * 1024;
const CHUNK: usize = 4096;
const TEXT_MIMES: [&str; 3] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
const SECRET_MIME: &str = "x-kde-passwordManagerHint";

type Mimes = Mutex<Vec<String>>;

pub struct Entry {
    pub id: u32,
    pub text: String,
}

#[derive(Default)]
pub struct Entries {
    list: Vec<Entry>,
    latest_id: u32,
}

impl Entries {
    pub fn remember(&mut self, text: String) {
        if text.trim().is_empty() {
            return;
        }
        self.list.retain(|entry| entry.text != text);
        self.latest_id += 1;
        let id = self.latest_id;
        self.list.insert(0, Entry { id, text });
        self.list.truncate(KEPT);
    }

    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.list.iter()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn remove(&mut self, id: u32) {
        self.list.retain(|entry| entry.id != id);
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }
}

pub struct History {
    manager: Option<Manager>,
    device: Option<Device>,
    source: Option<(Source, String)>,
    pub entries: Entries,
}

impl History {
    pub fn bind(globals: &GlobalList, qh: &QueueHandle<Coral>) -> Self {
        Self {
            manager: globals.bind(qh, 1..=1, ()).ok(),
            device: None,
            source: None,
            entries: Entries::default(),
        }
    }

    pub fn available(&self) -> bool {
        self.manager.is_some()
    }

    pub fn attach(&mut self, seat: &WlSeat, qh: &QueueHandle<Coral>) {
        if self.device.is_none() {
            let manager = self.manager.as_ref();
            self.device = manager.map(|manager| manager.get_data_device(seat, qh, ()));
        }
    }

    pub fn copy(&mut self, id: u32, qh: &QueueHandle<Coral>) {
        let (Some(manager), Some(device)) = (&self.manager, &self.device) else {
            return;
        };
        let Some(entry) = self.entries.iter().find(|entry| entry.id == id) else {
            return;
        };
        let source = manager.create_data_source(qh, ());
        for mime in TEXT_MIMES {
            source.offer(mime.to_string());
        }
        device.set_selection(Some(&source));
        self.source = Some((source, entry.text.clone()));
    }
}

fn text_mime(offered: &[String]) -> Option<&'static str> {
    if offered.iter().any(|mime| mime == SECRET_MIME) {
        return None;
    }
    TEXT_MIMES
        .into_iter()
        .find(|&text| offered.iter().any(|mime| mime == text))
}

fn send(text: String, pipe: OwnedFd) {
    thread::spawn(move || {
        let _ = File::from(pipe).write_all(text.as_bytes());
    });
}

impl Coral {
    fn record(&mut self, offer: &Offer) {
        let mime = offer
            .data::<Mimes>()
            .and_then(|mimes| mimes.lock().ok())
            .and_then(|mimes| text_mime(&mimes));
        let Some(mime) = mime else {
            return;
        };
        let Ok((reader, writer)) = io::pipe() else {
            return;
        };
        offer.receive(mime.to_string(), writer.as_fd());
        self.read_copy(reader);
    }

    fn read_copy(&mut self, pipe: PipeReader) {
        let mut bytes = Vec::new();
        let source = Generic::new(pipe, Interest::READ, Mode::Level);
        let added = self.handle.insert_source(source, move |_, file, coral| {
            let mut chunk = [0; CHUNK];
            let mut reader: &PipeReader = file;
            match reader.read(&mut chunk) {
                Ok(0) => coral.finish_copy(std::mem::take(&mut bytes)),
                Ok(read) if bytes.len() + read <= LARGEST => {
                    bytes.extend_from_slice(&chunk[..read]);
                    return Ok(PostAction::Continue);
                }
                _ => {}
            }
            Ok(PostAction::Remove)
        });
        if added.is_err() {
            eprintln!("coral: could not read the clipboard");
        }
    }

    fn finish_copy(&mut self, bytes: Vec<u8>) {
        let Ok(text) = String::from_utf8(bytes) else {
            return;
        };
        self.history.entries.remember(text);
        self.refresh_clipboard_panel(&self.qh.clone());
    }
}

impl Dispatch<Manager, ()> for Coral {
    fn event(
        _: &mut Self,
        _: &Manager,
        _: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<Device, ()> for Coral {
    fn event(
        coral: &mut Self,
        device: &Device,
        event: device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            device::Event::Selection { id: Some(offer) } => {
                coral.record(&offer);
                offer.destroy();
            }
            device::Event::Finished => {
                device.destroy();
                coral.history.device = None;
            }
            _ => {}
        }
    }

    event_created_child!(Coral, Device, [
        device::EVT_DATA_OFFER_OPCODE => (Offer, Mimes::default()),
    ]);
}

impl Dispatch<Offer, Mimes> for Coral {
    fn event(
        _: &mut Self,
        _: &Offer,
        event: offer::Event,
        mimes: &Mimes,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let (offer::Event::Offer { mime_type }, Ok(mut mimes)) = (event, mimes.lock()) {
            mimes.push(mime_type);
        }
    }
}

impl Dispatch<Source, ()> for Coral {
    fn event(
        coral: &mut Self,
        source: &Source,
        event: source::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let current = coral.history.source.as_ref();
        let current = current.filter(|(ours, _)| ours == source);
        match event {
            source::Event::Send { fd, .. } => {
                if let Some((_, text)) = current {
                    send(text.clone(), fd);
                }
            }
            source::Event::Cancelled => {
                if current.is_some() {
                    coral.history.source = None;
                }
                source.destroy();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copying_again_moves_to_the_top() {
        let mut entries = Entries::default();
        for text in ["first", "second", "  ", "first"] {
            entries.remember(text.into());
        }
        let texts: Vec<_> = entries.iter().map(|entry| entry.text.as_str()).collect();
        assert_eq!(texts, ["first", "second"]);
    }

    #[test]
    fn passwords_are_not_recorded() {
        let offered = ["text/plain".to_string(), SECRET_MIME.to_string()];
        assert_eq!(text_mime(&offered), None);
        assert_eq!(text_mime(&offered[..1]), Some("text/plain"));
    }
}
