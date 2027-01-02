use std::{
    fs::File,
    io::{self, PipeReader, Read, Write},
    os::fd::{AsFd, OwnedFd},
    sync::{Arc, Mutex},
    thread,
};

use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

use smithay_client_toolkit::reexports::{
    calloop::{channel::Sender, generic::Generic, Interest, Mode, PostAction},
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

use crate::{app::Coral, ui::icon::halve};

const KEPT: usize = 50;
const LARGEST_TEXT: usize = 64 * 1024;
const LARGEST_IMAGE: usize = 16 * 1024 * 1024;
const ALL_IMAGES: usize = 64 * 1024 * 1024;
const CHUNK: usize = 64 * 1024;
const THUMBNAIL_PIXELS: (u32, u32) = (80, 48);
const IMAGE_MIME: &str = "image/png";
const TEXT_MIMES: [&str; 3] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
const SECRET_MIME: &str = "x-kde-passwordManagerHint";

type Mimes = Mutex<Vec<String>>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Format {
    Text,
    Image,
}

impl Format {
    fn largest(self) -> usize {
        match self {
            Format::Text => LARGEST_TEXT,
            Format::Image => LARGEST_IMAGE,
        }
    }

    fn offered_as(self) -> &'static [&'static str] {
        match self {
            Format::Text => &TEXT_MIMES,
            Format::Image => &[IMAGE_MIME],
        }
    }
}

pub struct Picture {
    png: Arc<[u8]>,
    pub thumbnail: Arc<Pixmap>,
    pub width: u32,
    pub height: u32,
}

impl Picture {
    fn from_png(png: Vec<u8>) -> Option<Self> {
        let full = Pixmap::decode_png(&png).ok()?;
        let (width, height) = (full.width(), full.height());
        Some(Self {
            png: png.into(),
            thumbnail: Arc::new(thumbnail(full)?),
            width,
            height,
        })
    }
}

pub enum Content {
    Text(String),
    Image(Picture),
}

impl Content {
    fn blank(&self) -> bool {
        matches!(self, Content::Text(text) if text.trim().is_empty())
    }

    fn same(&self, other: &Content) -> bool {
        match (self, other) {
            (Content::Text(text), Content::Text(other)) => text == other,
            (Content::Image(picture), Content::Image(other)) => picture.png == other.png,
            _ => false,
        }
    }

    fn shows(&self, png: &[u8]) -> bool {
        matches!(self, Content::Image(picture) if *picture.png == *png)
    }

    fn image_bytes(&self) -> usize {
        match self {
            Content::Text(_) => 0,
            Content::Image(picture) => picture.png.len(),
        }
    }

    fn format(&self) -> Format {
        match self {
            Content::Text(_) => Format::Text,
            Content::Image(_) => Format::Image,
        }
    }

    fn payload(&self) -> Arc<[u8]> {
        match self {
            Content::Text(text) => text.as_bytes().into(),
            Content::Image(picture) => picture.png.clone(),
        }
    }
}

pub struct Entry {
    pub id: u32,
    pub content: Content,
}

#[derive(Default)]
pub struct Entries {
    list: Vec<Entry>,
    latest_id: u32,
    cleared_up_to: u32,
}

impl Entries {
    fn next_id(&mut self) -> u32 {
        self.latest_id += 1;
        self.latest_id
    }

    fn remember(&mut self, id: u32, content: Content) {
        if content.blank() || id <= self.cleared_up_to {
            return;
        }
        let copied_since = |entry: &Entry| entry.id > id && entry.content.same(&content);
        if self.list.iter().any(copied_since) {
            return;
        }
        self.list.retain(|entry| !entry.content.same(&content));
        let newer = self.list.iter().take_while(|entry| entry.id > id).count();
        self.list.insert(newer, Entry { id, content });
        self.list.truncate(KEPT);
        self.forget_oldest_images();
    }

    fn revive(&mut self, id: u32, png: &[u8]) -> bool {
        let found = self.list.iter().position(|entry| entry.content.shows(png));
        let Some(at) = found else {
            return false;
        };
        let content = self.list.remove(at).content;
        self.remember(id, content);
        true
    }

