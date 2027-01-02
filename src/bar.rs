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
        layout::{icon, Element},
        state::{Input, Rect},
        theme,
    },
    widgets::{clock, taskbar::Taskbar},
};

const MARGIN: u32 = theme::SPACE_S;
const CLOCK_PADDING: u32 = theme::SPACE_S;
const CLOCK_TEXT: theme::Type = theme::CAPTION;
const DATE_TEXT: theme::Type = theme::CAPTION_MUTED;
const WIDEST_TIME: &str = "00:00 PM";

#[derive(Clone, Copy, PartialEq)]
pub enum Stop {
    Launcher,
    Task(usize),
    Tool(Tool),
    Clock,
}

pub struct Bar {
    pub output: wl_output::WlOutput,
    pub layer: LayerSurface,
    pub width: u32,
    pub scale: i32,
    pub launcher: Button,
    pub taskbar: Taskbar,
    pub network: Option<Button>,
    pub bluetooth: Option<Button>,
    pub bell: Option<Button>,
    pub copies: Option<Button>,
    pub volume: Option<Button>,
    pub battery: Option<Button>,
    pub minimize: Option<Button>,
    pub clock: Button,
    laid_width: u32,
    pub pointer: Option<(f64, f64)>,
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
            Tool::Battery => self.battery.as_ref().map(Button::area),
            Tool::Notifications => self.bell.as_ref().map(Button::area),
            Tool::Minimize => self.minimize.as_ref().map(Button::area),
            Tool::Clipboard => self.copies.as_ref().map(Button::area),
        }
    }

    pub fn tool_at(&self, x: f64, y: f64) -> Option<Tool> {
        [
            Tool::Launcher,
            Tool::More,
            Tool::Network,
            Tool::Bluetooth,
            Tool::Volume,
            Tool::Notifications,
            Tool::Minimize,
            Tool::Clipboard,
            Tool::Battery,
        ]
        .into_iter()
        .find(|&tool| self.tool_area(tool).is_some_and(|a| a.contains(x, y)))
    }

    pub fn stops(&self) -> Vec<Stop> {
        let tasks = (0..self.taskbar.count()).map(Stop::Task);
        let shown = |tool: &Tool| self.tool_area(*tool).is_some();
        let leading = [Tool::Notifications, Tool::Clipboard]
            .into_iter()
            .filter(shown)
            .map(Stop::Tool);
        let trailing = [Tool::Volume, Tool::Network, Tool::Bluetooth, Tool::Battery]
            .into_iter()
            .filter(shown)
            .map(Stop::Tool);
        let minimize = self
            .minimize
            .as_ref()
            .filter(|button| !button.state.disabled)
            .map(|_| Stop::Tool(Tool::Minimize));
        std::iter::once(Stop::Launcher)
            .chain(leading)
            .chain(tasks)
            .chain(trailing)
            .chain([Stop::Clock])
            .chain(minimize)
            .collect()
    }

    pub fn focus(&mut self, stop: Option<Stop>) {
        self.taskbar.focus(match stop {
            Some(Stop::Task(position)) => Some(position),
            _ => None,
        });
        self.launcher.state.focused = stop == Some(Stop::Launcher);
        self.clock.state.focused = stop == Some(Stop::Clock);
        for (tool, button) in [
            (Tool::Clipboard, &mut self.copies),
            (Tool::Notifications, &mut self.bell),
            (Tool::Volume, &mut self.volume),
            (Tool::Network, &mut self.network),
            (Tool::Bluetooth, &mut self.bluetooth),
            (Tool::Battery, &mut self.battery),
            (Tool::Minimize, &mut self.minimize),
        ] {
            if let Some(button) = button {
                button.state.focused = stop == Some(Stop::Tool(tool));
            }
        }
    }
}

