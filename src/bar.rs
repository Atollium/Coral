use std::time::Instant;

use resvg::tiny_skia::PixmapMut;
use smithay_client_toolkit::{
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        client::{
            protocol::{wl_output, wl_shm},
            QueueHandle,
        },
    },
    shell::{
        wlr_layer::{Anchor, Layer, LayerSurface},
        WaylandSurface,
    },
};

use crate::{
    app::Coral,
    config::{Widget, Widgets},
    popup::{Kind, Tool},
    ui::{
        button,
        button::Button,
        icon::Icon,
        layout::{icon, Element},
        state::{Input, Rect},
        theme,
    },
    ui::{faded, motion, motion::Tween},
    widgets::{
        clock::{self, meters::Beside},
        taskbar::Taskbar,
    },
};

const MARGIN: u32 = theme::SPACE_S;
const CLOCK_PADDING: u32 = theme::SPACE_S;
const CLOCK_TEXT: theme::Type = theme::CAPTION;
const DATE_TEXT: theme::Type = theme::CAPTION_MUTED;
const WIDEST_TIME: &str = "00:00 PM";
const WIDEST_SECONDS: &str = ":00";

#[derive(Clone, Copy, PartialEq)]
pub enum Stop {
    Launcher,
    Task(usize),
    Tool(Tool),
    Clock,
}

fn tool(widget: Widget) -> Option<Tool> {
    Some(match widget {
        Widget::Launcher => Tool::Launcher,
        Widget::Notifications => Tool::Notifications,
        Widget::Clipboard => Tool::Clipboard,
        Widget::Volume => Tool::Volume,
        Widget::Network => Tool::Network,
        Widget::Bluetooth => Tool::Bluetooth,
        Widget::Battery => Tool::Battery,
        Widget::Desktop => Tool::Minimize,
        Widget::Clock => return None,
    })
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
    /// Where each widget was, and on which side, when the order last changed.
    moves: Vec<(Widget, f32, bool, bool)>,
    hidden: Vec<Tool>,
    moved: Tween,
    pub pointer: Option<(f64, f64)>,
    pub frame_pending: bool,
}

impl Bar {
    pub fn offers(&self, widget: Widget) -> bool {
        match widget {
            Widget::Launcher | Widget::Clock => true,
            Widget::Notifications => self.bell.is_some(),
            Widget::Clipboard => self.copies.is_some(),
            Widget::Volume => self.volume.is_some(),
            Widget::Network => self.network.is_some(),
            Widget::Bluetooth => self.bluetooth.is_some(),
            Widget::Battery => self.battery.is_some(),
            Widget::Desktop => self.minimize.is_some(),
        }
    }

