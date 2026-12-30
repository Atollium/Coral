//! The popup behind the speaker: the output, then each app that plays sound.

use std::time::Instant;

use resvg::tiny_skia::{Pixmap, PixmapMut, PixmapPaint, Transform};

use super::{stepped, symbol};
use crate::{
    services::{
        apps,
        volume::{Level, Sound, Target},
    },
    ui::{
        border, button,
        button::Button,
        divider, fill_rounded,
        icon::Icon,
        layout::{icon, image, Element},
        motion::{self, Tween},
        popup::{fade_and_slide, Key, PADDING, SLIDE},
        slider::Slider,
        state::{Input, Rect},
        theme::{self, Theme},
        Assets,
    },
};

const WIDTH: u32 = 280;
const ROW: u32 = theme::CONTROL_L + theme::SPACE_XS;
/// Between the output and the apps.
const SPLIT: u32 = theme::SPACE_S;
// shortcut: no scrolling, so only this many apps are listed.
const APPS: usize = 8;
/// The surface keeps this size, so rows can come and go without moving it.
pub const SIZE: (u32, u32) = (WIDTH, 2 * PADDING + SPLIT + ROW * (APPS as u32 + 1));

struct Row {
    target: Target,
    name: String,
    level: Level,
    /// The app's icon, shown while it is not muted.
    picture: Option<Element>,
    mute: Button,
    slider: Slider,
    /// 0 to 1 while the row appears or leaves.
    presence: Tween,
}

impl Row {
    fn new(target: Target, name: String, level: Level, picture: Option<Element>) -> Self {
        let mut mute = Button::sized(Rect::default(), icon(Icon::VolumeHigh));
        mute.state.subtle = true;
        mute.state.on_surface = true;
        let mut row = Self {
            target,
            name,
            level,
            picture,
            mute,
            slider: Slider::new(0.0),
            presence: Tween::new(1.0),
        };
        row.set(level);
        row
    }

    fn set(&mut self, level: Level) {
        self.level = level;
        self.slider.value = level.percent().min(100) as f32 / 100.0;
        self.slider.state.set_active(!level.muted);
        self.mute.content = match &self.picture {
            Some(picture) if !level.muted => picture.clone(),
            None if self.target.is_some() && !level.muted => icon(Icon::App),
            _ => icon(symbol(level)),
        };
    }

    fn leaving(&self) -> bool {
        self.presence.target() == 0.0
    }
}

/// What the person asked for.
pub enum Change {
    Volume(Target, Level),
    Mute(Target, bool),
}

pub struct Mixer {
    /// The output first, then apps in the order they started.
    rows: Vec<Row>,
    /// The panel sits at the top of its surface, under a top bar.
    top: bool,
    focus: Target,
    keyboard: bool,
    pointer: Option<(f64, f64)>,
}

