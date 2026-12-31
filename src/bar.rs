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
    popup::{Kind, Tool},
    ui::{
        button,
        button::Button,
        icon::Icon,
        layout::icon,
        state::{Input, Rect},
        theme,
    },
    widgets::{clock, taskbar::Taskbar},
};

/// Space at the right end of the bar.
const MARGIN: u32 = theme::SPACE_S;
const CLOCK_GAP: u32 = theme::SPACE_S;
const CLOCK_TEXT: theme::Type = theme::CAPTION;
const DATE_TEXT: theme::Type = theme::CAPTION_MUTED;

/// One bar on one monitor.
pub struct Bar {
    pub output: wl_output::WlOutput,
    pub layer: LayerSurface,
    pub width: u32,
    pub scale: i32,
    pub launcher: Button,
    pub taskbar: Taskbar,
    pub network: Option<Button>,
    /// Missing without an adapter.
    pub bluetooth: Option<Button>,
    /// Missing without a sound output.
    pub volume: Option<Button>,
    /// Missing where windows cannot be minimized.
    pub minimize: Option<Button>,
    /// Where the pointer is, while it is over this bar.
    pub pointer: Option<(f64, f64)>,
    /// A frame callback is on its way, so do not ask for a second one.
    pub frame_pending: bool,
}

impl Bar {
    pub fn tool_area(&self, tool: Tool) -> Option<Rect> {
        match tool {
            Tool::Launcher => Some(self.launcher.area()),
            Tool::More => self.taskbar.more_area(),
            Tool::Network => self.network.as_ref().map(Button::area),
            Tool::Bluetooth => self.bluetooth.as_ref().map(Button::area),
            Tool::Volume => self.volume.as_ref().map(Button::area),
            Tool::Minimize => self.minimize.as_ref().map(Button::area),
        }
    }

