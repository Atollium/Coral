//! The popup behind the speaker: the output and the microphone, each with a
//! menu of devices, then every app that plays sound.

use std::{ffi::CString, time::Instant};

use resvg::tiny_skia::{Pixmap, PixmapMut, PixmapPaint, Transform};

use super::{stepped, symbol};
use crate::{
    services::{
        apps,
        volume::{Device, Level, Sound, Target},
    },
    ui::{
        border, button,
        button::Button,
        divider, fill_rounded,
        icon::Icon,
        layout::{icon, image, label, Element},
        motion::{self, Tween},
        popup::{fade_and_slide, Key, Popup, GAP, PADDING, SLIDE},
        slider::{self, Slider},
        state::{Input, Rect},
        theme::{self, Theme},
        Assets,
    },
};

pub const WIDTH: u32 = 320;
/// At the sides of the panel's contents.
pub const MARGIN: u32 = theme::PANEL_PADDING;
/// A name above its slider, beside the mute button.
const ROW: u32 = theme::ROW;
/// One device in the menu.
const CHOICE: u32 = theme::CONTROL;
/// Between the devices and the apps.
pub const SPLIT: u32 = theme::SPACE_S + 1;
/// Where names and sliders start.
pub const BODY: u32 = MARGIN + button::TILE + theme::SPACE_XS;
pub const TITLE: u32 = theme::CONTROL_S;
// shortcut: no scrolling, so only this many devices and apps are listed.
const DEVICES: usize = 6;
const APPS: usize = 7;
/// The surface keeps this size, so rows can come and go without moving it.
pub const SIZE: (u32, u32) = (
    WIDTH,
    2 * PADDING + SPLIT + (ROW + theme::ROW_GAP) * (APPS as u32 + 2) + CHOICE * DEVICES as u32,
);

struct Row {
    target: Target,
    name: String,
    level: Level,
    /// The app's icon, shown while it is not muted.
    picture: Option<Element>,
    /// Opens the device menu. Apps have none.
    more: Option<Button>,
    /// There is more than one device to choose from.
    pickable: bool,
    mute: Button,
    slider: Slider,
    /// 0 to 1 while the row appears or leaves.
    presence: Tween,
}

impl Row {
    fn new(target: Target, name: String, level: Level, picture: Option<Element>) -> Self {
        let mut mute = Button::sized(Rect::default(), icon(Icon::App));
        mute.state.subtle = true;
        mute.state.on_surface = true;
        let more = (!matches!(target, Target::App(_))).then(|| {
            let mut more = Button::sized(Rect::default(), Element::SmallIcon(Icon::More));
            more.state.subtle = true;
            more.state.on_surface = true;
            more
        });
        let mut row = Self {
            target,
            name,
            level,
            picture,
            more,
            pickable: false,
            mute,
            slider: Slider::new(level.percent().min(100) as f32 / 100.0),
            presence: Tween::new(1.0),
        };
        row.set(level);
        row
    }

    fn set(&mut self, level: Level) {
        self.level = level;
        self.slider.set(level.percent().min(100) as f32 / 100.0);
        self.slider.readout = format!("{}%", level.percent());
        self.slider.state.set_active(!level.muted);
        self.show_mute(level);
    }

    /// The mute button's icon and color.
    fn show_mute(&mut self, level: Level) {
        self.mute.danger.set(level.muted, Instant::now());
        self.mute.content = match (self.target, &self.picture) {
            (Target::Input, _) if level.muted => icon(Icon::MicrophoneMuted),
            (Target::Input, _) => icon(Icon::Microphone),
            (_, Some(picture)) if !level.muted => picture.clone(),
            (Target::App(_), None) if !level.muted => icon(Icon::App),
            _ => icon(symbol(level)),
        };
    }

    fn leaving(&self) -> bool {
        self.presence.target() == 0.0
    }
}

/// The open device menu, drawn over the mixer.
struct Menu {
    of: Target,
    devices: Vec<Device>,
    popup: Popup,
    area: Rect,
    /// 0 to 1 while it opens or closes.
    open: Tween,
}

impl Menu {
    fn closing(&self) -> bool {
        self.open.target() == 0.0
    }

