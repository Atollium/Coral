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
        sheet::{INSET, MARGIN, SPLIT, WIDTH},
        slider::{self, Slider},
        state::{Input, Rect},
        tabs::Tabs,
        theme::{self, Theme},
        Assets,
    },
};

const ROW: u32 = theme::ROW;
const CHOICE: u32 = theme::CONTROL;
pub const TITLE: u32 = theme::CONTROL_S;
const SMALL: u32 = theme::CONTROL_S;
const PICK: u32 = theme::CONTROL;
const ENTRY: u32 = TITLE + theme::SPACE_XS + SMALL;
const HEAD: u32 = theme::PANEL_PADDING + button::HEIGHT + theme::SPACE_XS + theme::DIVIDER;
const FRAME: u32 = HEAD + theme::SPACE_S + theme::SPACE_S;
const END: u32 = WIDTH - theme::DIVIDER_INSET;
const ICON_X: u32 = theme::DIVIDER_INSET - (SMALL - theme::ICON) / 2;
const NAMED: u32 = WIDTH - 2 * MARGIN - 2 * INSET - theme::ICON_XS - theme::SPACE_S;
const DEVICES: usize = 6;
const APPS: usize = 7;
pub const SIZE: (u32, u32) = (
    WIDTH,
    FRAME
        + (APPS as u32 + 2) * (ENTRY + theme::SPACE_S)
        + 2 * (PICK - TITLE)
        + CHOICE * DEVICES as u32,
);

struct Row {
    target: Target,
    name: String,
    level: Level,
    picture: Option<Element>,
    pick: Option<Button>,
    pickable: bool,
    mute: Button,
    slider: Slider,
    presence: Tween,
}

impl Row {
    fn new(target: Target, name: String, level: Level, picture: Option<Element>) -> Self {
        let mut mute = Button::sized(Rect::default(), icon(Icon::App));
        mute.state.subtle = true;
        mute.state.on_surface = true;
        let pick = (!matches!(target, Target::App(_))).then(|| {
            let mut pick = Button::sized(Rect::default(), label(""));
            pick.state.row = true;
            pick.left = true;
            pick.state.on_surface = true;
            pick
        });
        let mut row = Self {
            target,
            name,
            level,
            picture,
            pick,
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

    fn app(&self) -> bool {
        matches!(self.target, Target::App(_))
    }

    fn title(&self) -> u32 {
        if self.app() {
            TITLE
        } else {
            PICK
        }
    }

    fn leaving(&self) -> bool {
        self.presence.target() == 0.0
    }
}

struct Menu {
    of: Target,
    devices: Vec<Device>,
    popup: Popup,
    area: Rect,
    open: Tween,
}

impl Menu {
    fn closing(&self) -> bool {
        self.open.target() == 0.0
    }

    fn mark(&mut self) {
        let now = Instant::now();
        for (button, device) in self.popup.items.iter_mut().zip(&self.devices) {
            button.state.set_active(device.current);
            button.cursor.set(device.current, now);
        }
    }
}

#[derive(Clone, Copy)]
enum Block {
    Row(usize),
    Divider,
    Note,
}

#[derive(Clone, PartialEq)]
enum Stop {
    Tab(usize),
    Pick(Target),
    Slider(Target),
}

pub enum Change {
    Volume(Target, Level),
    Mute(Target, bool),
    Default(Target, CString),
}

pub struct Mixer {
    rows: Vec<Row>,
    menu: Option<Menu>,
    outputs: Vec<Device>,
    inputs: Vec<Device>,
    top: bool,
    tabs: Tabs,
    tab: usize,
    turn: Option<Tween>,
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
            tabs: Tabs::row(WIDTH, &["Devices", "Applications"]),
            tab: 0,
            turn: None,
            focus: None,
            pointer: None,
        };
        mixer.sync(sound);
        for row in &mut mixer.rows {
            row.presence = Tween::new(1.0);
        }
        mixer.layout(Instant::now());
        mixer
    }

