//! Shared state and Wayland event handlers.

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_layer, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, delegate_shm,
    output::{OutputHandler, OutputState},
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
            BTN_LEFT,
        },
        Capability, SeatHandler, SeatState,
    },
    shell::{
        wlr_layer::{Anchor, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
        xdg::XdgShell,
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};

use crate::{
    bar::Bar,
    keyboard::Keyboard,
    popup::OpenPopup,
    services::windows::Windows,
    ui::{state::Input, theme, Assets},
};

pub struct Coral {
    pub registry: RegistryState,
    pub outputs: OutputState,
    pub compositor: CompositorState,
    pub layer_shell: LayerShell,
    pub xdg: XdgShell,
    pub shm: Shm,
    pub pool: SlotPool,
    pub edge: Anchor,
    pub theme: theme::Theme,
    pub seats: SeatState,
    pub pointer: Option<ThemedPointer>,
    pub seat: Option<wl_seat::WlSeat>,
    pub keyboard_device: Option<wl_keyboard::WlKeyboard>,
    pub keyboard: Keyboard,
    /// Needed to ask for a popup grab.
    pub press_serial: u32,
    pub popup: Option<OpenPopup>,
    pub windows: Windows,
    pub assets: Assets,
    pub bars: Vec<Bar>,
}

impl LayerShellHandler for Coral {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if self
            .popup
            .as_ref()
            .is_some_and(|p| &p.parent == layer.wl_surface())
        {
            self.popup = None;
        }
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
        let Some(index) = self.bars.iter().position(|bar| &bar.layer == layer) else {
            return;
        };
        self.bars[index].width = configure.new_size.0;
        // The taskbar is centered, so it moves with the width.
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
        let popup = &mut self.popup;
        self.bars.retain(|bar| {
            let keep = bar.output != output;
            if !keep
                && popup
                    .as_ref()
                    .is_some_and(|p| &p.parent == bar.layer.wl_surface())
            {
                *popup = None;
            }
            keep
        });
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
        if let Some(open) = &mut self.popup {
            if open.surface.wl_surface() == surface {
                open.frame_pending = false;
                self.draw_popup(qh);
                return;
            }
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
        use PointerEventKind::{Enter, Leave, Motion, Press, Release};

        for event in events {
            if let (Enter { .. }, Some(pointer)) = (&event.kind, &self.pointer) {
                let _ = pointer.set_cursor(connection, CursorIcon::Default);
            }
            let input = match event.kind {
                Enter { .. } | Motion { .. } => Input::At(event.position.0, event.position.1),
                Leave { .. } => Input::Gone,
                Press {
                    button: BTN_LEFT,
                    serial,
                    ..
                } => {
                    self.press_serial = serial;
                    Input::Press
                }
                Release {
                    button: BTN_LEFT, ..
                } => Input::Release,
                _ => continue,
            };
            if let Some(open) = &mut self.popup {
                if open.surface.wl_surface() == &event.surface {
                    let response = open.content.handle(input);
                    self.popup_response(qh, response);
                    continue;
                }
            }
            let Some(index) = self
                .bars
                .iter()
                .position(|bar| bar.layer.wl_surface() == &event.surface)
            else {
                continue;
            };
            // A press elsewhere on the bar closes the popup too.
            let area = self.bars[index].launcher.area();
            if matches!(input, Input::Press) && !area.contains(event.position.0, event.position.1) {
                self.close_popup(qh);
            }
            let bar = &mut self.bars[index];
            match input {
                Input::At(x, y) => bar.pointer = Some((x, y)),
                Input::Gone => bar.pointer = None,
                Input::Press | Input::Release => {}
            }
            let tasks = bar.taskbar.handle(input);
            let response = bar.launcher.handle(input);
            if let (Some(app), Some(seat)) = (&tasks.clicked, &self.seat) {
                self.windows.run(app, seat);
            }
            if response.clicked {
                if self.bars[index].launcher.state.active() {
                    self.close_popup(qh);
                } else {
                    self.open_popup(qh, index, self.press_serial);
                }
            } else if response.redraw || tasks.redraw {
                // Redraw only when the look changes.
                self.draw(qh, index);
            }
        }
    }
}

delegate_seat!(Coral);
delegate_pointer!(Coral);