    /// Shows which device is the default one.
    fn mark(&mut self) {
        let now = Instant::now();
        for (button, device) in self.popup.items.iter_mut().zip(&self.devices) {
            button.state.set_active(device.current);
            button.cursor.set(device.current, now);
        }
    }
}

/// A stretch of the panel, from top to bottom.
#[derive(Clone, Copy)]
enum Block {
    Row(usize),
    Divider,
    /// Says that no app is playing.
    Note,
}

/// What the keyboard can be on.
#[derive(Clone, PartialEq)]
enum Stop {
    More(Target),
    Slider(Target),
}

/// What the person asked for.
pub enum Change {
    Volume(Target, Level),
    Mute(Target, bool),
    Default(Target, CString),
}

pub struct Mixer {
    /// The output, the microphone if any, then apps as they started.
    rows: Vec<Row>,
    menu: Option<Menu>,
    outputs: Vec<Device>,
    inputs: Vec<Device>,
    /// The panel sits at the top of its surface, under a top bar.
    top: bool,
    /// Where the keyboard is, once it is in use.
    focus: Option<Stop>,
    pointer: Option<(f64, f64)>,
}

impl Mixer {
    pub fn new(sound: &Sound, top: bool) -> Self {
        let mut mixer = Self {
            rows: Vec::new(),
            menu: None,
            outputs: Vec::new(),
            inputs: Vec::new(),
            top,
            focus: None,
            pointer: None,
        };
        mixer.sync(sound);
        // What is already there does not animate in.
        for row in &mut mixer.rows {
            row.presence = Tween::new(1.0);
        }
        mixer.layout(Instant::now());
        mixer
    }

    fn devices(&self, of: Target) -> &[Device] {
        let devices = if of == Target::Input {
            &self.inputs
        } else {
            &self.outputs
        };
        &devices[..devices.len().min(DEVICES)]
    }

    /// Adds, updates or lets go of the output or microphone row.
    fn sync_device(&mut self, target: Target, level: Option<Level>, now: Instant) {
        let at = self.rows.iter().position(|r| r.target == target);
        let current = self.devices(target).iter().find(|d| d.current);
        let name = current.map_or_else(String::new, |d| d.label.clone());
        let pickable = self.devices(target).len() > 1;
        let Some(level) = level else {
            if let Some(at) = at {
                self.rows[at].presence.go(0.0, motion::SLOW, now);
            }
            return;
        };
        let at = at.unwrap_or_else(|| {
            let at = usize::from(target == Target::Input).min(self.rows.len());
            let mut row = Row::new(target, String::new(), level, None);
            row.presence = Tween::appear(now);
            self.rows.insert(at, row);
            at
        });
        let row = &mut self.rows[at];
        row.presence.go(1.0, motion::SLOW, now);
        row.name = name;
        row.pickable = pickable;
        if !row.slider.dragging() {
            row.set(level);
        }
    }

    pub fn sync(&mut self, sound: &Sound) {
        let now = Instant::now();
        if sound.output.is_none() {
            return;
        }
        self.outputs.clone_from(&sound.outputs);
        self.inputs.clone_from(&sound.inputs);
        self.sync_device(Target::Output, sound.output, now);
        self.sync_device(Target::Input, sound.input, now);

        for row in &mut self.rows {
            let Target::App(stream) = row.target else {
                continue;
            };
            match sound.apps.iter().find(|a| a.stream == stream) {
                Some(app) => {
                    row.name.clone_from(&app.name);
                    if !row.slider.dragging() {
                        row.set(app.level);
                    }
                }
                None => row.presence.go(0.0, motion::SLOW, now),
            }
        }
        for app in &sound.apps {
            let target = Target::App(app.stream);
            let listed = self
                .rows
                .iter()
                .filter(|r| matches!(r.target, Target::App(_)) && !r.leaving())
                .count();
            if listed >= APPS || self.rows.iter().any(|r| r.target == target) {
                continue;
            }
            let file = app.ids.iter().find_map(|id| apps::info(id).icon);
            let picture = file.map(|file| image(Some(file)));
            let mut row = Row::new(target, app.name.clone(), app.level, picture);
            row.presence = Tween::appear(now);
            self.rows.push(row);
        }

        // Keep an open menu matching the devices.
        if let Some(of) = self.menu.as_ref().map(|m| m.of) {
            let devices = self.devices(of).to_vec();
            let same = self.menu.as_ref().is_some_and(|m| {
                let names = m.devices.iter().map(|d| &d.name);
                names.eq(devices.iter().map(|d| &d.name))
            });
            if !same {
                self.close_menu();
            } else if let Some(menu) = &mut self.menu {
                menu.devices = devices;
                menu.mark();
            }
        }
        self.layout(now);
    }

