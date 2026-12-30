//! Creating and drawing the bar.

use std::time::Instant;

use resvg::tiny_skia::PixmapMut;
use smithay_client_toolkit::{
    reexports::client::{
        protocol::{wl_output, wl_shm},
        QueueHandle,
    },
    shell::{
        wlr_layer::{Anchor, Layer, LayerSurface},
        WaylandSurface,
    },
};

use crate::{
    app::Coral,
    ui::{
        button,
        button::Button,
        icon::Icon,
        layout::{icon, label, Element},
        state::Input,
        theme,
    },
    widgets::taskbar::Taskbar,
};

/// One bar on one monitor.
pub struct Bar {
    pub output: wl_output::WlOutput,
    pub layer: LayerSurface,
    pub width: u32,
    pub scale: i32,
    pub launcher: Button,
    pub taskbar: Taskbar,
    /// Where the pointer is, while it is over this bar.
    pub pointer: Option<(f64, f64)>,
    /// A frame callback is on its way, so do not ask for a second one.
    pub frame_pending: bool,
}

impl Coral {
    pub fn add_bar(&mut self, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        let surface = self.compositor.create_surface(qh);
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Top,
            Some("coral"),
            Some(&output),
        );
        layer.set_anchor(self.edge | Anchor::LEFT | Anchor::RIGHT);
        // Width 0 lets the compositor stretch the bar across the screen.
        layer.set_size(0, theme::BAR_HEIGHT);
        layer.set_exclusive_zone(theme::BAR_HEIGHT as i32);
        layer.commit();
        // Temporary: `--demo` shows a label until the clock needs one.
        let content = if std::env::args().any(|arg| arg == "--demo") {
            Element::Row(vec![
                icon(Icon::Launcher),
                label("Coral AVATo 12:45 🪸 日本語 مرحبا"),
            ])
        } else {
            icon(Icon::Launcher)
        };
        self.bars.push(Bar {
            output,
            layer,
            width: 0,
            scale: 1,
            frame_pending: false,
            taskbar: Taskbar::default(),
            pointer: None,
            launcher: Button::new(
                8,
                (theme::BAR_HEIGHT - button::HEIGHT) / 2,
                content,
                &mut self.assets.text,
            ),
        });
        self.update_taskbar(self.bars.len() - 1);
    }

    /// Returns whether the bar needs redrawing.
    pub fn update_taskbar(&mut self, index: usize) -> bool {
        let apps = self.windows.apps();
        let entries = self.order.entries(&apps);
        let bar = &mut self.bars[index];
        let launcher = bar.launcher.area();
        let changed = bar.taskbar.update(
            &entries,
            bar.width,
            launcher.x + launcher.width + button::SPACING,
            (theme::BAR_HEIGHT - button::TILE) / 2,
        );
        if changed {
            for app in &apps {
                self.set_targets(index, &app.id);
            }
        }
        changed
    }

    pub fn update_taskbars(&mut self, qh: &QueueHandle<Self>) {
        for index in 0..self.bars.len() {
            if self.update_taskbar(index) {
                self.draw(qh, index);
            }
        }
        self.refresh_popup(qh);
    }

    pub fn draw(&mut self, qh: &QueueHandle<Self>, index: usize) {
        let bar = &mut self.bars[index];
        if bar.width == 0 {
            return; // Not configured yet.
        }
        let width = bar.width as i32 * bar.scale;
        let height = theme::BAR_HEIGHT as i32 * bar.scale;
        let (buffer, canvas) = self
            .pool
            .create_buffer(width, height, width * 4, wl_shm::Format::Argb8888)
            .expect("failed to create buffer");

        for pixel in canvas.as_chunks_mut::<4>().0 {
            *pixel = self.theme.bg.to_le_bytes();
        }
        let now = Instant::now();
        bar.taskbar.tick(now);
        // Buttons may have moved under a resting pointer.
        if let Some((x, y)) = bar.pointer.filter(|_| !bar.taskbar.dragging()) {
            bar.taskbar.handle(Input::At(x, y));
        }
        if let Some(mut pixmap) = PixmapMut::from_bytes(canvas, width as u32, height as u32) {
            let scale = bar.scale as u32;
            bar.launcher
                .paint(&mut pixmap, &self.theme, &mut self.assets, scale, now);
            bar.taskbar
                .paint(&mut pixmap, &self.theme, &mut self.assets, scale, now);
        }

        let surface = bar.layer.wl_surface();
        // Frames are only requested while something moves.
        if !bar.frame_pending && (bar.launcher.animating(now) || bar.taskbar.animating(now)) {
            surface.frame(qh, surface.clone());
            bar.frame_pending = true;
        }
        surface.set_buffer_scale(bar.scale);
        surface.damage_buffer(0, 0, width, height);
        buffer.attach_to(surface).expect("failed to attach buffer");
        bar.layer.commit();
    }
}