    fn devices(&self, of: Target) -> Vec<Device> {
        let all = if of == Target::Input {
            &self.inputs
        } else {
            &self.outputs
        };
        let mut shown: Vec<Device> = all.iter().take(DEVICES).cloned().collect();
        let hidden = all.iter().skip(DEVICES).find(|d| d.current);
        if let Some((last, current)) = shown.last_mut().zip(hidden) {
            last.clone_from(current);
        }
        shown
    }

    fn mark_pick(&mut self, of: Target, open: bool) {
        let row = self.rows.iter_mut().find(|r| r.target == of);
        if let Some(pick) = row.and_then(|r| r.pick.as_mut()) {
            pick.state.set_active(open);
        }
    }

    fn sync_device(&mut self, target: Target, level: Option<Level>, now: Instant) {
        let at = self.rows.iter().position(|r| r.target == target);
        let devices = self.devices(target);
        let current = devices.iter().find(|d| d.current);
        let name = current.map_or_else(String::new, |d| d.label.clone());
        let pickable = devices.len() > 1;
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

        if let Some(of) = self.menu.as_ref().map(|m| m.of) {
            let devices = self.devices(of);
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

    fn open_menu(&mut self, of: Target) {
        let Some(pick) = self
            .rows
            .iter()
            .find(|r| r.target == of)
            .and_then(|r| r.pick.as_ref())
        else {
            return;
        };
        let anchor = pick.area();
        let devices = self.devices(of);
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
        self.mark_pick(of, true);
    }

    fn close_menu(&mut self) {
        let Some(menu) = &mut self.menu else {
            return;
        };
        menu.open.vanish(Instant::now());
        let of = menu.of;
        self.mark_pick(of, false);
    }

    pub fn menu_open(&self) -> bool {
        self.menu.as_ref().is_some_and(|m| !m.closing())
    }

    pub fn menu_area(&self) -> Option<Rect> {
        self.menu.as_ref().filter(|m| !m.closing()).map(|m| m.area)
    }

    fn over_menu(&self) -> bool {
        self.pointer
            .zip(self.menu_area())
            .is_some_and(|((x, y), area)| area.contains(x, y))
    }

    fn switch(&mut self, tab: usize) {
        if tab == self.tab {
            return;
        }
        let now = Instant::now();
        self.tab = tab;
        self.tabs.select(tab);
        self.turn = Some(Tween::appear(now));
        self.close_menu();
        for row in &mut self.rows {
            row.mute.handle(Input::Gone);
            row.slider.handle(Input::Gone);
            if let Some(pick) = &mut row.pick {
                pick.handle(Input::Gone);
            }
        }
        self.layout(now);
    }

    fn blocks(&self, tab: usize, now: Instant) -> Vec<(Block, f32, u32)> {
        let mut blocks = Vec::new();
        let mut shown = 0.0;
        for (i, row) in self.rows.iter().enumerate() {
            if row.app() != (tab == 1) {
                continue;
            }
            if row.target == Target::Input {
                blocks.push((
                    Block::Divider,
                    row.presence.value(now),
                    SPLIT + theme::SPACE_S,
                ));
            }
            let presence = row.presence.value(now);
            shown += presence;
            let height = ENTRY - TITLE + row.title() + self.gap(i);
            blocks.push((Block::Row(i), presence, height));
        }
        if tab == 1 && shown < 1.0 {
            blocks.push((Block::Note, 1.0 - shown, ROW));
        }
        blocks
    }

    fn gap(&self, i: usize) -> u32 {
        let follows = i > 0 && self.rows[i - 1].app() && self.rows[i].app();
        if follows {
            theme::SPACE_S
        } else {
            0
        }
    }

    pub fn panel(&self, now: Instant) -> Rect {
        let body = |tab| -> u32 {
            self.blocks(tab, now)
                .iter()
                .map(|&(_, p, full)| (p * full as f32).round() as u32)
                .sum()
        };
        let height = (body(0).max(body(1)) + FRAME).min(SIZE.1);
        Rect {
            x: 0,
            y: if self.top { 0 } else { SIZE.1 - height },
            width: WIDTH,
            height,
        }
    }

    fn placed(&self, now: Instant) -> Vec<(Block, u32, u32, u32)> {
        let mut y = self.panel(now).y + HEAD + theme::SPACE_S;
        self.blocks(self.tab, now)
            .into_iter()
            .map(|(block, presence, full)| {
                let height = (presence * full as f32).round() as u32;
                let at = y;
                y += height;
                (block, at, height, full)
            })
            .collect()
    }

    fn place(&mut self, block: Block, y: u32, ready: bool) {
        let Block::Row(i) = block else {
            return;
        };
        let width = |w: u32| if ready { w } else { 0 };
        let y = y + self.gap(i);
        let row = &mut self.rows[i];
        let title = row.title();
        if let Some(pick) = &mut row.pick {
            pick.place(Rect {
                x: MARGIN,
                y,
                width: width(WIDTH - 2 * MARGIN),
                height: title,
            });
        }
        let y = y + title + theme::SPACE_XS;
        row.mute.place(Rect {
            x: ICON_X,
            y,
            width: width(SMALL),
            height: SMALL,
        });
        let x = ICON_X + SMALL + theme::SPACE_XS - slider::EDGE;
        row.slider.place(Rect {
            x,
            y,
            width: width(END - x),
            height: SMALL,
        });
    }

    fn layout(&mut self, now: Instant) {
        let top = self.panel(now).y;
        self.tabs.move_to(top);
        for (block, y, height, full) in self.placed(now) {
            self.place(block, y, height == full);
        }
    }

    fn prune(&mut self, now: Instant) {
        self.rows
            .retain(|r| !r.leaving() || r.presence.animating(now));
        if self.turn.is_some_and(|turn| !turn.animating(now)) {
            self.turn = None;
        }
        if self
            .menu
            .as_ref()
            .is_some_and(|m| m.closing() && !m.open.animating(now))
        {
            self.menu = None;
        }
    }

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
                redraw |= self.focus.take().is_some();
                self.show_focus();
            }
            Input::Release => {}
        }
        if self.menu_open() {
            let over = self.over_menu();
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
            if over {
                input = Input::Gone;
            }
        }
        let (tabbed, tab) = self.tabs.handle(input);
        redraw |= tabbed;
        if let Some(tab) = tab {
            self.switch(tab);
            return (true, None);
        }
        let mut open = None;
        let apps = self.tab == 1;
        for row in self.rows.iter_mut().filter(|r| r.app() == apps) {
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
                row.show_mute(level);
            }
            let response = row.mute.handle(input);
            redraw |= response.redraw;
            if response.clicked {
                change = Some(Change::Mute(row.target, !row.level.muted));
            }
            if let Some(pick) = row.pick.as_mut().filter(|_| row.pickable) {
                let response = pick.handle(input);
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

    fn stops(&self) -> Vec<Stop> {
        let mut stops = vec![Stop::Tab(0), Stop::Tab(1)];
        let apps = self.tab == 1;
        for row in self.rows.iter().filter(|r| r.app() == apps && !r.leaving()) {
            if row.pickable {
                stops.push(Stop::Pick(row.target));
            }
            stops.push(Stop::Slider(row.target));
        }
        stops
    }

    fn show_focus(&mut self) {
        let focus = &self.focus;
        self.tabs.focus(match focus {
            Some(Stop::Tab(tab)) => Some(*tab),
            _ => None,
        });
        for row in &mut self.rows {
            row.slider.state.focused = *focus == Some(Stop::Slider(row.target));
            if let Some(pick) = &mut row.pick {
                pick.state.focused = *focus == Some(Stop::Pick(row.target));
            }
        }
    }

    fn step(&self, target: Target, steps: i32) -> Option<Change> {
        let row = self.rows.iter().find(|r| r.target == target)?;
        let mut level = row.level.at(stepped(row.level.percent(), steps));
        level.muted = false;
        Some(Change::Volume(target, level))
    }

    pub fn key(&mut self, key: Key) -> Option<Change> {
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
            let slider = stops.iter().find(|s| matches!(s, Stop::Slider(_)));
            self.focus = slider.or(stops.first()).cloned();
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
            (Key::Left | Key::Right, Stop::Tab(tab)) => {
                let other = 1 - *tab;
                self.focus = Some(Stop::Tab(other));
                self.switch(other);
                None
            }
            (Key::Activate, Stop::Tab(tab)) => {
                self.switch(*tab);
                None
            }
            (Key::Left, Stop::Slider(target)) => self.step(*target, -1),
            (Key::Right, Stop::Slider(target)) => self.step(*target, 1),
            (Key::Activate, Stop::Slider(target)) => self
                .rows
                .iter()
                .find(|r| r.target == *target)
                .map(|r| Change::Mute(*target, !r.level.muted)),
            (Key::Activate, Stop::Pick(target)) => {
                self.open_menu(*target);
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
        self.tabs.animating(now)
            || self.turn.is_some_and(|turn| turn.animating(now))
            || self.rows.iter().any(|r| {
                r.presence.animating(now)
                    || r.leaving()
                    || r.mute.animating(now)
                    || r.slider.animating(now)
                    || r.pick.as_ref().is_some_and(|m| m.animating(now))
            })
            || self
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
        match self.turn {
            None => self.draw_body(canvas, theme, assets, scale, now),
            Some(turn) => {
                if let Some(mut layer) = Pixmap::new(canvas.width(), canvas.height()) {
                    self.draw_body(&mut layer.as_mut(), theme, assets, scale, now);
                    let paint = PixmapPaint {
                        opacity: turn.value(now),
                        ..PixmapPaint::default()
                    };
                    let same = Transform::identity();
                    canvas.draw_pixmap(0, 0, layer.as_ref(), &paint, same, None);
                }
            }
        }
        self.tabs.paint(canvas, theme, assets, scale, now);
        border(canvas, panel, theme::RADIUS_PANEL, theme.border, scale);
        self.layout(now);
        self.draw_menu(canvas, theme, assets, scale, now);
        if appear < 1.0 {
            let offset = toward * SLIDE * (1.0 - appear) * scale as f32;
            fade_and_slide(canvas, appear, offset);
        }
    }

    fn draw_body(
        &mut self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        let panel = self.panel(now);
        let end = panel.y + panel.height - theme::SPACE_S;
        for (block, y, height, full) in self.placed(now) {
            if height == 0 {
                continue;
            }
            if height == full {
                let y = match block {
                    Block::Note => (y + end - full) / 2,
                    _ => y,
                };
                self.place(block, y, true);
                self.draw(block, y, canvas, theme, assets, scale, now);
                continue;
            }
            let Some(mut layer) = Pixmap::new(canvas.width(), height * scale) else {
                continue;
            };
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
        let button_above = self
            .rows
            .iter()
            .find(|r| r.target == menu.of)
            .and_then(|r| r.pick.as_ref())
            .is_some_and(|pick| pick.area().y < menu.area.y);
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
                y + (SPLIT + theme::SPACE_S) / 2,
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
    let name = assets.text.truncate(&row.name, NAMED);
    if let Some(pick) = row.pick.as_mut().filter(|_| row.pickable) {
        pick.content = label(&name);
        pick.trailing = Some(Icon::Down);
        pick.paint(canvas, theme, assets, scale, now);
        return;
    }
    let height = assets.text.measure(&name, theme::BODY).1;
    let top = y + row.title().saturating_sub(height) / 2;
    let (x, top) = (theme::DIVIDER_INSET * scale, top * scale);
    let color = theme::BODY.color(theme);
    assets
        .text
        .draw(canvas, &name, theme::BODY, scale, color, x, top);
}