    /// Opens the device menu of the output or microphone, under its button,
    /// or over it where there is no room below.
    fn open_menu(&mut self, of: Target) {
        let Some(more) = self
            .rows
            .iter()
            .find(|r| r.target == of)
            .and_then(|r| r.more.as_ref())
        else {
            return;
        };
        let anchor = more.area();
        let devices = self.devices(of).to_vec();
        let width = WIDTH - 2 * PADDING;
        let count = devices.len() as u32;
        let height = count * (CHOICE + GAP) - GAP + 2 * PADDING;
        let items = (0..count)
            .map(|i| {
                let area = Rect {
                    x: PADDING,
                    y: PADDING + i * (CHOICE + GAP),
                    width: width - 2 * PADDING,
                    height: CHOICE,
                };
                let mut item = Button::sized(area, label(""));
                item.state.row = true;
                item.left = true;
                item
            })
            .collect();
        let below = anchor.y + anchor.height + theme::SPACE_XXS;
        let y = if below + height <= SIZE.1 {
            below
        } else {
            anchor.y.saturating_sub(height + theme::SPACE_XXS)
        };
        let mut menu = Menu {
            of,
            devices,
            popup: Popup::placed(items, (width, height)),
            area: Rect {
                x: PADDING,
                y,
                width,
                height,
            },
            open: Tween::appear(Instant::now()),
        };
        menu.mark();
        self.menu = Some(menu);
    }

    fn close_menu(&mut self) {
        if let Some(menu) = &mut self.menu {
            menu.open.vanish(Instant::now());
        }
    }

    pub fn menu_open(&self) -> bool {
        self.menu.as_ref().is_some_and(|m| !m.closing())
    }

    /// Where the menu takes the pointer. It can reach past the panel.
    pub fn menu_area(&self) -> Option<Rect> {
        self.menu.as_ref().filter(|m| !m.closing()).map(|m| m.area)
    }

    fn over_menu(&self) -> bool {
        self.pointer
            .zip(self.menu_area())
            .is_some_and(|((x, y), area)| area.contains(x, y))
    }

    /// Each block with how much of it shows (0 to 1) and its full height.
    fn blocks(&self, now: Instant) -> Vec<(Block, f32, u32)> {
        let mut blocks = Vec::new();
        let mut apps = 0.0;
        let mut divided = false;
        for (i, row) in self.rows.iter().enumerate() {
            let presence = row.presence.value(now);
            if matches!(row.target, Target::App(_)) {
                if !divided {
                    blocks.push((Block::Divider, 1.0, SPLIT));
                    divided = true;
                }
                apps += presence;
            }
            blocks.push((Block::Row(i), presence, ROW + self.gap(i)));
        }
        if !divided {
            blocks.push((Block::Divider, 1.0, SPLIT));
        }
        if apps < 1.0 {
            blocks.push((Block::Note, 1.0 - apps, ROW));
        }
        blocks
    }

    /// The space above a row, which the first of a group does not have.
    fn gap(&self, i: usize) -> u32 {
        let app = |row: &Row| matches!(row.target, Target::App(_));
        let follows = i > 0 && app(&self.rows[i - 1]) == app(&self.rows[i]);
        if follows {
            theme::ROW_GAP
        } else {
            0
        }
    }

    /// The blocks with their place: where each starts and how tall it is now.
    fn placed(&self, now: Instant) -> Vec<(Block, u32, u32, u32)> {
        let blocks = self.blocks(now);
        let shown = |presence: f32, full: u32| (presence * full as f32).round() as u32;
        let total: u32 = blocks.iter().map(|&(_, p, full)| shown(p, full)).sum();
        let height = (total + 2 * PADDING).min(SIZE.1);
        let mut y = PADDING + if self.top { 0 } else { SIZE.1 - height };
        blocks
            .into_iter()
            .map(|(block, presence, full)| {
                let at = y;
                y += shown(presence, full);
                (block, at, shown(presence, full), full)
            })
            .collect()
    }