    pub fn tool_area(&self, tool: Tool) -> Option<Rect> {
        if self.hidden.contains(&tool) {
            return None;
        }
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

    fn widget(&mut self, widget: Widget) -> Option<&mut Button> {
        match widget {
            Widget::Launcher => Some(&mut self.launcher),
            Widget::Clock => Some(&mut self.clock),
            Widget::Notifications => self.bell.as_mut(),
            Widget::Clipboard => self.copies.as_mut(),
            Widget::Volume => self.volume.as_mut(),
            Widget::Network => self.network.as_mut(),
            Widget::Bluetooth => self.bluetooth.as_mut(),
            Widget::Battery => self.battery.as_mut(),
            Widget::Desktop => self.minimize.as_mut(),
        }
    }

    /// Starts moving the widgets from where they are now to their new places.
    pub fn rearrange(&mut self, old: Widgets) {
        let now = Instant::now();
        let mut moves = Vec::new();
        for (side, right) in [(old.left(), false), (old.right(), true)] {
            for &widget in side {
                if let Some(button) = self.widget(widget) {
                    moves.push((widget, button.area().x as f32, right, old.shows(widget)));
                }
            }
        }
        self.moves = moves;
        self.moved = Tween::new(0.0);
        self.moved.go(1.0, motion::ROLL, now);
    }

    /// Draws each moving widget part way: sliding along its own side, or fading
    /// out of one side and into the other.
    fn settle(&mut self, widgets: Widgets, now: Instant) {
        let t = self.moved.value(now).clamp(0.0, 1.0);
        let away = self.width + theme::CONTROL_L;
        self.hidden.clear();
        for side in [widgets.left(), widgets.right()] {
            for &widget in side {
                let shown = widgets.shows(widget);
                if !shown {
                    self.hidden.extend(tool(widget));
                }
                let before = self.moves.iter().find(|m| m.0 == widget).copied();
                let Some(button) = self.widget(widget) else {
                    continue;
                };
                let to = button.area().x as f32;
                let (x, presence) = match before {
                    Some((_, from, was_right, true)) if shown => {
                        if was_right == widgets.on_right(widget) {
                            (from + (to - from) * t, 1.0)
                        } else if t < 0.5 {
                            (from, 1.0 - 2.0 * t)
                        } else {
                            (to, 2.0 * t - 1.0)
                        }
                    }
                    Some((_, _, _, false)) if shown => (to, t),
                    Some((_, from, _, true)) if t < 1.0 => (from, 1.0 - t),
                    _ if shown => (to, 1.0),
                    _ => (away as f32, 0.0),
                };
                button.set_x(x.round().max(0.0) as u32);
                button.presence = presence;
            }
        }
        if !self.moved.animating(now) {
            self.moves.clear();
        }
    }

    fn clock_on_right(&self, widgets: Widgets, now: Instant) -> bool {
        let leaving = self
            .moves
            .iter()
            .find(|moved| moved.0 == Widget::Clock)
            .filter(|_| self.moved.value(now) < 0.5);
        leaving.map_or(widgets.on_right(Widget::Clock), |moved| moved.2)
    }

    /// The keyboard's stop for a widget this bar shows and can use.
    fn stop(&self, widget: Widget) -> Option<Stop> {
        match widget {
            Widget::Clock => Some(Stop::Clock),
            Widget::Launcher => Some(Stop::Launcher),
            Widget::Desktop => {
                let usable = self.minimize.as_ref().is_some_and(|b| !b.state.disabled);
                usable.then_some(Stop::Tool(Tool::Minimize))
            }
            _ => {
                let tool = tool(widget)?;
                self.tool_area(tool).map(|_| Stop::Tool(tool))
            }
        }
    }

    pub fn stops(&self, widgets: &Widgets) -> Vec<Stop> {
        let stop = |&widget: &Widget| self.stop(widget).filter(|_| widgets.shows(widget));
        let tasks = (0..self.taskbar.count()).map(Stop::Task);
        widgets
            .left()
            .iter()
            .filter_map(stop)
            .chain(tasks)
            .chain(widgets.right().iter().filter_map(stop))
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
        let launcher = Button::tray(0, icon(Icon::Launcher));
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
            moves: Vec::new(),
            hidden: Vec::new(),
            moved: Tween::new(1.0),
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

    fn seconds_width(&mut self, text: &str) -> u32 {
        let shown = self.seconds_shown.value(Instant::now()).clamp(0.0, 1.0);
        let full = self.assets.text.measure(text, CLOCK_TEXT).0;
        (full as f32 * shown).round() as u32
    }

    fn clock_width(&mut self) -> u32 {
        let seconds = self.seconds_width(WIDEST_SECONDS);
        let [time, date] = &self.time;
        let text = &mut self.assets.text;
        let widest = text.measure(WIDEST_TIME, CLOCK_TEXT).0;
        let time_width = text.measure(time, CLOCK_TEXT).0.max(widest) + seconds;
        time_width.max(text.measure(date, DATE_TEXT).0)
    }

    pub fn start_clock(&mut self) {
        if let Some(running) = self.clock_timer.take() {
            self.handle.remove(running);
        }
        let qh = self.qh.clone();
        let timer = Timer::from_duration(clock::until_next_tick());
        let started = self.handle.insert_source(timer, move |_, _, coral| {
            coral.tick_clock(&qh);
            TimeoutAction::ToDuration(clock::until_next_tick())
        });
        self.clock_timer = started
            .inspect_err(|error| eprintln!("coral: the clock will not update: {error}"))
            .ok();
    }

    /// Lays out both sides and returns the room left between them for apps.
    fn place_widgets(&mut self, index: usize) -> (u32, u32) {
        let meters = self.timing.meters.width(Instant::now());
        let clock_width = self.clock_width();
        let widgets = self.config.widgets;
        let bar = &mut self.bars[index];
        bar.clock.place(Rect {
            x: 0,
            y: (theme::BAR_HEIGHT - button::HEIGHT) / 2,
            width: meters + clock_width + 2 * CLOCK_PADDING,
            height: button::HEIGHT,
        });
        let mut left = MARGIN;
        for &widget in widgets.left().iter().filter(|&&w| widgets.shows(w)) {
            if let Some(button) = bar.widget(widget) {
                button.set_x(left);
                left += button.area().width + button::SPACING;
            }
        }
        let mut right = bar.width.saturating_sub(MARGIN);
        let mut end = right;
        for &widget in widgets.right().iter().rev().filter(|&&w| widgets.shows(w)) {
            if let Some(button) = bar.widget(widget) {
                right = right.saturating_sub(button.area().width);
                button.set_x(right);
                end = right.saturating_sub(button::SPACING);
                right = end;
            }
        }
        bar.settle(widgets, Instant::now());
        (left, end)
    }

    pub fn tick_clock(&mut self, qh: &QueueHandle<Self>) {
        clock::show(&mut self.time, &mut self.seconds);
        let seconds = if clock::seconds_shown() { 1.0 } else { 0.0 };
        self.seconds_shown.go(seconds, motion::ROLL, Instant::now());
        let shown = if clock::date_hidden() { 0.0 } else { 1.0 };
        self.date_shown.go(shown, motion::ROLL, Instant::now());
        for index in 0..self.bars.len() {
            self.update_taskbar(index);
            self.draw(qh, index);
        }
    }

    pub fn update_taskbar(&mut self, index: usize) -> bool {
        let mut apps = self.windows.apps();
        let any_open = !apps.is_empty();
        self.launches.settle(&apps);
        self.launches.add_placeholders(&mut apps);
        let entries = self.order.entries(&apps);
        let (left, right) = self.place_widgets(index);
        let bar = &mut self.bars[index];
        if let Some(minimize) = &mut bar.minimize {
            minimize.state.disabled = !any_open;
        }
        let mut changed = bar.taskbar.update(
            &entries,
            bar.width,
            (left, right),
            (theme::BAR_HEIGHT - button::TILE) / 2,
        );
        let launches = &self.launches;
        changed |= bar.taskbar.set_loading(|app| launches.pending(app));
        if changed {
            for app in &apps {
                self.set_targets(index, &app.id);
            }
        }
        self.follow_availability();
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

    fn follow_clock(&mut self, index: usize) {
        let width = self.timing.meters.width(Instant::now()) + self.clock_width();
        if self.bars[index].laid_width != width {
            self.bars[index].laid_width = width;
            self.update_taskbar(index);
        }
    }

    pub fn draw(&mut self, qh: &QueueHandle<Self>, index: usize) {
        if self.bars[index].width == 0 {
            return;
        }
        self.follow_clock(index);
        let bar = &mut self.bars[index];
        let width = bar.width as i32 * bar.scale;
        let height = theme::BAR_HEIGHT as i32 * bar.scale;
        self.place_widgets(index);
        let clock_width = self.clock_width();
        let seconds = self.seconds.clone();
        let seconds_width = self.seconds_width(&seconds);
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
        bar.taskbar.set_marks_above(top_edge);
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
            let date_height = text.measure("", DATE_TEXT).1;
            let area = bar.clock.area();
            let on_right = bar.clock_on_right(self.config.widgets, now);
            let start = area.x + CLOCK_PADDING;
            let right = (area.x + area.width).saturating_sub(CLOCK_PADDING);
            let shown = self.date_shown.value(now).clamp(0.0, 1.0);
            // In device pixels, so the time moves in the smallest steps there are.
            let both = time_height as f32 + date_height as f32 * shown;
            let top = (theme::BAR_HEIGHT as f32 - both) / 2.0 * scale as f32;
            let below = top + (time_height * scale) as f32;
            let (digits, period) = time.split_at(time.find(' ').unwrap_or(time.len()));
            let digits_width = text.measure(digits, CLOCK_TEXT).0;
            let time_width = digits_width + seconds_width + text.measure(period, CLOCK_TEXT).0;
            let date_width = text.measure(date, DATE_TEXT).0;
            let left_of = |width: u32| {
                if on_right {
                    right.saturating_sub(width)
                } else {
                    start
                }
            };
            let time_left = left_of(time_width);
            let fade_in = self.seconds_shown.value(now).clamp(0.0, 1.0).powi(2);
            for (line, size, x, y, opacity) in [
                (digits, CLOCK_TEXT, time_left, top, 1.0),
                (
                    seconds.as_str(),
                    CLOCK_TEXT,
                    time_left + digits_width,
                    top,
                    fade_in,
                ),
                (
                    period,
                    CLOCK_TEXT,
                    time_left + digits_width + seconds_width,
                    top,
                    1.0,
                ),
                (date, DATE_TEXT, left_of(date_width), below, shown),
            ] {
                let color = faded(size.color(&self.theme), opacity * bar.clock.presence);
                let y = y.round() as u32;
                text.draw(&mut pixmap, line, size, scale, color, x * scale, y);
            }
            let beside = if on_right {
                Beside::Before(right.saturating_sub(clock_width))
            } else {
                Beside::After(start + clock_width)
            };
            self.timing.meters.paint(
                &mut pixmap,
                &self.theme,
                &mut self.assets,
                scale,
                beside,
                bar.clock.presence,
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
            || bar.moved.animating(now)
            || self.date_shown.animating(now)
            || self.seconds_shown.animating(now)
            || self.timing.meters.animating(now)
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