    fn forget_oldest_images(&mut self) {
        let mut held = 0;
        self.list.retain(|entry| {
            let bytes = entry.content.image_bytes();
            held += bytes;
            bytes == 0 || held <= ALL_IMAGES
        });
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
        self.cleared_up_to = self.latest_id;
        self.list.clear();
    }
}

pub struct History {
    manager: Option<Manager>,
    device: Option<Device>,
    source: Option<(Source, Arc<[u8]>)>,
    selected: u32,
    emptied: bool,
    decoded: Sender<(u32, Picture)>,
    pub entries: Entries,
}

impl History {
    pub fn bind(
        globals: &GlobalList,
        qh: &QueueHandle<Coral>,
        decoded: Sender<(u32, Picture)>,
    ) -> Self {
        Self {
            manager: globals.bind(qh, 1..=1, ()).ok(),
            device: None,
            source: None,
            selected: 0,
            emptied: false,
            decoded,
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
        for mime in entry.content.format().offered_as() {
            source.offer(mime.to_string());
        }
        device.set_selection(Some(&source));
        self.source = Some((source, entry.content.payload()));
        self.emptied = false;
    }

    fn restore(&mut self, qh: &QueueHandle<Coral>) {
        if self.emptied {
            self.copy(self.selected, qh);
        }
    }
}

fn wanted(offered: &[String]) -> Option<(Format, &'static str)> {
    let offers = |wanted: &str| offered.iter().any(|mime| mime == wanted);
    if offers(SECRET_MIME) {
        return None;
    }
    [Format::Text, Format::Image]
        .into_iter()
        .find_map(|format| {
            let mut mimes = format.offered_as().iter().copied();
            Some((format, mimes.find(|&mime| offers(mime))?))
        })
}

fn thumbnail(full: Pixmap) -> Option<Pixmap> {
    let (widest, tallest) = THUMBNAIL_PIXELS;
    let mut source = full;
    while source.width() >= 2 * widest || source.height() >= 2 * tallest {
        source = halve(&source)?;
    }
    let (width, height) = (source.width() as f32, source.height() as f32);
    let fit = (widest as f32 / width)
        .min(tallest as f32 / height)
        .min(1.0);
    let fitted = |side: f32| ((side * fit).round() as u32).max(1);
    let mut small = Pixmap::new(fitted(width), fitted(height))?;
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    let transform =
        Transform::from_scale(small.width() as f32 / width, small.height() as f32 / height);
    small.draw_pixmap(0, 0, source.as_ref(), &paint, transform, None);
    for pixel in small.data_mut().as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Some(small)
}

fn decode(id: u32, png: Vec<u8>, decoded: Sender<(u32, Picture)>) {
    thread::spawn(move || {
        if let Some(picture) = Picture::from_png(png) {
            let _ = decoded.send((id, picture));
        }
    });
}

fn send(payload: Arc<[u8]>, pipe: OwnedFd) {
    thread::spawn(move || {
        let _ = File::from(pipe).write_all(&payload);
    });
}

impl Coral {
    fn record(&mut self, offer: &Offer) {
        let id = self.history.entries.next_id();
        self.history.selected = id;
        self.history.emptied = false;
        let wanted = offer
            .data::<Mimes>()
            .and_then(|mimes| mimes.lock().ok())
            .and_then(|mimes| wanted(&mimes));
        let Some((format, mime)) = wanted else {
            return;
        };
        let Ok((reader, writer)) = io::pipe() else {
            return;
        };
        offer.receive(mime.to_string(), writer.as_fd());
        self.read_copy(reader, id, format);
    }