    /// The visible part of the surface, which takes the pointer.
    pub fn panel(&self, now: Instant) -> Rect {
        let total: u32 = self.placed(now).iter().map(|b| b.2).sum();
        let height = (total + 2 * PADDING).min(SIZE.1);
        Rect {
            x: 0,
            y: if self.top { 0 } else { SIZE.1 - height },
            width: WIDTH,
            height,
        }
    }

    /// Puts a block's controls at `y`. Ones still moving take no input.
    fn place(&mut self, block: Block, y: u32, ready: bool) {
        let width = |w: u32| if ready { w } else { 0 };
        match block {
            Block::Row(i) => {
                let y = y + self.gap(i);
                let row = &mut self.rows[i];
                row.mute.place(Rect {
                    x: MARGIN,
                    y: y + (ROW - button::TILE) / 2,
                    width: width(button::TILE),
                    height: button::TILE,
                });
                if let Some(more) = &mut row.more {
                    more.place(Rect {
                        x: WIDTH - MARGIN - TITLE,
                        y,
                        width: width(if row.pickable { TITLE } else { 0 }),
                        height: TITLE,
                    });
                }
                let x = BODY + INSET - slider::EDGE;
                row.slider.place(Rect {
                    // The track then lines up with the name.
                    x,
                    y: y + TITLE,
                    width: width(WIDTH - MARGIN - INSET - x),
                    height: ROW - TITLE,
                });
            }
            Block::Divider | Block::Note => {}
        }
    }

    fn layout(&mut self, now: Instant) {
        for (block, y, height, full) in self.placed(now) {
            self.place(block, y, height == full);
        }
    }

    /// Drops what has finished leaving.
    fn prune(&mut self, now: Instant) {
        self.rows
            .retain(|r| !r.leaving() || r.presence.animating(now));
        if self
            .menu
            .as_ref()
            .is_some_and(|m| m.closing() && !m.open.animating(now))
        {
            self.menu = None;
        }
    }

    /// Makes the chosen item the default and closes the menu.
    fn choose(&mut self, item: usize) -> Option<Change> {
        let menu = self.menu.as_ref()?;
        let change = menu
            .devices
            .get(item)
            .filter(|d| !d.current)
            .map(|d| Change::Default(menu.of, d.name.clone()));
        self.close_menu();
        change
    }

    pub fn handle(&mut self, mut input: Input) -> (bool, Option<Change>) {
        let now = Instant::now();
        self.prune(now);
        self.layout(now);
        let mut redraw = false;
        let mut change = None;
        match input {
            Input::At(x, y) => self.pointer = Some((x, y)),
            Input::Gone => self.pointer = None,
            Input::Press => {
                // Using the pointer hides the keyboard ring.
                redraw |= self.focus.take().is_some();
                self.show_focus();
            }
            Input::Release => {}
        }
        if self.menu_open() {
            let over = self.over_menu();
            // A press elsewhere only closes the menu.
            if matches!(input, Input::Press) && !over {
                self.close_menu();
                return (true, None);
            }
            let mut chosen = None;
            if let Some(menu) = &mut self.menu {
                let moved = match input {
                    Input::At(x, y) => {
                        Input::At(x - f64::from(menu.area.x), y - f64::from(menu.area.y))
                    }
                    other => other,
                };
                let response = menu.popup.handle(moved);
                redraw |= response.redraw;
                chosen = response.chosen;
            }
            if let Some(item) = chosen {
                return (true, self.choose(item));
            }
            // What the menu covers does not react.
            if over {
                input = Input::Gone;
            }
        }
        let mut open = None;
        for row in &mut self.rows {
            let before = row.slider.value();
            redraw |= row.slider.handle(input);
            if row.slider.value() != before {
                let mut level = row.level.at((row.slider.value() * 100.0).round() as u32);
                level.muted = false;
                if row.level.muted || level.percent() != row.level.percent() {
                    change = Some(Change::Volume(row.target, level));
                }
                row.level = level;
                row.slider.readout = format!("{}%", level.percent());
                row.slider.state.set_active(true);
                // A drag unmutes, and the server's echo is ignored meanwhile.
                row.show_mute(level);
            }
            let response = row.mute.handle(input);
            redraw |= response.redraw;
            if response.clicked {
                change = Some(Change::Mute(row.target, !row.level.muted));
            }
            if let Some(more) = row.more.as_mut().filter(|_| row.pickable) {
                let response = more.handle(input);
                redraw |= response.redraw;
                if response.clicked {
                    open = Some(row.target);
                }
            }
        }
        if let Some(of) = open {
            self.open_menu(of);
            redraw = true;
        }
        (redraw, change)
    }

