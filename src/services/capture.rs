//! Live window previews, from `ext-image-copy-capture`. Nothing is captured
//! unless a preview is on screen.

use std::{rc::Rc, time::Duration};

use resvg::tiny_skia::Pixmap;
use smithay_client_toolkit::{
    globals::GlobalData,
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        client::{
            event_created_child, globals::GlobalList, protocol::wl_shm, Connection, Dispatch,
            Proxy, QueueHandle, WEnum,
        },
    },
    shm::slot::Buffer,
};
use wayland_protocols::ext::{
    foreign_toplevel_list::v1::client::{
        ext_foreign_toplevel_handle_v1::{
            self as toplevel, ExtForeignToplevelHandleV1 as Toplevel,
        },
        ext_foreign_toplevel_list_v1::{self as list, ExtForeignToplevelListV1 as List},
    },
    image_capture_source::v1::client::{
        ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1 as Sources,
        ext_image_capture_source_v1::ExtImageCaptureSourceV1 as Source,
    },
    image_copy_capture::v1::client::{
        ext_image_copy_capture_frame_v1::{self as frame, ExtImageCopyCaptureFrameV1 as Frame},
        ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1 as Copier, Options},
        ext_image_copy_capture_session_v1::{
            self as session, ExtImageCopyCaptureSessionV1 as Session,
        },
    },
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1 as Window;

use crate::{app::Coral, ui::layout::THUMBNAIL};

/// The least time between two frames of one window.
const INTERVAL: Duration = Duration::from_millis(100);

/// The capture protocols list windows on their own, so the two lists are
/// matched by app id and title.
struct Listed {
    handle: Toplevel,
    app_id: String,
    title: String,
}

struct Capture {
    id: u64,
    window: Window,
    source: Source,
    session: Session,
    frame: Option<Frame>,
    size: (u32, u32),
    format: Option<wl_shm::Format>,
    buffer: Option<Buffer>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(frame) = self.frame.take() {
            frame.destroy();
        }
        self.session.destroy();
        self.source.destroy();
    }
}

#[derive(Default)]
pub struct Captures {
    /// Missing if the compositor lacks any of the protocols.
    managers: Option<(Sources, Copier)>,
    listed: Vec<Listed>,
    active: Vec<Capture>,
    next_id: u64,
}

impl Captures {
    pub fn bind(globals: &GlobalList, qh: &QueueHandle<Coral>) -> Self {
        let sources = globals.bind::<Sources, _, _>(qh, 1..=1, GlobalData);
        let copier = globals.bind::<Copier, _, _>(qh, 1..=1, GlobalData);
        let list = globals.bind::<List, _, _>(qh, 1..=1, GlobalData);
        Self {
            managers: match (sources, copier, list) {
                (Ok(sources), Ok(copier), Ok(_)) => Some((sources, copier)),
                _ => None,
            },
            ..Self::default()
        }
    }

    pub fn available(&self) -> bool {
        self.managers.is_some()
    }

    /// Captures a window until `clear`. `nth` picks among windows that share
    /// an app id and title.
    pub fn start(
        &mut self,
        window: Window,
        app_id: &str,
        title: &str,
        nth: usize,
        qh: &QueueHandle<Coral>,
    ) {
        let Some((sources, copier)) = &self.managers else {
            return;
        };
        let Some(listed) = self
            .listed
            .iter()
            .filter(|l| l.app_id == app_id && l.title == title)
            .nth(nth)
        else {
            return;
        };
        self.next_id += 1;
        let id = self.next_id;
        let source = sources.create_source(&listed.handle, qh, GlobalData);
        let session = copier.create_session(&source, Options::empty(), qh, id);
        self.active.push(Capture {
            id,
            window,
            source,
            session,
            frame: None,
            size: (0, 0),
            format: None,
            buffer: None,
        });
    }

    pub fn clear(&mut self) {
        self.active.clear();
    }

    fn get(&mut self, id: u64) -> Option<&mut Capture> {
        self.active.iter_mut().find(|c| c.id == id)
    }
}

/// Averages a frame down to preview size. Pixels stay in the canvas order, BGRA.
fn shrink(data: &[u8], width: u32, height: u32, format: wl_shm::Format) -> Option<Pixmap> {
    use wl_shm::Format::{Abgr8888, Xbgr8888, Xrgb8888};
    let fit = (2.0 * THUMBNAIL.0 as f32 / width as f32)
        .min(2.0 * THUMBNAIL.1 as f32 / height as f32)
        .min(1.0);
    let size = |v: u32| ((v as f32 * fit) as u32).max(1);
    let (w, h) = (size(width), size(height));
    let mut out = Pixmap::new(w, h)?;
    let swap = matches!(format, Abgr8888 | Xbgr8888);
    let opaque = matches!(format, Xrgb8888 | Xbgr8888);
    for (i, pixel) in out.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i as u32 % w, i as u32 / w);
        let mut sum = [0u32; 4];
        // Four samples across each block are enough at this size.
        for sy in 0..4 {
            for sx in 0..4 {
                let px = (((x * 4 + sx) * width) / (w * 4)).min(width - 1);
                let py = (((y * 4 + sy) * height) / (h * 4)).min(height - 1);
                let at = (py * width + px) as usize * 4;
                for (total, &byte) in sum.iter_mut().zip(&data[at..at + 4]) {
                    *total += byte as u32;
                }
            }
        }
        *pixel = sum.map(|total| (total / 16) as u8);
        if swap {
            pixel.swap(0, 2);
        }
        if opaque {
            pixel[3] = 255;
        }
    }
    Some(out)
}

