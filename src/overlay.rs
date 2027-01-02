use std::time::Instant;

use resvg::tiny_skia::{Pixmap, PixmapMut, PixmapPaint, Transform};
use smithay_client_toolkit::{
    compositor::{CompositorState, Region},
    reexports::client::{
        protocol::{wl_shm, wl_subsurface::WlSubsurface, wl_surface},
        QueueHandle,
    },
    seat::pointer::{BTN_LEFT, BTN_RIGHT},
    shell::{
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerSurface},
        WaylandSurface,
    },
    shm::slot::SlotPool,
};

use crate::{
    app::Coral,
    config::Widget,
    ui::{
        motion::{self, Tween},
        popup::SLIDE,
        state::{Input, Rect},
        text_input::Edit,
        theme::{self, Theme},
        Assets,
    },
    widgets::launcher::{Launcher, Outcome},
};

const MARGIN: u32 = theme::SCREEN_GAP;
const TYPING_OFFSET: u32 = 36;

struct Shade {
    layer: LayerSurface,
}

pub struct Overlay {
    layer: LayerSurface,
    panel: wl_surface::WlSurface,
    place: WlSubsurface,
    shades: Vec<Shade>,
    parent: wl_surface::WlSurface,
    launcher: Launcher,
    right: bool,
    size: (u32, u32),
    scale: i32,
    appear: Tween,
    frame_pending: bool,
    button: u32,
    pointer: Option<(f64, f64)>,
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.place.destroy();
        self.panel.destroy();
    }
}

impl Overlay {
    pub fn owns(&self, surface: &wl_surface::WlSurface) -> bool {
        self.layer.wl_surface() == surface
            || &self.panel == surface
            || self.shades.iter().any(|s| s.layer.wl_surface() == surface)
    }

    pub fn over_text(&self) -> bool {
        self.launcher.over_text()
    }

    pub fn selection(&self) -> Option<String> {
        self.launcher.selection().map(str::to_string)
    }

    fn origin(&self, top: bool) -> (u32, u32) {
        let height = self.launcher.size().1;
        let y = if top {
            MARGIN
        } else {
            self.size.1.saturating_sub(height + MARGIN)
        };
        let x = if self.right {
            self.size.0.saturating_sub(self.launcher.size().0 + MARGIN)
        } else {
            MARGIN
        };
        (x, y)
    }

    fn retire(&mut self, compositor: &CompositorState) {
        self.shades.clear();
        self.layer
            .set_keyboard_interactivity(KeyboardInteractivity::None);
        if let Ok(nothing) = Region::new(compositor) {
            self.layer
                .wl_surface()
                .set_input_region(Some(nothing.wl_region()));
        }
        self.layer.commit();
        self.appear.vanish(Instant::now());
    }

    fn draw(
        &mut self,
        qh: &QueueHandle<Coral>,
        pool: &mut SlotPool,
        theme: &Theme,
        assets: &mut Assets,
        top: bool,
    ) {
        if self.size.0 == 0 || self.size.1 == 0 {
            return;
        }
        let scale = self.scale as u32;
        let panel = self.launcher.size();
        let Some(mut layer) = Pixmap::new(panel.0 * scale, panel.1 * scale) else {
            return;
        };
        let now = Instant::now();
        self.launcher
            .paint(&mut layer.as_mut(), theme, assets, scale, now);
        let (width, height) = (
            (panel.0 * scale) as i32,
            ((panel.1 + SLIDE as u32) * scale) as i32,
        );
        let Ok((buffer, canvas)) =
            pool.create_buffer(width, height, width * 4, wl_shm::Format::Argb8888)
        else {
            return;
        };
        canvas.fill(0);
        let appear = self.appear.value(now);
        let rest = if top { SLIDE } else { 0.0 };
        let slide = SLIDE * (1.0 - appear) * if top { -1.0 } else { 1.0 };
        let down = ((rest + slide) * scale as f32) as i32;
        if let Some(mut pixmap) = PixmapMut::from_bytes(canvas, width as u32, height as u32) {
            let paint = PixmapPaint {
                opacity: appear.clamp(0.0, 1.0),
                ..PixmapPaint::default()
            };
            pixmap.draw_pixmap(0, down, layer.as_ref(), &paint, Transform::identity(), None);
        }
        let surface = &self.panel;
        let moving = self.appear.animating(now) || self.launcher.animating(now);
        if !self.frame_pending && moving {
            surface.frame(qh, surface.clone());
            self.frame_pending = true;
        }
        surface.set_buffer_scale(self.scale);
        surface.damage_buffer(0, 0, width, height);
        if buffer.attach_to(surface).is_ok() {
            surface.commit();
        }
    }
}

