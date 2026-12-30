//! Creating and drawing the bar.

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
    ui::{button, button::IconButton, theme},
};

/// One bar on one monitor.
pub struct Bar {
    pub output: wl_output::WlOutput,
    pub layer: LayerSurface,
    pub width: u32,
    pub scale: i32,
    pub launcher: IconButton,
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
        self.bars.push(Bar {
            output,
            layer,
            width: 0,
            scale: 1,
            launcher: IconButton::new(8, (theme::BAR_HEIGHT - button::SIZE) / 2),
        });
    }

    pub fn draw(&mut self, index: usize) {
        let bar = &self.bars[index];
        if bar.width == 0 {
            return; // Not configured yet.
        }
        let width = bar.width as i32 * bar.scale;
        let height = theme::BAR_HEIGHT as i32 * bar.scale;
        let (buffer, canvas) = self
            .pool
            .create_buffer(width, height, width * 4, wl_shm::Format::Argb8888)
            .expect("failed to create buffer");

        for pixel in canvas.chunks_exact_mut(4) {
            pixel.copy_from_slice(&self.theme.bg.to_le_bytes());
        }
        if let Some(mut pixmap) = PixmapMut::from_bytes(canvas, width as u32, height as u32) {
            bar.launcher.paint(
                &mut pixmap,
                &self.theme,
                &mut self.launcher_icon,
                bar.scale as u32,
            );
        }

        let surface = bar.layer.wl_surface();
        surface.set_buffer_scale(bar.scale);
        surface.damage_buffer(0, 0, width, height);
        buffer.attach_to(surface).expect("failed to attach buffer");
        bar.layer.commit();
    }
}