impl Coral {
    /// Asks for the next frame of a capture.
    fn capture_frame(&mut self, id: u64, qh: &QueueHandle<Self>) {
        let Some(capture) = self.captures.get(id) else {
            return;
        };
        let (Some(format), (width @ 1.., height @ 1..), None) =
            (capture.format, capture.size, &capture.frame)
        else {
            return;
        };
        let (width, height) = (width as i32, height as i32);
        if capture.buffer.is_none() {
            let Ok((buffer, _)) = self.pool.create_buffer(width, height, width * 4, format) else {
                return;
            };
            capture.buffer = Some(buffer);
        }
        let Some(buffer) = &capture.buffer else {
            return;
        };
        let frame = capture.session.create_frame(qh, id);
        frame.attach_buffer(buffer.wl_buffer());
        frame.damage_buffer(0, 0, width, height);
        frame.capture();
        capture.frame = Some(frame);
    }

    fn frame_ready(&mut self, id: u64, qh: &QueueHandle<Self>) {
        let Some(capture) = self.captures.get(id) else {
            return;
        };
        if let Some(frame) = capture.frame.take() {
            frame.destroy();
        }
        let (Some(buffer), Some(format)) = (&capture.buffer, capture.format) else {
            return;
        };
        let (width, height) = capture.size;
        let window = capture.window.clone();
        let image = buffer
            .canvas(&mut self.pool)
            .and_then(|data| shrink(data, width, height, format));
        if let Some(image) = image {
            self.set_preview(qh, &window, Rc::new(image));
        }
        // The compositor answers once the window changes.
        self.capture_later(id, qh);
    }

    fn capture_later(&mut self, id: u64, qh: &QueueHandle<Self>) {
        let qh = qh.clone();
        let _ = self.handle.insert_source(
            Timer::from_duration(INTERVAL),
            move |_, _, coral: &mut Coral| {
                coral.capture_frame(id, &qh);
                TimeoutAction::Drop
            },
        );
    }
}

impl Dispatch<List, GlobalData> for Coral {
    fn event(
        coral: &mut Self,
        _: &List,
        event: list::Event,
        _: &GlobalData,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let list::Event::Toplevel { toplevel } = event {
            coral.captures.listed.push(Listed {
                handle: toplevel,
                app_id: String::new(),
                title: String::new(),
            });
        }
    }

    event_created_child!(Coral, List, [
        list::EVT_TOPLEVEL_OPCODE => (Toplevel, GlobalData),
    ]);
}

impl Dispatch<Toplevel, GlobalData> for Coral {
    fn event(
        coral: &mut Self,
        handle: &Toplevel,
        event: toplevel::Event,
        _: &GlobalData,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let listed = &mut coral.captures.listed;
        let Some(at) = listed.iter().position(|l| &l.handle == handle) else {
            return;
        };
        match event {
            toplevel::Event::AppId { app_id } => listed[at].app_id = app_id,
            toplevel::Event::Title { title } => listed[at].title = title,
            toplevel::Event::Closed => {
                listed.remove(at);
                if handle.is_alive() {
                    handle.destroy();
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<Session, u64> for Coral {
    fn event(
        coral: &mut Self,
        _: &Session,
        event: session::Event,
        &id: &u64,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        use wl_shm::Format::{Abgr8888, Argb8888, Xbgr8888, Xrgb8888};
        let Some(capture) = coral.captures.get(id) else {
            return;
        };
        match event {
            session::Event::BufferSize { width, height } => {
                capture.size = (width, height);
                capture.buffer = None;
            }
            session::Event::ShmFormat {
                format: WEnum::Value(format @ (Argb8888 | Xrgb8888 | Abgr8888 | Xbgr8888)),
            } => {
                capture.format.get_or_insert(format);
            }
            session::Event::Done => coral.capture_frame(id, qh),
            session::Event::Stopped => coral.captures.active.retain(|c| c.id != id),
            _ => {}
        }
    }
}

impl Dispatch<Frame, u64> for Coral {
    fn event(
        coral: &mut Self,
        _: &Frame,
        event: frame::Event,
        &id: &u64,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            frame::Event::Ready => coral.frame_ready(id, qh),
            frame::Event::Failed { reason } => {
                if let Some(frame) = coral.captures.get(id).and_then(|c| c.frame.take()) {
                    frame.destroy();
                }
                // The window changed size. Other failures are not retried.
                if reason == WEnum::Value(frame::FailureReason::BufferConstraints) {
                    coral.capture_later(id, qh);
                }
            }
            _ => {}
        }
    }
}

macro_rules! no_events {
    ($($proxy:ty),*) => {$(
        impl Dispatch<$proxy, GlobalData> for Coral {
            fn event(
                _: &mut Self,
                _: &$proxy,
                _: <$proxy as Proxy>::Event,
                _: &GlobalData,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    )*};
}
no_events!(Sources, Source, Copier);
