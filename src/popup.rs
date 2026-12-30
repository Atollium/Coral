//! The popup surface: opening, drawing, input and closing.

use std::time::Instant;

use resvg::tiny_skia::PixmapMut;
use smithay_client_toolkit::{
    delegate_xdg_popup,
    globals::GlobalData,
    reexports::{
        client::{
            delegate_dispatch,
            protocol::{wl_shm, wl_surface},
            Connection, Dispatch, Proxy, QueueHandle,
        },
        protocols::xdg::{
            decoration::zv1::client::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1,
            shell::client::{
                xdg_positioner::{Anchor as Corner, Gravity},
                xdg_wm_base::XdgWmBase,
            },
        },
    },
    shell::{
        wlr_layer::{Anchor, KeyboardInteractivity},
        xdg::{
            popup::{self, PopupConfigure, PopupHandler},
            XdgPositioner, XdgShell,
        },
        WaylandSurface,
    },
};

use crate::{
    app::Coral,
    ui::{
        layout::label,
        popup::{Popup, Response},
        theme,
    },
};

/// Space between the bar and the popup.
const GAP: i32 = 8;

/// The one popup that can be open.
pub struct OpenPopup {
    pub surface: popup::Popup,
    /// The bar it belongs to.
    pub parent: wl_surface::WlSurface,
    pub content: Popup,
    scale: i32,
    configured: bool,
    pub frame_pending: bool,
}

impl Coral {
    /// Opens the launcher popup above (or below) the button of a bar.
    pub fn open_popup(&mut self, qh: &QueueHandle<Self>, index: usize, serial: u32) {
        self.close_popup(qh);
        let Some(seat) = self.seat.clone() else {
            return;
        };
        // Temporary entries, until the launcher lists real apps.
        let entries = ["Files", "Terminal", "Settings"].map(label).into();
        let content = Popup::new(entries, &mut self.assets);
        let bar = &mut self.bars[index];

        let Ok(positioner) = XdgPositioner::new(&self.xdg) else {
            return;
        };
        let (width, height) = content.size();
        let area = bar.launcher.area();
        positioner.set_size(width as i32, height as i32);
        positioner.set_anchor_rect(
            area.x as i32,
            0,
            area.width as i32,
            theme::BAR_HEIGHT as i32,
        );
        let (corner, gravity, gap) = if self.edge == Anchor::TOP {
            (Corner::BottomLeft, Gravity::BottomRight, GAP)
        } else {
            (Corner::TopLeft, Gravity::TopRight, -GAP)
        };
        positioner.set_anchor(corner);
        positioner.set_gravity(gravity);
        positioner.set_offset(0, gap);

        let surface = self.compositor.create_surface(qh);
        let Ok(surface) = popup::Popup::from_surface(None, &positioner, qh, surface, &self.xdg)
        else {
            return;
        };
        bar.layer.get_popup(surface.xdg_popup());
        // Lets the compositor close it on a click elsewhere.
        surface.xdg_popup().grab(&seat, serial);
        surface.wl_surface().commit();

        // The bar holds the keyboard only while the popup is open.
        bar.layer
            .set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        bar.launcher.state.set_active(true);
        self.popup = Some(OpenPopup {
            surface,
            parent: bar.layer.wl_surface().clone(),
            content,
            scale: bar.scale,
            configured: false,
            frame_pending: false,
        });
        self.draw(qh, index);
    }

    pub fn close_popup(&mut self, qh: &QueueHandle<Self>) {
        // Dropping it destroys the surface.
        let Some(open) = self.popup.take() else {
            return;
        };
        let Some(index) = self
            .bars
            .iter()
            .position(|bar| bar.layer.wl_surface() == &open.parent)
        else {
            return;
        };
        let bar = &mut self.bars[index];
        bar.layer
            .set_keyboard_interactivity(KeyboardInteractivity::None);
        bar.launcher.state.set_active(false);
        self.draw(qh, index);
    }

    /// Acts on what the popup said about an input.
    pub fn popup_response(&mut self, qh: &QueueHandle<Self>, response: Response) {
        if response.close {
            self.close_popup(qh);
        } else if response.redraw {
            self.draw_popup(qh);
        }
    }

    pub fn draw_popup(&mut self, qh: &QueueHandle<Self>) {
        let Some(open) = &mut self.popup else {
            return;
        };
        if !open.configured {
            return;
        }
        let (width, height) = open.content.size();
        let (width, height) = (width as i32 * open.scale, height as i32 * open.scale);
        let (buffer, canvas) = self
            .pool
            .create_buffer(width, height, width * 4, wl_shm::Format::Argb8888)
            .expect("failed to create buffer");
        // Buffers are reused, and the corners stay transparent.
        canvas.fill(0);
        let now = Instant::now();
        if let Some(mut pixmap) = PixmapMut::from_bytes(canvas, width as u32, height as u32) {
            open.content.paint(
                &mut pixmap,
                &self.theme,
                &mut self.assets,
                open.scale as u32,
                now,
            );
        }

        let surface = open.surface.wl_surface();
        if !open.frame_pending && open.content.animating(now) {
            surface.frame(qh, surface.clone());
            open.frame_pending = true;
        }
        surface.set_buffer_scale(open.scale);
        surface.damage_buffer(0, 0, width, height);
        buffer.attach_to(surface).expect("failed to attach buffer");
        surface.commit();
    }
}

impl PopupHandler for Coral {
    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        surface: &popup::Popup,
        _: PopupConfigure,
    ) {
        if let Some(open) = self.popup.as_mut().filter(|open| &open.surface == surface) {
            open.configured = true;
            self.draw_popup(qh);
        }
    }

    fn done(&mut self, _: &Connection, qh: &QueueHandle<Self>, surface: &popup::Popup) {
        if self
            .popup
            .as_ref()
            .is_some_and(|open| &open.surface == surface)
        {
            self.close_popup(qh);
        }
    }
}

// Not `delegate_xdg_shell!`, which also expects Coral to have windows.
delegate_dispatch!(Coral: [XdgWmBase: GlobalData] => XdgShell);

/// `XdgShell` also binds the decoration manager, which sends no events.
impl Dispatch<ZxdgDecorationManagerV1, GlobalData> for Coral {
    fn event(
        _: &mut Self,
        _: &ZxdgDecorationManagerV1,
        _: <ZxdgDecorationManagerV1 as Proxy>::Event,
        _: &GlobalData,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_xdg_popup!(Coral);