impl Coral {
    fn cover(
        &self,
        qh: &QueueHandle<Self>,
        index: usize,
        keyboard: KeyboardInteractivity,
    ) -> LayerSurface {
        let surface = self.compositor.create_surface(qh);
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Overlay,
            Some("coral-launcher"),
            Some(&self.bars[index].output),
        );
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_size(0, 0);
        layer.set_keyboard_interactivity(keyboard);
        layer.commit();
        layer
    }

    pub fn toggle_launcher(&mut self, qh: &QueueHandle<Self>, index: usize) {
        if self.overlay.is_some() {
            self.close_launcher(qh);
            return;
        }
        self.leave_keys(qh);
        self.close_popup(qh);
        self.keyboard.reset_compose();
        let apps = self.catalog.apps();
        let tab = self.config.launcher_tab;
        let launcher = Launcher::open(apps, tab, &self.order, &mut self.assets);
        let layer = self.cover(qh, index, KeyboardInteractivity::Exclusive);
        let shades = (0..self.bars.len())
            .filter(|&other| other != index)
            .map(|other| Shade {
                layer: self.cover(qh, other, KeyboardInteractivity::None),
            })
            .collect();
        let (place, panel) = self
            .subcompositor
            .create_subsurface(layer.wl_surface().clone(), qh);
        place.set_desync();
        self.ignore_pointer(&panel);
        self.closing_overlay = None;
        let bar = &mut self.bars[index];
        bar.launcher.state.set_active(true);
        self.overlay = Some(Overlay {
            layer,
            panel,
            place,
            shades,
            parent: bar.layer.wl_surface().clone(),
            right: self.config.widgets.on_right(Widget::Launcher),
            launcher,
            size: (0, 0),
            scale: bar.scale,
            appear: Tween::appear(Instant::now()),
            frame_pending: false,
            button: 0,
            pointer: None,
        });
        self.draw(qh, index);
    }

    pub fn close_launcher(&mut self, qh: &QueueHandle<Self>) {
        let Some(mut overlay) = self.overlay.take() else {
            return;
        };
        self.ime.disable();
        if let Some(index) = self.bar_index(&overlay.parent) {
            self.bars[index].launcher.state.set_active(false);
            self.draw(qh, index);
        }
        if !motion::reduced() {
            overlay.retire(&self.compositor);
            self.closing_overlay = Some(overlay);
            self.draw_closing_launcher(qh);
        }
    }

    pub fn configure_overlay(
        &mut self,
        qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        size: (u32, u32),
    ) -> bool {
        let top = self.edge == Anchor::TOP;
        let Some(overlay) = &mut self.overlay else {
            return false;
        };
        let main = &overlay.layer == layer;
        if !main && !overlay.shades.iter().any(|s| &s.layer == layer) {
            return false;
        }
        if main {
            overlay.size = size;
            let (x, y) = overlay.origin(top);
            let slack = if top { SLIDE as u32 } else { 0 };
            overlay
                .place
                .set_position(x as i32, y.saturating_sub(slack) as i32);
        }
        let (width, height) = (size.0.max(1) as i32, size.1.max(1) as i32);
        if let Ok((buffer, canvas)) =
            self.pool
                .create_buffer(width, height, width * 4, wl_shm::Format::Argb8888)
        {
            canvas.fill(0);
            let surface = layer.wl_surface();
            surface.damage_buffer(0, 0, width, height);
            if buffer.attach_to(surface).is_ok() {
                surface.commit();
            }
        }
        if main {
            self.draw_launcher(qh);
        }
        true
    }

    pub fn overlay_frame(
        &mut self,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
    ) -> bool {
        if let Some(overlay) = self.overlay.as_mut().filter(|o| o.owns(surface)) {
            overlay.frame_pending = false;
            self.draw_launcher(qh);
            return true;
        }
        if let Some(overlay) = self.closing_overlay.as_mut().filter(|o| o.owns(surface)) {
            overlay.frame_pending = false;
            if overlay.appear.animating(Instant::now()) {
                self.draw_closing_launcher(qh);
            } else {
                self.closing_overlay = None;
            }
            return true;
        }
        false
    }

    pub fn overlay_scale(
        &mut self,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        scale: i32,
    ) -> bool {
        let Some(overlay) = self.overlay.as_mut().filter(|o| o.owns(surface)) else {
            return false;
        };
        if overlay.layer.wl_surface() == surface {
            overlay.scale = scale;
            self.draw_launcher(qh);
        }
        true
    }

    pub fn draw_launcher(&mut self, qh: &QueueHandle<Self>) {
        let top = self.edge == Anchor::TOP;
        if let Some(overlay) = &mut self.overlay {
            overlay.draw(qh, &mut self.pool, &self.theme, &mut self.assets, top);
        }
    }

    fn draw_closing_launcher(&mut self, qh: &QueueHandle<Self>) {
        let top = self.edge == Anchor::TOP;
        if let Some(overlay) = &mut self.closing_overlay {
            overlay.draw(qh, &mut self.pool, &self.theme, &mut self.assets, top);
        }
    }

    fn act(&mut self, qh: &QueueHandle<Self>, outcome: Outcome) {
        match outcome {
            Outcome::Idle => {}
            Outcome::Redraw => {
                if let Some(overlay) = &mut self.overlay {
                    overlay.launcher.refresh(&self.order, &mut self.assets);
                    self.draw_launcher(qh);
                }
            }
            Outcome::Close => self.close_launcher(qh),
            Outcome::Reorder(app, place) => {
                self.order.reorder(&app, place);
                self.order.save();
                self.update_taskbars(qh);
                self.act(qh, Outcome::Redraw);
            }
            Outcome::Settings => {
                self.close_launcher(qh);
                self.open_settings(qh);
            }
            Outcome::Session(action) => {
                self.close_launcher(qh);
                action.run();
            }
            Outcome::Launch(result) => {
                let Some(overlay) = &self.overlay else {
                    return;
                };
                let awaited = overlay.launcher.launch(result);
                self.close_launcher(qh);
                if let Some(app) = awaited {
                    self.expect_window(qh, &app);
                }
            }
            Outcome::Pin(result) => {
                if let Some(overlay) = &mut self.overlay {
                    overlay.launcher.toggle_pin(result, &mut self.order);
                    self.update_taskbars(qh);
                    self.act(qh, Outcome::Redraw);
                }
            }
        }
    }

    pub fn edit(&mut self, qh: &QueueHandle<Self>, edit: Edit) {
        if let Some(overlay) = &mut self.overlay {
            let outcome = overlay.launcher.edit(edit, &self.order, &mut self.assets);
            self.act(qh, outcome);
        } else {
            self.field_edit(qh, edit);
        }
    }

    pub fn compose(&mut self, qh: &QueueHandle<Self>, commit: &str, preedit: String) {
        if let Some(overlay) = &mut self.overlay {
            overlay.launcher.compose(commit, preedit);
            self.act(qh, Outcome::Redraw);
        } else {
            self.field_compose(qh, commit);
        }
    }

    pub fn cursor_area(&self) -> Option<(i32, i32)> {
        let overlay = self.overlay.as_ref()?;
        let (x, y) = overlay.origin(self.edge == Anchor::TOP);
        Some(((x + TYPING_OFFSET) as i32, y as i32))
    }

    pub fn scroll(&mut self, qh: &QueueHandle<Self>, surface: &wl_surface::WlSurface, amount: f64) {
        if let Some(overlay) = &mut self.overlay {
            if overlay.layer.wl_surface() == surface && overlay.launcher.scroll(amount) {
                self.act(qh, Outcome::Redraw);
            }
        }
    }

    pub fn overlay_pointer(
        &mut self,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        input: Input,
        button: u32,
    ) -> bool {
        let top = self.edge == Anchor::TOP;
        let Some(overlay) = self.overlay.as_mut().filter(|o| o.owns(surface)) else {
            return false;
        };
        let press = matches!(input, Input::Press);
        if overlay.layer.wl_surface() != surface {
            if press {
                self.close_launcher(qh);
            }
            return true;
        }
        if press {
            overlay.button = button;
        }
        match input {
            Input::At(x, y) => overlay.pointer = Some((x, y)),
            Input::Gone => overlay.pointer = None,
            Input::Press | Input::Release => {}
        }
        let (x, y) = overlay.origin(top);
        let (width, height) = overlay.launcher.size();
        let input = match input {
            Input::At(at_x, at_y) => Input::At(at_x - x as f64, at_y - y as f64),
            other => other,
        };
        let secondary =
            matches!(input, Input::Press | Input::Release) && overlay.button != BTN_LEFT;
        if secondary && overlay.button != BTN_RIGHT {
            return true;
        }
        let outcome = overlay
            .launcher
            .pointer(input, secondary, &self.order, &mut self.assets);
        let area = Rect {
            x,
            y,
            width,
            height,
        };
        let outside = press && !overlay.pointer.is_some_and(|(x, y)| area.contains(x, y));
        if outside {
            self.close_launcher(qh);
        } else {
            self.act(qh, outcome);
        }
        true
    }
}
