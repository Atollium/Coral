//! The popup surface: opening, drawing and closing.

mod content;
mod panel;

use std::{mem, time::Instant};

use resvg::tiny_skia::PixmapMut;
use smithay_client_toolkit::{
    compositor::Region,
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
                xdg_positioner::{Anchor as Corner, ConstraintAdjustment, Gravity},
                xdg_wm_base::XdgWmBase,
            },
        },
    },
    shell::{
        wlr_layer::Anchor,
        xdg::{
            popup::{self, PopupConfigure, PopupHandler},
            XdgPositioner, XdgShell,
        },
        WaylandSurface,
    },
    shm::slot::SlotPool,
};

use crate::{
    app::Coral,
    services::windows,
    ui::{
        motion::{self, Tween},
        popup::Popup,
        state::Rect,
        theme::{self, Theme},
        Assets,
    },
    widgets::volume::mixer::Mixer,
};

pub use content::{Action, Kind, Tool};

/// Space between the bar and the popup.
const OFFSET: i32 = theme::SCREEN_GAP as i32;

/// A popup on screen.
pub struct OpenPopup {
    pub surface: popup::Popup,
    /// The bar it belongs to.
    pub parent: wl_surface::WlSurface,
    pub content: Popup,
    /// One for each item of `content`.
    pub actions: Vec<Action>,
    pub kind: Kind,
    /// Drawn in place of `content`.
    pub mixer: Option<Mixer>,
    /// It takes the keyboard and closes on a click elsewhere.
    pub grabbed: bool,
    /// The windows a preview popup was built from.
    windows: Vec<windows::Info>,
    /// The button it points at.
    area: Rect,
    appear: Tween,
    scale: i32,
    configured: bool,
    frame_pending: bool,
    /// While closing: the surface still on screen until its stand-in is.
    stale: Option<popup::Popup>,
}

impl OpenPopup {
    fn draw(
        &mut self,
        qh: &QueueHandle<Coral>,
        pool: &mut SlotPool,
        theme: &Theme,
        assets: &mut Assets,
        // The way it slides in from: 1 is below, -1 above.
        toward: f32,
    ) {
        if !self.configured {
            return;
        }
        let (width, height) = self.content.size();
        let (width, height) = (width as i32 * self.scale, height as i32 * self.scale);
        let (buffer, canvas) = pool
            .create_buffer(width, height, width * 4, wl_shm::Format::Argb8888)
            .expect("failed to create buffer");
        // Buffers are reused, and the corners stay transparent.
        canvas.fill(0);
        let now = Instant::now();
        if let Some(mut pixmap) = PixmapMut::from_bytes(canvas, width as u32, height as u32) {
            let appear = self.appear.value(now);
            if let Some(mixer) = &mut self.mixer {
                mixer.paint(
                    &mut pixmap,
                    theme,
                    assets,
                    self.scale as u32,
                    now,
                    appear,
                    toward,
                );
            } else {
                self.content.paint(
                    &mut pixmap,
                    theme,
                    assets,
                    self.scale as u32,
                    now,
                    appear,
                    toward,
                );
            }
        }

        let surface = self.surface.wl_surface();
        if !self.frame_pending
            && (self.appear.animating(now)
                || self.content.animating(now)
                || self.mixer.as_ref().is_some_and(|m| m.animating(now)))
        {
            surface.frame(qh, surface.clone());
            self.frame_pending = true;
        }
        surface.set_buffer_scale(self.scale);
        surface.damage_buffer(0, 0, width, height);
        buffer.attach_to(surface).expect("failed to attach buffer");
        surface.commit();
    }
}

impl Coral {
    /// A popup surface above (or below) the button at `area`. It still needs
    /// a commit.
    fn popup_surface(
        &self,
        qh: &QueueHandle<Self>,
        index: usize,
        area: Rect,
        (width, height): (u32, u32),
    ) -> Option<popup::Popup> {
        let positioner = XdgPositioner::new(&self.xdg).ok()?;
        positioner.set_size(width as i32, height as i32);
        let margin = width.div_ceil(2) + theme::SCREEN_GAP;
        let center = (area.x + area.width / 2)
            .min(self.bars[index].width.saturating_sub(margin))
            .max(margin);
        positioner.set_anchor_rect(
            center.saturating_sub(area.width / 2) as i32,
            0,
            area.width as i32,
            theme::BAR_HEIGHT as i32,
        );
        let top = self.edge == Anchor::TOP;
        let (corner, gravity) = if top {
            (Corner::Bottom, Gravity::Bottom)
        } else {
            (Corner::Top, Gravity::Top)
        };
        positioner.set_anchor(corner);
        positioner.set_gravity(gravity);
        positioner.set_offset(0, if top { OFFSET } else { -OFFSET });
        positioner.set_constraint_adjustment(ConstraintAdjustment::SlideX);

        let surface = self.compositor.create_surface(qh);
        let surface = popup::Popup::from_surface(None, &positioner, qh, surface, &self.xdg).ok()?;
        self.bars[index].layer.get_popup(surface.xdg_popup());
        Some(surface)
    }