fn place_leading(bar: &mut Bar) -> u32 {
    let launcher = bar.launcher.area();
    let mut right = launcher.x + launcher.width;
    for button in [&mut bar.bell, &mut bar.copies].into_iter().flatten() {
        right += button::SPACING;
        button.set_x(right);
        right += button.area().width;
    }
    right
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
        layer.set_size(0, theme::BAR_HEIGHT);
        layer.set_exclusive_zone(theme::BAR_HEIGHT as i32);
        layer.commit();
        let launcher = Button::tray(MARGIN, icon(Icon::Launcher));
        let mut clock = Button::sized(Rect::default(), Element::Row(Vec::new()));
        clock.state.subtle = true;
        self.bars.push(Bar {
            output,
            layer,
            width: 0,
            scale: 1,
            frame_pending: false,
            taskbar: Taskbar::default(),
            pointer: None,
            launcher,
            clock,
            laid_width: 0,
            network: None,
            bluetooth: None,
            bell: None,
            copies: self
                .history
                .available()
                .then(|| Button::tray(0, icon(Icon::Clipboard))),
            volume: None,
            battery: None,
            minimize: self
                .can_minimize
                .then(|| Button::tray(0, icon(Icon::Desktop))),
        });
        self.show_network(self.bars.len() - 1);
        self.show_bluetooth(self.bars.len() - 1);
        self.show_volume(self.bars.len() - 1);
        self.show_bell(self.bars.len() - 1);
        self.show_battery(self.bars.len() - 1);
        self.update_taskbar(self.bars.len() - 1);
    }

    fn clock_width(&mut self) -> u32 {
        let [time, date] = &self.time;
        let text = &mut self.assets.text;
        let widest = text.measure(WIDEST_TIME, CLOCK_TEXT).0;
        time.width(text, CLOCK_TEXT)
            .max(date.width(text, DATE_TEXT))
            .max(widest)
    }

    fn place_clock(&mut self, index: usize) -> u32 {
        let meters = self.timing.meters.width(Instant::now());
        let clock_width = self.clock_width();
        let bar = &mut self.bars[index];
        let mut right = bar.width.saturating_sub(MARGIN);
        if let Some(minimize) = &mut bar.minimize {
            right = right.saturating_sub(minimize.area().width);
            minimize.set_x(right);
            right = right.saturating_sub(button::SPACING);
        }
        let width = meters + clock_width + 2 * CLOCK_PADDING;
        let left = right.saturating_sub(width);
        bar.clock.place(Rect {
            x: left,
            y: (theme::BAR_HEIGHT - button::HEIGHT) / 2,
            width,
            height: button::HEIGHT,
        });
        left
    }

    fn widgets_x(&mut self, index: usize) -> u32 {
        let mut left = self.place_clock(index);
        let bar = &mut self.bars[index];
        let status = [&mut bar.battery, &mut bar.bluetooth, &mut bar.network];
        for button in status.into_iter().flatten() {
            left = left.saturating_sub(button::SPACING + button.area().width);
            button.set_x(left);
        }
        if let Some(volume) = &mut self.bars[index].volume {
            left = left.saturating_sub(button::SPACING + volume.area().width);
            volume.set_x(left);
        }
        left
    }

    pub fn tick_clock(&mut self, qh: &QueueHandle<Self>) {
        clock::show(&mut self.time);
        for index in 0..self.bars.len() {
            self.update_taskbar(index);
            self.draw(qh, index);
        }
    }

    pub fn update_taskbar(&mut self, index: usize) -> bool {
        let apps = self.windows.apps();
        let entries = self.order.entries(&apps);
        let right = self.widgets_x(index).saturating_sub(button::SPACING);
        let bar = &mut self.bars[index];
        if let Some(minimize) = &mut bar.minimize {
            minimize.state.disabled = apps.is_empty();
        }
        let left = place_leading(bar) + button::SPACING;
        let changed = bar.taskbar.update(
            &entries,
            bar.width,
            (left, right),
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

    fn follow_meters(&mut self, index: usize) {
        let width = self.timing.meters.width(Instant::now());
        if self.bars[index].laid_width != width {
            self.bars[index].laid_width = width;
            self.update_taskbar(index);
        }
    }

    pub fn draw(&mut self, qh: &QueueHandle<Self>, index: usize) {
        if self.bars[index].width == 0 {
            return;
        }
        self.follow_meters(index);
        let bar = &mut self.bars[index];
        let width = bar.width as i32 * bar.scale;
        let height = theme::BAR_HEIGHT as i32 * bar.scale;
        self.place_clock(index);
        let clock_width = self.clock_width();
        self.keep_bar_focus(index);
        let top_edge = self.edge == Anchor::TOP;
        let opened = self
            .popup
            .as_ref()
            .filter(|p| &p.parent == self.bars[index].layer.wl_surface())
            .map(|p| p.kind.clone());
        let shows = |kind: Kind| opened == Some(kind);
        let bar = &mut self.bars[index];
        bar.clock.state.set_active(shows(Kind::Calendar));
        bar.taskbar.set_more_active(shows(Kind::Overflow));
        for (button, kind) in [
            (&mut bar.copies, Kind::Clipboard),
            (&mut bar.bell, Kind::Notifications),
            (&mut bar.bluetooth, Kind::Bluetooth),
            (&mut bar.battery, Kind::Battery),
            (&mut bar.volume, Kind::Mixer),
            (&mut bar.network, Kind::Network),
        ] {
            if let Some(button) = button {
                button.state.set_active(shows(kind));
            }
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
        if let Some((x, y)) = bar.pointer.filter(|_| !bar.taskbar.dragging()) {
            bar.taskbar.handle(Input::At(x, y));
        }
        if let Some(mut pixmap) = PixmapMut::from_bytes(canvas, width as u32, height as u32) {
            let scale = bar.scale as u32;
            bar.launcher
                .paint(&mut pixmap, &self.theme, &mut self.assets, scale, now);
            bar.taskbar
                .paint(&mut pixmap, &self.theme, &mut self.assets, scale, now);
            let widgets = [
                &bar.network,
                &bar.bluetooth,
                &bar.volume,
                &bar.battery,
                &bar.bell,
                &bar.copies,
                &bar.minimize,
            ];
            for button in widgets.into_iter().flatten() {
                button.paint(&mut pixmap, &self.theme, &mut self.assets, scale, now);
            }
            bar.clock
                .paint(&mut pixmap, &self.theme, &mut self.assets, scale, now);
            let [time, date] = &self.time;
            let text = &mut self.assets.text;
            let time_height = text.measure("", CLOCK_TEXT).1;
            let date_height = if clock::date_hidden() {
                0
            } else {
                text.measure("", DATE_TEXT).1
            };
            let right = bar.clock.area().x + bar.clock.area().width - CLOCK_PADDING;
            let top = theme::BAR_HEIGHT.saturating_sub(time_height + date_height) / 2;
            for (line, size, y) in [
                (time, CLOCK_TEXT, top),
                (date, DATE_TEXT, top + time_height),
            ] {
                let color = size.color(&self.theme);
                line.paint_ending_at(&mut pixmap, text, size, scale, color, (right, y), now);
            }
            let column = right.saturating_sub(clock_width);
            let meters = &self.timing.meters;
            meters.paint(
                &mut pixmap,
                &self.theme,
                &mut self.assets,
                scale,
                column,
                now,
            );
        }

        let surface = bar.layer.wl_surface();
        let widgets = [
            &bar.network,
            &bar.bluetooth,
            &bar.volume,
            &bar.battery,
            &bar.bell,
            &bar.copies,
            &bar.minimize,
        ];
        let moving = bar.launcher.animating(now)
            || bar.taskbar.animating(now)
            || bar.clock.animating(now)
            || self.timing.meters.animating(now)
            || self.time.iter().any(|line| line.animating(now))
            || widgets
                .into_iter()
                .flatten()
                .any(|button| button.animating(now));
        if !bar.frame_pending && moving {
            surface.frame(qh, surface.clone());
            bar.frame_pending = true;
        }
        surface.set_buffer_scale(bar.scale);
        surface.damage_buffer(0, 0, width, height);
        buffer.attach_to(surface).expect("failed to attach buffer");
        bar.layer.commit();
    }
}
