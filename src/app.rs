use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_layer, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, delegate_shm, delegate_subcompositor,
    output::{OutputHandler, OutputState},
    reexports::calloop::LoopHandle,
    reexports::client::protocol::{wl_keyboard, wl_pointer, wl_seat},
    reexports::client::{
        protocol::{wl_output, wl_surface},
        Connection, QueueHandle,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        pointer::{
            CursorIcon, PointerEvent, PointerEventKind, PointerHandler, ThemeSpec, ThemedPointer,
        },
        Capability, SeatHandler, SeatState,
    },
    shell::{
        wlr_layer::{Anchor, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
        xdg::XdgShell,
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
    subcompositor::SubcompositorState,
};

use crate::{
    bar::Bar,
    control::Control,
    keyboard::Keyboard,
    overlay::Overlay,
    popup::OpenPopup,
    services::{
        apps::Catalog, capture::Captures, clipboard::Clipboard, history::History, order::Order,
        windows::Windows,
    },
    ui::{theme, Assets},
};

pub struct Coral {
    pub registry: RegistryState,
    pub outputs: OutputState,
    pub compositor: CompositorState,
    pub subcompositor: SubcompositorState,
    pub layer_shell: LayerShell,
    pub xdg: XdgShell,
    pub shm: Shm,
    pub pool: SlotPool,
    pub edge: Anchor,
    pub theme: theme::Theme,
    pub config: crate::config::Config,
    pub settings: Option<crate::widgets::settings::Settings>,
    pub transition: Option<crate::transition::Transition>,
    pub date_shown: crate::ui::motion::Tween,
    pub seconds_shown: crate::ui::motion::Tween,
    pub seconds: String,
    pub clock_timer: Option<smithay_client_toolkit::reexports::calloop::RegistrationToken>,
    pub seats: SeatState,
    pub pointer: Option<ThemedPointer>,
    pub cursor: CursorIcon,
    pub seat: Option<wl_seat::WlSeat>,
    pub keyboard_device: Option<wl_keyboard::WlKeyboard>,
    pub keyboard: Keyboard,
    pub clipboard: Clipboard,
    pub history: History,
    pub clipboard_view: crate::widgets::clipboard::Panel,
    pub calendar: crate::widgets::clock::calendar::Calendar,
    pub timing: crate::widgets::clock::timer::Timing,
    pub control: Control,
    pub order: Order,
    pub catalog: Catalog,
    pub captures: Captures,
    pub handle: LoopHandle<'static, Coral>,
    pub qh: QueueHandle<Coral>,
    pub popup: Option<OpenPopup>,
    pub closing_popup: Option<OpenPopup>,
    pub overlay: Option<Overlay>,
    pub closing_overlay: Option<Overlay>,
    pub ime: crate::ime::Ime,
    pub windows: Windows,
    pub can_minimize: bool,
    pub time: [String; 2],
    pub launches: crate::services::launches::Launches,
    pub battery: Option<crate::services::battery::Battery>,
    pub volume: Option<crate::widgets::volume::Volume>,
    pub network: Option<crate::widgets::network::Widget>,
    pub bluetooth: Option<crate::widgets::bluetooth::Widget>,
    pub notifications: Option<crate::widgets::notifications::Widget>,
    pub toast: Option<crate::widgets::notifications::toast::Toast>,
    pub osds: Vec<crate::widgets::osd::Osd>,
    pub activation: Option<smithay_client_toolkit::activation::ActivationState>,
    pub assets: Assets,
    pub bars: Vec<Bar>,
}

impl LayerShellHandler for Coral {
    fn closed(&mut self, _: &Connection, qh: &QueueHandle<Self>, layer: &LayerSurface) {
        self.forget_popups(layer.wl_surface());
        self.forget_toast(qh, layer);
        self.forget_osd(qh, layer);
        if self
            .overlay
            .as_ref()
            .is_some_and(|o| o.owns(layer.wl_surface()))
        {
            self.close_launcher(qh);
        }
        self.closing_overlay = None;
        self.bars.retain(|bar| &bar.layer != layer);
    }

    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        if self.configure_overlay(qh, layer, configure.new_size) {
            return;
        }
        if self.configure_toast(qh, layer) || self.configure_osd(qh, layer) {
            return;
        }
        let Some(index) = self.bars.iter().position(|bar| &bar.layer == layer) else {
            return;
        };
        self.bars[index].width = configure.new_size.0;
        self.update_taskbar(index);
        self.draw(qh, index);
    }
}

impl OutputHandler for Coral {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.add_bar(qh, output);
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn output_destroyed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.close_launcher(&self.qh.clone());
        self.closing_overlay = None;
        if let Some(index) = self.bars.iter().position(|bar| bar.output == output) {
            let bar = self.bars.remove(index);
            self.forget_popups(bar.layer.wl_surface());
        }
    }
}

impl CompositorHandler for Coral {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        scale: i32,
    ) {
        if self.settings_scale(qh, surface, scale) {
            return;
        }
        if self.overlay_scale(qh, surface, scale) || self.toast_scale(qh, surface, scale) {
            return;
        }
        if self.osd_scale(qh, surface, scale) {
            return;
        }
        let Some(index) = self
            .bars
            .iter()
            .position(|bar| bar.layer.wl_surface() == surface)
        else {
            return;
        };
        self.bars[index].scale = scale;
        self.draw(qh, index);
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }

    fn frame(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        _: u32,
    ) {
        if self.popup_frame(qh, surface) || self.settings_frame(qh, surface) {
            return;
        }
        if self.overlay_frame(qh, surface) || self.toast_frame(qh, surface) {
            return;
        }
        if self.osd_frame(qh, surface) {
            return;
        }
        let Some(index) = self
            .bars
            .iter()
            .position(|bar| bar.layer.wl_surface() == surface)
        else {
            return;
        };
        self.bars[index].frame_pending = false;
        self.draw(qh, index);
    }

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl ShmHandler for Coral {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Coral {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

delegate_compositor!(Coral);
delegate_subcompositor!(Coral);
delegate_output!(Coral);
delegate_layer!(Coral);
delegate_shm!(Coral);
delegate_registry!(Coral);

impl SeatHandler for Coral {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer && self.pointer.is_none() {
            let surface = self.compositor.create_surface(qh);
            self.pointer = self
                .seats
                .get_pointer_with_theme(qh, &seat, self.shm.wl_shm(), surface, ThemeSpec::default())
                .ok();
            self.seat = Some(seat.clone());
        }
        if capability == Capability::Keyboard && self.keyboard_device.is_none() {
            self.keyboard_device = Some(seat.get_keyboard(qh, ()));
            self.ime.attach(&seat, qh);
            self.clipboard.attach(&seat, qh);
            self.history.attach(&seat, qh);
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer {
            self.pointer = None;
        }
        if capability == Capability::Keyboard {
            if let Some(keyboard) = self.keyboard_device.take() {
                keyboard.release();
            }
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for Coral {
    fn pointer_frame(
        &mut self,
        connection: &Connection,
        qh: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            self.pointer(qh, event);
            let wanted = if self.overlay.as_ref().is_some_and(|o| o.over_text()) {
                CursorIcon::Text
            } else {
                CursorIcon::Default
            };
            let entered = matches!(event.kind, PointerEventKind::Enter { .. });
            if let Some(pointer) = &self.pointer {
                if entered || wanted != self.cursor {
                    let _ = pointer.set_cursor(connection, wanted);
                    self.cursor = wanted;
                }
            }
        }
    }
}

delegate_seat!(Coral);
delegate_pointer!(Coral);