    /// The tool whose button is at (x, y).
    pub fn tool_at(&self, x: f64, y: f64) -> Option<Tool> {
        [
            Tool::Launcher,
            Tool::More,
            Tool::Network,
            Tool::Bluetooth,
            Tool::Volume,
            Tool::Minimize,
        ]
        .into_iter()
        .find(|&tool| self.tool_area(tool).is_some_and(|a| a.contains(x, y)))
    }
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
        let button_y = (theme::BAR_HEIGHT - button::TILE) / 2;
        let launcher = Button::tile(MARGIN, button_y, icon(Icon::Launcher));
        self.bars.push(Bar {
            output,
            layer,
            width: 0,
            scale: 1,
            frame_pending: false,
            taskbar: Taskbar::default(),
            pointer: None,
            launcher,
            network: None,
            bluetooth: None,
            volume: None,
            // Placed once the width is known.
            minimize: self
                .can_minimize
                .then(|| Button::tile(0, button_y, icon(Icon::Desktop))),
        });
        self.show_network(self.bars.len() - 1);
        self.show_bluetooth(self.bars.len() - 1);
        self.show_volume(self.bars.len() - 1);
        self.update_taskbar(self.bars.len() - 1);
    }

    /// Left edge of the clock. Minimize all sits to its right.
    fn clock_x(&mut self, index: usize) -> u32 {
        let (time, date) = self.time.split_once('\n').unwrap_or((&self.time, ""));
        let width = self
            .assets
            .text
            .measure(time, CLOCK_TEXT)
            .0
            .max(self.assets.text.measure(date, DATE_TEXT).0);
        let bar = &mut self.bars[index];
        let mut right = bar.width.saturating_sub(MARGIN);
        if let Some(minimize) = &mut bar.minimize {
            right = right.saturating_sub(minimize.area().width);
            minimize.set_x(right);
            right = right.saturating_sub(CLOCK_GAP);
        }
        right.saturating_sub(width)
    }

    /// Places the widgets left of the clock and returns where they start.
    fn widgets_x(&mut self, index: usize) -> u32 {
        let mut left = self.clock_x(index);
        let mut gap = CLOCK_GAP;
        let bar = &mut self.bars[index];
        // From the right.
        for button in [&mut bar.bluetooth, &mut bar.network].into_iter().flatten() {
            left = left.saturating_sub(gap + button.area().width);
            button.set_x(left);
            gap = button::SPACING;
        }
        if let Some(volume) = &mut self.bars[index].volume {
            left = left.saturating_sub(gap + volume.area().width);
            volume.set_x(left);
        }
        left
    }

    /// Redraws the clock now and at every new minute.
    pub fn tick_clock(&mut self, qh: &QueueHandle<Self>) {
        self.time = clock::text();
        for index in 0..self.bars.len() {
            self.update_taskbar(index);
            self.draw(qh, index);
        }
    }

    /// Returns whether the bar needs redrawing.
    pub fn update_taskbar(&mut self, index: usize) -> bool {
        let apps = self.windows.apps();
        let entries = self.order.entries(&apps);
        let right = self.widgets_x(index).saturating_sub(button::SPACING);
        let bar = &mut self.bars[index];
        let launcher = bar.launcher.area();
        let changed = bar.taskbar.update(
            &entries,
            bar.width,
            (launcher.x + launcher.width + button::SPACING, right),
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
        let clock_x = self.clock_x(index);
        let top_edge = self.edge == Anchor::TOP;
        // Active while its mixer is open.
        let mixing = self
            .popup
            .as_ref()
            .is_some_and(|p| p.mixer.is_some() && &p.parent == self.bars[index].layer.wl_surface());
        let networking = self.popup.as_ref().is_some_and(|p| {
            p.kind == Kind::Network && &p.parent == self.bars[index].layer.wl_surface()
        });
        let browsing = self.popup.as_ref().is_some_and(|p| {
            p.kind == Kind::Bluetooth && &p.parent == self.bars[index].layer.wl_surface()
        });
        let bar = &mut self.bars[index];
        if let Some(bluetooth) = &mut bar.bluetooth {
            bluetooth.state.set_active(browsing);
        }
        if let Some(volume) = &mut bar.volume {
            volume.state.set_active(mixing);
        }
        if let Some(network) = &mut bar.network {
            network.state.set_active(networking);
        }
        let (buffer, canvas) = self
            .pool
            .create_buffer(width, height, width * 4, wl_shm::Format::Argb8888)
            .expect("failed to create buffer");

        for pixel in canvas.as_chunks_mut::<4>().0 {
            *pixel = self.theme.bg.to_le_bytes();
        }
        let line = (width * bar.scale) as usize;
        let pixels = canvas.as_chunks_mut::<4>().0;
        let start = if top_edge { pixels.len() - line } else { 0 };
        pixels[start..start + line].fill(self.theme.border.to_le_bytes());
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
            if let Some(network) = &bar.network {
                network.paint(&mut pixmap, &self.theme, &mut self.assets, scale, now);
            }
            if let Some(bluetooth) = &bar.bluetooth {
                bluetooth.paint(&mut pixmap, &self.theme, &mut self.assets, scale, now);
            }
            if let Some(volume) = &bar.volume {
                volume.paint(&mut pixmap, &self.theme, &mut self.assets, scale, now);
            }
            if let Some(minimize) = &bar.minimize {
                minimize.paint(&mut pixmap, &self.theme, &mut self.assets, scale, now);
            }
            let (time, date) = self.time.split_once('\n').unwrap_or((&self.time, ""));
            let text = &mut self.assets.text;
            let (time_width, time_height) = text.measure(time, CLOCK_TEXT);
            let (date_width, date_height) = text.measure(date, DATE_TEXT);
            let right = clock_x + time_width.max(date_width);
            let top = theme::BAR_HEIGHT.saturating_sub(time_height + date_height) / 2;
            for (line, size, color, width, y) in [
                (
                    time,
                    CLOCK_TEXT,
                    CLOCK_TEXT.color(&self.theme),
                    time_width,
                    top,
                ),
                (
                    date,
                    DATE_TEXT,
                    DATE_TEXT.color(&self.theme),
                    date_width,
                    top + time_height,
                ),
            ] {
                let x = (right - width) * scale;
                text.draw(&mut pixmap, line, size, scale, color, x, y * scale);
            }
        }

        let surface = bar.layer.wl_surface();
        // Frames are only requested while something moves.
        if !bar.frame_pending
            && (bar.launcher.animating(now)
                || bar.taskbar.animating(now)
                || bar.network.as_ref().is_some_and(|n| n.animating(now))
                || bar.bluetooth.as_ref().is_some_and(|b| b.animating(now))
                || bar.volume.as_ref().is_some_and(|v| v.animating(now))
                || bar.minimize.as_ref().is_some_and(|m| m.animating(now)))
        {
            surface.frame(qh, surface.clone());
            bar.frame_pending = true;
        }
        surface.set_buffer_scale(bar.scale);
        surface.damage_buffer(0, 0, width, height);
        buffer.attach_to(surface).expect("failed to attach buffer");
        bar.layer.commit();
    }
}