    /// Everything the keyboard can reach, from top to bottom.
    fn stops(&self) -> Vec<Stop> {
        let mut stops = Vec::new();
        for row in self.rows.iter().filter(|r| !r.leaving()) {
            if row.pickable {
                stops.push(Stop::More(row.target));
            }
            stops.push(Stop::Slider(row.target));
        }
        stops
    }

    fn show_focus(&mut self) {
        let focus = &self.focus;
        for row in &mut self.rows {
            row.slider.state.focused = *focus == Some(Stop::Slider(row.target));
            if let Some(more) = &mut row.more {
                more.state.focused = *focus == Some(Stop::More(row.target));
            }
        }
    }

    /// A volume change of `steps` for the row of `target`.
    fn step(&self, target: Target, steps: i32) -> Option<Change> {
        let row = self.rows.iter().find(|r| r.target == target)?;
        let mut level = row.level.at(stepped(row.level.percent(), steps));
        level.muted = false;
        Some(Change::Volume(target, level))
    }

    pub fn key(&mut self, key: Key) -> Option<Change> {
        // An open menu has the keys.
        if let Some(menu) = self.menu.as_mut().filter(|m| !m.closing()) {
            let response = menu.popup.key(key);
            if response.close {
                self.close_menu();
            }
            return response.chosen.and_then(|item| self.choose(item));
        }
        let stops = self.stops();
        let at = self
            .focus
            .as_ref()
            .and_then(|f| stops.iter().position(|s| s == f));
        let Some(at) = at else {
            // The first key only shows where the keyboard is.
            self.focus = stops.iter().find(|s| matches!(s, Stop::Slider(_))).cloned();
            self.show_focus();
            return None;
        };
        let change = match (key, &stops[at]) {
            (Key::Next, _) => {
                self.focus = Some(stops[(at + 1) % stops.len()].clone());
                None
            }
            (Key::Previous, _) => {
                self.focus = Some(stops[(at + stops.len() - 1) % stops.len()].clone());
                None
            }
            (Key::Left, Stop::Slider(target)) => self.step(*target, -1),
            (Key::Right, Stop::Slider(target)) => self.step(*target, 1),
            (Key::Activate, Stop::Slider(target)) => self
                .rows
                .iter()
                .find(|r| r.target == *target)
                .map(|r| Change::Mute(*target, !r.level.muted)),
            (Key::Activate, Stop::More(target)) => {
                self.open_menu(*target);
                // Onto the first item.
                if let Some(menu) = &mut self.menu {
                    menu.popup.key(Key::Next);
                }
                None
            }
            _ => None,
        };
        self.show_focus();
        change
    }

    /// Scrolling over a row changes it.
    pub fn scroll(&self, steps: i32) -> Option<Change> {
        let (_, y) = self.pointer?;
        if self.over_menu() {
            return None;
        }
        let target =
            self.placed(Instant::now())
                .into_iter()
                .find_map(|(block, top, height, _)| {
                    let inside = y >= f64::from(top) && y < f64::from(top + height);
                    match block {
                        Block::Row(i) if inside => Some(self.rows[i].target),
                        _ => None,
                    }
                })?;
        self.step(target, steps)
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.rows.iter().any(|r| {
            r.presence.animating(now)
                // One more frame, to remove it.
                || r.leaving()
                || r.mute.animating(now)
                || r.slider.animating(now)
                || r.more.as_ref().is_some_and(|m| m.animating(now))
        }) || self
            .menu
            .as_ref()
            .is_some_and(|m| m.open.animating(now) || m.closing() || m.popup.animating(now))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
        appear: f32,
        toward: f32,
    ) {
        self.prune(now);
        let panel = self.panel(now);
        fill_rounded(canvas, panel, theme::RADIUS_PANEL, theme.surface, scale);
        border(canvas, panel, theme::RADIUS_PANEL, theme.border, scale);
        for (block, y, height, full) in self.placed(now) {
            if height == 0 {
                continue;
            }
            if height == full {
                self.place(block, y, true);
                self.draw(block, y, canvas, theme, assets, scale, now);
                continue;
            }
            // Drawn apart, then faded and cut to the height it has now.
            let Some(mut layer) = Pixmap::new(canvas.width(), height * scale) else {
                continue;
            };
            // Placed as if ready, so it is drawn at full width.
            self.place(block, 0, true);
            self.draw(block, 0, &mut layer.as_mut(), theme, assets, scale, now);
            let paint = PixmapPaint {
                opacity: height as f32 / full as f32,
                ..PixmapPaint::default()
            };
            let at = (y * scale) as i32;
            let same = Transform::identity();
            canvas.draw_pixmap(0, at, layer.as_ref(), &paint, same, None);
        }
        self.layout(now);
        self.draw_menu(canvas, theme, assets, scale, now);
        if appear < 1.0 {
            let offset = toward * SLIDE * (1.0 - appear) * scale as f32;
            fade_and_slide(canvas, appear, offset);
        }
    }