impl Mixer {
    pub fn new(sound: &Sound, top: bool) -> Self {
        let mut mixer = Self {
            rows: Vec::new(),
            top,
            focus: None,
            keyboard: false,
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

    pub fn sync(&mut self, sound: &Sound) {
        let now = Instant::now();
        let Some(output) = sound.output else {
            return;
        };
        match self.rows.first_mut() {
            Some(row) if !row.slider.dragging() => row.set(output),
            Some(_) => {}
            None => self
                .rows
                .push(Row::new(None, "Output".into(), output, None)),
        }
        for row in self.rows.iter_mut().skip(1) {
            let app = sound.apps.iter().find(|a| Some(a.stream) == row.target);
            match app {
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
            let listed = self.rows.iter().filter(|r| !r.leaving()).count();
            let known = self.rows.iter().any(|r| r.target == Some(app.stream));
            if known || listed > APPS {
                continue;
            }
            let file = app.ids.iter().find_map(|id| apps::info(id).icon);
            let picture = file.map(|file| image(Some(file)));
            let mut row = Row::new(Some(app.stream), app.name.clone(), app.level, picture);
            row.presence = Tween::appear(now);
            self.rows.push(row);
        }
        self.layout(now);
    }

    /// How much of the space under the output the apps (or the note that
    /// there are none) take.
    fn height(&self, now: Instant) -> u32 {
        let apps: f32 = self
            .rows
            .iter()
            .skip(1)
            .map(|r| r.presence.value(now))
            .sum();
        let note = (1.0 - apps).max(0.0);
        let rows = 1.0 + apps + note;
        let height = 2 * PADDING + SPLIT + (rows * ROW as f32).round() as u32;
        height.min(SIZE.1)
    }

    /// The visible part of the surface, which takes the pointer.
    pub fn panel(&self, now: Instant) -> Rect {
        let height = self.height(now);
        Rect {
            x: 0,
            y: if self.top { 0 } else { SIZE.1 - height },
            width: WIDTH,
            height,
        }
    }

    /// Where a row starts, and how tall it is now.
    fn slot(&self, index: usize, now: Instant) -> (u32, u32) {
        let mut y = self.panel(now).y + PADDING;
        for row in &self.rows[..index] {
            y += (row.presence.value(now) * ROW as f32).round() as u32;
        }
        if index > 0 {
            y += SPLIT;
        }
        let height = (self.rows[index].presence.value(now) * ROW as f32).round() as u32;
        (y, height)
    }

    /// Moves the controls to where they are drawn.
    fn layout(&mut self, now: Instant) {
        for index in 0..self.rows.len() {
            let (y, height) = self.slot(index, now);
            let row = &mut self.rows[index];
            // A row on its way in or out takes no input.
            let width = if height == ROW { button::TILE } else { 0 };
            row.mute.set_x(PADDING);
            row.mute.set_y(y + (ROW - button::TILE) / 2);
            row.mute.set_width(width);
            let x = PADDING + button::TILE + theme::SPACE_XS;
            row.slider.place(Rect {
                x,
                y: y + ROW / 2,
                width: if height == ROW {
                    WIDTH - PADDING - x
                } else {
                    0
                },
                height: ROW / 2 - theme::SPACE_XXS,
            });
        }
    }

    /// Drops rows that have finished leaving.
    fn prune(&mut self, now: Instant) {
        self.rows
            .retain(|r| !r.leaving() || r.presence.animating(now));
    }

    pub fn handle(&mut self, input: Input) -> (bool, Option<Change>) {
        let now = Instant::now();
        self.prune(now);
        self.layout(now);
        let mut redraw = false;
        let mut change = None;
        match input {
            Input::At(x, y) => self.pointer = Some((x, y)),
            Input::Gone => self.pointer = None,
            Input::Press => {
                redraw |= self.keyboard;
                self.keyboard = false;
                self.show_focus();
            }
            Input::Release => {}
        }
        for row in &mut self.rows {
            let before = row.slider.value;
            redraw |= row.slider.handle(input);
            if row.slider.value != before {
                let percent = (row.slider.value * 100.0).round() as u32;
                let mut level = row.level.at(percent);
                level.muted = false;
                if row.level.muted || level.percent() != row.level.percent() {
                    change = Some(Change::Volume(row.target, level));
                }
                row.level = level;
                row.slider.state.set_active(true);
            }
            let response = row.mute.handle(input);
            redraw |= response.redraw;
            if response.clicked {
                change = Some(Change::Mute(row.target, !row.level.muted));
            }
        }
        (redraw, change)
    }

    fn show_focus(&mut self) {
        for row in &mut self.rows {
            row.slider.state.focused = self.keyboard && row.target == self.focus;
        }
    }

    /// A volume change of `steps` for the row at `index`.
    fn step(&self, index: usize, steps: i32) -> Option<Change> {
        let row = self.rows.get(index)?;
        let mut level = row.level.at(stepped(row.level.percent(), steps));
        if steps > 0 && level.muted {
            level.muted = false;
        }
        Some(Change::Volume(row.target, level))
    }

    pub fn key(&mut self, key: Key) -> Option<Change> {
        let here: Vec<usize> = (0..self.rows.len())
            .filter(|&i| !self.rows[i].leaving())
            .collect();
        let at = here.iter().position(|&i| self.rows[i].target == self.focus);
        let at = at.unwrap_or(0);
        let index = *here.get(at)?;
        // The first key only shows where the keyboard is.
        let shown = std::mem::replace(&mut self.keyboard, true);
        let change = match key {
            Key::Next | Key::Previous if shown => {
                let step = if key == Key::Next { 1 } else { here.len() - 1 };
                self.focus = self.rows[here[(at + step) % here.len()]].target;
                None
            }
            Key::Left => self.step(index, -1),
            Key::Right => self.step(index, 1),
            Key::Activate => {
                let row = &self.rows[index];
                Some(Change::Mute(row.target, !row.level.muted))
            }
            _ => None,
        };
        self.show_focus();
        change
    }

    /// Scrolling over a row changes it.
    pub fn scroll(&self, steps: i32) -> Option<Change> {
        let (_, y) = self.pointer?;
        let now = Instant::now();
        let index = (0..self.rows.len()).find(|&i| {
            let (top, height) = self.slot(i, now);
            y >= f64::from(top) && y < f64::from(top + height)
        })?;
        self.step(index, steps)
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.rows.iter().any(|r| {
            r.presence.animating(now)
                // One more frame, to remove it.
                || r.leaving()
                || r.mute.animating(now)
                || r.slider.animating(now)
        })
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
        self.layout(now);
        let panel = self.panel(now);
        fill_rounded(canvas, panel, theme::RADIUS_PANEL, theme.surface, scale);
        border(canvas, panel, theme::RADIUS_PANEL, theme.border, scale);
        for index in 0..self.rows.len() {
            let (y, height) = self.slot(index, now);
            let presence = self.rows[index].presence.value(now);
            if height == 0 {
                continue;
            }
            if presence >= 1.0 {
                draw_row(&self.rows[index], y, canvas, theme, assets, scale, now);
                continue;
            }
            // Drawn apart, then faded and cut to the height it has now.
            let size = (canvas.width(), height * scale);
            let Some(mut layer) = Pixmap::new(size.0, size.1) else {
                continue;
            };
            let row = &mut self.rows[index];
            row.mute.set_y((ROW - button::TILE) / 2);
            let x = PADDING + button::TILE + theme::SPACE_XS;
            row.slider.place(Rect {
                x,
                y: ROW / 2,
                width: WIDTH - PADDING - x,
                height: ROW / 2 - theme::SPACE_XXS,
            });
            row.mute.set_width(button::TILE);
            draw_row(row, 0, &mut layer.as_mut(), theme, assets, scale, now);
            let paint = PixmapPaint {
                opacity: presence,
                ..PixmapPaint::default()
            };
            canvas.draw_pixmap(
                0,
                (y * scale) as i32,
                layer.as_ref(),
                &paint,
                Transform::identity(),
                None,
            );
        }
        self.layout(now);
        let y = panel.y + PADDING + ROW;
        divider(
            canvas,
            PADDING,
            y + SPLIT / 2,
            WIDTH - 2 * PADDING,
            false,
            theme.border,
            scale,
        );
        if self.rows.len() == 1 {
            let note = "No apps are playing sound";
            let (width, height) = assets.text.measure(note, theme::TEXT);
            let x = (WIDTH - width) / 2 * scale;
            let y = (y + SPLIT + (ROW - height) / 2) * scale;
            assets
                .text
                .draw(canvas, note, theme::TEXT, scale, theme.muted, x, y);
        }
        if appear < 1.0 {
            fade_and_slide(
                canvas,
                appear,
                toward * SLIDE * (1.0 - appear) * scale as f32,
            );
        }
    }
}

fn draw_row(
    row: &Row,
    y: u32,
    canvas: &mut PixmapMut,
    theme: &Theme,
    assets: &mut Assets,
    scale: u32,
    now: Instant,
) {
    row.mute.paint(canvas, theme, assets, scale, now);
    row.slider.paint(canvas, theme, scale);
    let percent = format!("{}%", row.level.percent());
    let (percent_width, height) = assets.text.measure(&percent, theme::TEXT);
    let x = PADDING + button::TILE + theme::SPACE_XS;
    let right = WIDTH - PADDING - theme::SPACE_XS;
    let name = assets
        .text
        .truncate(&row.name, right - x - percent_width - theme::SPACE_S);
    let top = (y + (ROW / 2).saturating_sub(height) / 2 + theme::SPACE_XXS) * scale;
    let text = &mut assets.text;
    text.draw(
        canvas,
        &name,
        theme::TEXT,
        scale,
        theme.text,
        (x + theme::SPACE_XS) * scale,
        top,
    );
    let x = (right - percent_width) * scale;
    text.draw(canvas, &percent, theme::TEXT, scale, theme.muted, x, top);
}
