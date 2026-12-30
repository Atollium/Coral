//! Copy and paste for Coral's own text fields.

use std::io::{Read, Write};

use smithay_client_toolkit::{
    data_device_manager::{
        data_device::{DataDevice, DataDeviceHandler},
        data_offer::{DataOfferHandler, DragOffer},
        data_source::{CopyPasteSource, DataSourceHandler},
        DataDeviceManagerState, WritePipe,
    },
    delegate_data_device,
    reexports::{
        calloop::PostAction,
        client::{
            globals::GlobalList,
            protocol::{
                wl_data_device::WlDataDevice, wl_data_device_manager::DndAction,
                wl_data_source::WlDataSource, wl_seat::WlSeat, wl_surface::WlSurface,
            },
            Connection, QueueHandle,
        },
    },
};

use crate::app::Coral;

const MIMES: [&str; 3] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
/// Far more than a field holds.
const MOST: usize = 4096;

pub struct Clipboard {
    manager: Option<DataDeviceManagerState>,
    device: Option<DataDevice>,
    /// What Coral has copied, kept while it owns the selection.
    source: Option<(CopyPasteSource, String)>,
}

impl Clipboard {
    pub fn bind(globals: &GlobalList, qh: &QueueHandle<Coral>) -> Self {
        Self {
            manager: DataDeviceManagerState::bind(globals, qh).ok(),
            device: None,
            source: None,
        }
    }

    pub fn attach(&mut self, seat: &WlSeat, qh: &QueueHandle<Coral>) {
        self.device = self.manager.as_ref().map(|m| m.get_data_device(qh, seat));
    }

    /// The compositor only accepts this with the serial of a key press.
    pub fn copy(&mut self, text: String, serial: u32, qh: &QueueHandle<Coral>) {
        let (Some(manager), Some(device)) = (&self.manager, &self.device) else {
            return;
        };
        let source = manager.create_copy_paste_source(qh, MIMES);
        source.set_selection(device, serial);
        self.source = Some((source, text));
    }
}

impl Coral {
    /// Reads the clipboard into the text field once its owner sends it.
    pub fn paste(&mut self) {
        let Some(offer) = self
            .clipboard
            .device
            .as_ref()
            .and_then(|device| device.data().selection_offer())
        else {
            return;
        };
        let mime = offer.with_mime_types(|offered| {
            MIMES
                .into_iter()
                .find(|mime| offered.iter().any(|o| o == mime))
        });
        let Some(Ok(pipe)) = mime.map(|mime| offer.receive(mime.to_string())) else {
            return;
        };
        let qh = self.qh.clone();
        let mut bytes = Vec::new();
        let added = self.handle.insert_source(pipe, move |_, file, coral| {
            let mut chunk = [0; 1024];
            // SAFETY: the file is only read, never closed or replaced.
            match unsafe { file.get_mut() }.read(&mut chunk) {
                Ok(read) if read > 0 && bytes.len() < MOST => {
                    bytes.extend_from_slice(&chunk[..read]);
                    PostAction::Continue
                }
                _ => {
                    coral.compose(&qh, &String::from_utf8_lossy(&bytes), String::new());
                    PostAction::Remove
                }
            }
        });
        if added.is_err() {
            eprintln!("coral: could not paste");
        }
    }
}

impl DataSourceHandler for Coral {
    fn send_request(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        source: &WlDataSource,
        _: String,
        mut pipe: WritePipe,
    ) {
        if let Some((_, text)) = self
            .clipboard
            .source
            .as_ref()
            .filter(|(ours, _)| ours.inner() == source)
        {
            // A field holds little enough to fit in the pipe at once.
            let _ = pipe.write_all(text.as_bytes());
        }
    }

    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &WlDataSource) {
        if self
            .clipboard
            .source
            .as_ref()
            .is_some_and(|(ours, _)| ours.inner() == source)
        {
            self.clipboard.source = None;
        }
    }

    fn accept_mime(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        _: Option<String>,
    ) {
    }
    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: DndAction) {}
}

// Coral takes no drag and drop, and reads the selection only when pasting.
impl DataDeviceHandler for Coral {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataDevice,
        _: f64,
        _: f64,
        _: &WlSurface,
    ) {
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}
    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, _: f64, _: f64) {}
    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}
    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}
}

impl DataOfferHandler for Coral {
    fn source_actions(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }
    fn selected_action(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }
}

delegate_data_device!(Coral);