    /// Lets the pointer pass through to whatever is underneath.
    pub fn ignore_pointer(&self, surface: &wl_surface::WlSurface) {
        if let Ok(nothing) = Region::new(&self.compositor) {
            surface.set_input_region(Some(nothing.wl_region()));
        }
    }

    /// Opens a popup, replacing any other. With the serial of a press, it
    /// also takes the keyboard and closes on a click elsewhere.
    pub fn open_popup(
        &mut self,
        qh: &QueueHandle<Self>,
        index: usize,
        kind: Kind,
        serial: Option<u32>,
    ) {
        self.close_launcher(qh);
        // The new one takes its place at once.
        self.take_popup(qh);
        self.closing_popup = None;
        let Some(built) = self.build(index, &kind) else {
            return;
        };
        let bar = &self.bars[index];
        let area = match &kind {
            Kind::Menu(app) | Kind::Previews(app) => bar.taskbar.anchor(app),
            Kind::Overflow => bar.taskbar.more_area(),
            Kind::Mixer => bar.tool_area(Tool::Volume),
            Kind::Network => bar.tool_area(Tool::Network),
            Kind::Bluetooth => bar.tool_area(Tool::Bluetooth),
            Kind::Tooltip(tool) => bar.tool_area(*tool),
        };
        let (parent, scale) = (bar.layer.wl_surface().clone(), bar.scale);
        let Some(area) = area else {
            return;
        };
        let Some(surface) = self.popup_surface(qh, index, area, built.content.size()) else {
            return;
        };
        if built.passive {
            self.ignore_pointer(surface.wl_surface());
        }
        let grab = serial.zip(self.seat.as_ref());
        if let Some((serial, seat)) = grab {
            surface.xdg_popup().grab(seat, serial);
        }
        surface.wl_surface().commit();

        let top = self.edge == Anchor::TOP;
        let mixer = self
            .volume
            .as_ref()
            .filter(|_| kind == Kind::Mixer)
            .map(|v| Mixer::new(&v.sound, top));
        let kind_is_network = kind == Kind::Network;
        let kind_is_tip = kind == Kind::Tooltip(Tool::Network);
        let kind_is_bluetooth = kind == Kind::Bluetooth;
        let open = OpenPopup {
            mixer,
            surface,
            parent,
            content: built.content,
            actions: built.actions,
            grabbed: grab.is_some(),
            kind,
            windows: built.windows,
            area,
            appear: Tween::appear(Instant::now()),
            scale,
            configured: false,
            frame_pending: false,
            stale: None,
        };
        self.start_captures(qh, &open);
        self.popup = Some(open);
        if kind_is_network {
            self.list_networks(true);
        }
        if kind_is_bluetooth {
            self.list_bluetooth(true);
        }
        if kind_is_tip {
            self.watch_traffic(qh);
        }
        // The bar holds the keyboard only while it is needed.
        self.update_keyboard(index);
        self.draw(qh, index);
    }

    /// Stops using the popup and hands it back, still on screen.
    fn take_popup(&mut self, qh: &QueueHandle<Self>) -> Option<OpenPopup> {
        let open = self.popup.take()?;
        self.captures.clear();
        if open.kind == Kind::Network {
            self.list_networks(false);
        }
        if open.kind == Kind::Bluetooth {
            self.list_bluetooth(false);
        }
        if let Some(index) = self.bar_index(&open.parent) {
            self.update_keyboard(index);
            self.draw(qh, index);
        }
        Some(open)
    }