    fn read_copy(&mut self, pipe: PipeReader, id: u32, format: Format) {
        let mut bytes = Vec::new();
        let source = Generic::new(pipe, Interest::READ, Mode::Level);
        let added = self.handle.insert_source(source, move |_, file, coral| {
            let mut chunk = [0; CHUNK];
            let mut reader: &PipeReader = file;
            match reader.read(&mut chunk) {
                Ok(0) => coral.finish_copy(id, format, std::mem::take(&mut bytes)),
                Ok(read) if bytes.len() + read <= format.largest() => {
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

    fn finish_copy(&mut self, id: u32, format: Format, bytes: Vec<u8>) {
        match format {
            Format::Text => self.finish_text(id, bytes),
            Format::Image => self.finish_image(id, bytes),
        }
    }

    fn finish_text(&mut self, id: u32, bytes: Vec<u8>) {
        let Ok(text) = String::from_utf8(bytes) else {
            return;
        };
        self.history.entries.remember(id, Content::Text(text));
        self.settle_history();
    }

    fn finish_image(&mut self, id: u32, png: Vec<u8>) {
        if self.history.entries.revive(id, &png) {
            self.settle_history();
            return;
        }
        decode(id, png, self.history.decoded.clone());
    }

    pub fn picture_decoded(&mut self, id: u32, picture: Picture) {
        self.history.entries.remember(id, Content::Image(picture));
        self.settle_history();
    }

    fn settle_history(&mut self) {
        let qh = self.qh.clone();
        self.history.restore(&qh);
        self.refresh_clipboard_panel(&qh);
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
        qh: &QueueHandle<Self>,
    ) {
        match event {
            device::Event::Selection { id: Some(offer) } => {
                coral.record(&offer);
                offer.destroy();
            }
            device::Event::Selection { id: None } => {
                coral.history.emptied = true;
                coral.history.restore(qh);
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
                if let Some((_, payload)) = current {
                    send(payload.clone(), fd);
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

    fn add(entries: &mut Entries, content: Content) {
        let id = entries.next_id();
        entries.remember(id, content);
    }

    fn ids(entries: &Entries) -> Vec<u32> {
        entries.iter().map(|entry| entry.id).collect()
    }

    fn picture(byte: u8, length: usize) -> Content {
        Content::Image(Picture {
            png: vec![byte; length].into(),
            thumbnail: Arc::new(Pixmap::new(1, 1).unwrap()),
            width: 1,
            height: 1,
        })
    }

    #[test]
    fn copying_again_moves_to_the_top() {
        let mut entries = Entries::default();
        for text in ["first", "second", "  ", "first"] {
            add(&mut entries, Content::Text(text.into()));
        }
        assert_eq!(ids(&entries), [4, 2]);
    }

    #[test]
    fn old_images_make_room_and_text_stays() {
        let mut entries = Entries::default();
        add(&mut entries, Content::Text("kept".into()));
        for byte in 0..5 {
            add(&mut entries, picture(byte, LARGEST_IMAGE));
        }
        assert_eq!(ids(&entries), [6, 5, 4, 3, 1]);
    }

    #[test]
    fn a_slow_image_stays_below_newer_text() {
        let mut entries = Entries::default();
        let slow = entries.next_id();
        add(&mut entries, Content::Text("newer".into()));
        entries.remember(slow, picture(0, 1));
        assert_eq!(ids(&entries), [2, 1]);
    }

    #[test]
    fn clearing_drops_copies_still_being_read() {
        let mut entries = Entries::default();
        let slow = entries.next_id();
        entries.clear();
        entries.remember(slow, picture(0, 1));
        assert_eq!(entries.len(), 0);
    }

    #[test]
    fn a_known_image_is_moved_up_without_decoding() {
        let mut entries = Entries::default();
        add(&mut entries, picture(7, 1));
        add(&mut entries, Content::Text("newer".into()));
        let id = entries.next_id();
        assert!(entries.revive(id, &[7]));
        assert_eq!(ids(&entries), [3, 2]);
    }

    #[test]
    fn passwords_are_not_recorded() {
        let offered = ["text/plain".to_string(), SECRET_MIME.to_string()];
        assert_eq!(wanted(&offered), None);
        assert_eq!(wanted(&offered[..1]), Some((Format::Text, "text/plain")));
    }

    #[test]
    fn text_is_preferred_over_an_image() {
        let offered = [IMAGE_MIME.to_string(), "text/plain".to_string()];
        assert_eq!(wanted(&offered), Some((Format::Text, "text/plain")));
        assert_eq!(wanted(&offered[..1]), Some((Format::Image, IMAGE_MIME)));
    }
}