    fn draw_menu(
        &mut self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        let Some(menu) = &mut self.menu else {
            return;
        };
        let (width, height) = menu.popup.size();
        let Some(mut layer) = Pixmap::new(width * scale, height * scale) else {
            return;
        };
        for (button, device) in menu.popup.items.iter_mut().zip(&menu.devices) {
            fit(button, &device.label, assets);
        }
        // It slides out from the side of its button.
        let button_above = self
            .rows
            .iter()
            .find(|r| r.target == menu.of)
            .and_then(|r| r.more.as_ref())
            .is_some_and(|more| more.area().y < menu.area.y);
        let toward = if button_above { -1.0 } else { 1.0 };
        let appear = menu.open.value(now);
        let into = &mut layer.as_mut();
        menu.popup
            .paint(into, theme, assets, scale, now, appear, toward);
        canvas.draw_pixmap(
            (menu.area.x * scale) as i32,
            (menu.area.y * scale) as i32,
            layer.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &mut self,
        block: Block,
        y: u32,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        match block {
            Block::Row(i) => {
                let y = y + self.gap(i);
                draw_row(&mut self.rows[i], y, canvas, theme, assets, scale, now);
            }
            Block::Divider => divider(
                canvas,
                theme::DIVIDER_INSET,
                y + SPLIT / 2,
                WIDTH - 2 * theme::DIVIDER_INSET,
                false,
                theme.divider,
                scale,
            ),
            Block::Note => {
                let note = "No apps are playing sound";
                let (width, height) = assets.text.measure(note, theme::BODY);
                let x = (WIDTH - width) / 2 * scale;
                let y = (y + (ROW - height) / 2) * scale;
                let color = theme::BODY_MUTED.color(theme);
                assets
                    .text
                    .draw(canvas, note, theme::BODY, scale, color, x, y);
            }
        }
    }
}

/// Space inside a button, left of its text.
pub const INSET: u32 = theme::ROW_INSET;

/// Cuts a button's text to what fits in it.
fn fit(button: &mut Button, text: &str, assets: &mut Assets) {
    let room = button.area().width.saturating_sub(2 * INSET);
    button.content = label(&assets.text.truncate(text, room));
}

fn draw_row(
    row: &mut Row,
    y: u32,
    canvas: &mut PixmapMut,
    theme: &Theme,
    assets: &mut Assets,
    scale: u32,
    now: Instant,
) {
    row.mute.paint(canvas, theme, assets, scale, now);
    row.slider.paint(canvas, theme, assets, scale, now);
    let mut room = WIDTH - MARGIN - BODY - 2 * INSET;
    if let Some(more) = row.more.as_ref().filter(|_| row.pickable) {
        // The extra space keeps a long name off the dots.
        room = room.saturating_sub(TITLE + theme::SPACE_S);
        more.paint(canvas, theme, assets, scale, now);
    }
    let name = assets.text.truncate(&row.name, room);
    let height = assets.text.measure(&name, theme::BODY).1;
    let top = y + TITLE.saturating_sub(height) / 2;
    let (x, top) = ((BODY + INSET) * scale, top * scale);
    assets.text.draw(
        canvas,
        &name,
        theme::BODY,
        scale,
        theme::BODY.color(theme),
        x,
        top,
    );
}