    /// Closes the popup, which fades out.
    pub fn close_popup(&mut self, qh: &QueueHandle<Self>) {
        let Some(mut open) = self.take_popup(qh) else {
            return;
        };
        if motion::reduced() || !open.configured {
            return; // Dropping it destroys the surface.
        }
        if open.grabbed {
            // A grab ends only with its surface, and after a click elsewhere
            // the compositor has already hidden it. Fade a stand-in instead.
            let Some(index) = self.bar_index(&open.parent) else {
                return;
            };
            let size = open.content.size();
            let Some(surface) = self.popup_surface(qh, index, open.area, size) else {
                return;
            };
            self.ignore_pointer(surface.wl_surface());
            surface.wl_surface().commit();
            open.stale = Some(mem::replace(&mut open.surface, surface));
            open.grabbed = false;
            open.configured = false;
            open.frame_pending = false;
            self.closing_popup = Some(open);
        } else {
            open.appear.vanish(Instant::now());
            self.ignore_pointer(open.surface.wl_surface());
            self.closing_popup = Some(open);
            self.draw_closing_popup(qh);
        }
    }

    /// It comes out of the bar.
    fn popup_toward(&self) -> f32 {
        if self.edge == Anchor::TOP {
            -1.0
        } else {
            1.0
        }
    }

    pub fn draw_popup(&mut self, qh: &QueueHandle<Self>) {
        let toward = self.popup_toward();
        if let Some(open) = &mut self.popup {
            // Only the visible panel takes the pointer.
            if let Some(panel) = open.content.visible {
                if let Ok(region) = Region::new(&self.compositor) {
                    region.add(
                        panel.x as i32,
                        panel.y as i32,
                        panel.width as i32,
                        panel.height as i32,
                    );
                    open.surface
                        .wl_surface()
                        .set_input_region(Some(region.wl_region()));
                }
            }
            if let Some(mixer) = &open.mixer {
                if let Ok(region) = Region::new(&self.compositor) {
                    let panel = mixer.panel(Instant::now());
                    region.add(
                        panel.x as i32,
                        panel.y as i32,
                        panel.width as i32,
                        panel.height as i32,
                    );
                    if let Some(menu) = mixer.menu_area() {
                        region.add(
                            menu.x as i32,
                            menu.y as i32,
                            menu.width as i32,
                            menu.height as i32,
                        );
                    }
                    open.surface
                        .wl_surface()
                        .set_input_region(Some(region.wl_region()));
                }
            }
            open.draw(qh, &mut self.pool, &self.theme, &mut self.assets, toward);
        }
    }

    fn draw_closing_popup(&mut self, qh: &QueueHandle<Self>) {
        let toward = self.popup_toward();
        if let Some(open) = &mut self.closing_popup {
            open.draw(qh, &mut self.pool, &self.theme, &mut self.assets, toward);
        }
    }

    /// Returns whether the frame was for a popup.
    pub fn popup_frame(&mut self, qh: &QueueHandle<Self>, surface: &wl_surface::WlSurface) -> bool {
        if let Some(open) = &mut self.popup {
            if open.surface.wl_surface() == surface {
                open.frame_pending = false;
                self.draw_popup(qh);
                return true;
            }
        }
        if let Some(open) = &mut self.closing_popup {
            if open.surface.wl_surface() == surface {
                open.frame_pending = false;
                if open.appear.animating(Instant::now()) {
                    self.draw_closing_popup(qh);
                } else {
                    self.closing_popup = None;
                }
                return true;
            }
        }
        false
    }

    /// Drops the popups of a bar that is going away.
    pub fn forget_popups(&mut self, bar: &wl_surface::WlSurface) {
        if self.popup.as_ref().is_some_and(|p| &p.parent == bar) {
            self.popup = None;
            self.captures.clear();
            self.list_networks(false);
            self.list_bluetooth(false);
        }
        if self
            .closing_popup
            .as_ref()
            .is_some_and(|p| &p.parent == bar)
        {
            self.closing_popup = None;
        }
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
        } else if let Some(open) = self
            .closing_popup
            .as_mut()
            .filter(|open| &open.surface == surface)
        {
            open.configured = true;
            // The fade starts once there is something to show it on.
            open.appear.vanish(Instant::now());
            self.draw_closing_popup(qh);
            if let Some(open) = &mut self.closing_popup {
                open.stale = None;
            }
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
        if self
            .closing_popup
            .as_ref()
            .is_some_and(|open| &open.surface == surface)
        {
            self.closing_popup = None;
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
