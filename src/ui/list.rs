use std::time::Instant;

use resvg::tiny_skia::{Pixmap, PixmapMut, PixmapPaint, Transform};

use super::{
    button::Button,
    icon::Icon,
    layout::Element,
    motion::{self, Tween},
    scrollbar::{self, Scrollbar},
    state::{Input, Rect},
    text::Text,
    theme::{self, Theme},
    Assets,
};

const NOTCH: f64 = 15.0;
const ROW: u32 = theme::ROW;
const BETWEEN: u32 = theme::ROW_GAP;
const STEP: u32 = ROW + BETWEEN;
const DRAG_START: f64 = 8.0;

pub enum Reorder {
    Idle,
    Following,
    Moved(usize, usize),
}

#[derive(Clone, Copy)]
struct Held {
    index: usize,
    start: (f64, f64),
    grab: f64,
    top: f64,
    moving: bool,
}

pub struct List {
    area: Rect,
    visible: usize,
    len: usize,
    selected: usize,
    offset: usize,
    keyed: bool,
    searching: bool,
    scrolled: f64,
    pointer: Option<(f64, f64)>,
    glide: Tween,
    first: usize,
    rows: Vec<Button>,
    bar: Scrollbar,
    held: Option<Held>,
}

impl List {
    pub fn new(x: u32, y: u32, width: u32, visible: usize) -> Self {
        let count = visible as u32;
        Self {
            area: Rect {
                x,
                y,
                width,
                height: count * (ROW + BETWEEN) - BETWEEN,
            },
            visible,
            len: 0,
            selected: 0,
            offset: 0,
            keyed: false,
            searching: false,
            scrolled: 0.0,
            pointer: None,
            glide: Tween::new(0.0),
            first: 0,
            rows: Vec::new(),
            bar: Scrollbar::default(),
            held: None,
        }
    }

    fn track(&self) -> Rect {
        Rect {
            x: self.area.x + self.area.width + 1,
            width: scrollbar::WIDTH,
            ..self.area
        }
    }

    pub fn height(&self) -> u32 {
        self.area.height
    }

    pub fn selected(&self) -> Option<usize> {
        (self.len > 0).then_some(self.selected)
    }

    pub fn reset(&mut self, len: usize, searching: bool) {
        self.keyed = false;
        self.searching = searching;
        self.len = len;
        self.selected = 0;
        self.offset = 0;
        self.first = 0;
        self.glide = Tween::new(0.0);
        self.rows.clear();
        self.held = None;
    }

    pub fn step(&mut self, by: isize) {
        let hidden = !self.keyed && !self.searching;
        self.keyed = true;
        if hidden && by > 0 {
            return;
        }
        if self.len > 0 {
            let len = self.len as isize;
            self.select((self.selected as isize + by).rem_euclid(len) as usize);
        }
    }

    pub fn page(&mut self, by: isize) {
        self.keyed = true;
        if self.len > 0 {
            let target = self.selected as isize + by * self.visible as isize;
            self.select(target.clamp(0, self.len as isize - 1) as usize);
        }
    }

    pub fn select(&mut self, index: usize) {
        self.selected = index;
        let lowest = (index + 1).saturating_sub(self.visible);
        self.offset = self.offset.clamp(lowest, index);
    }

    fn dragged(&self) -> Option<Held> {
        self.held.filter(|held| held.moving)
    }

    fn place_of(&self, index: usize) -> Option<usize> {
        index
            .checked_sub(self.first)
            .filter(|&place| place < self.rows.len())
    }

    fn row_top(&self, top: f64) -> u32 {
        let above = self.offset.saturating_sub(self.first) as u32 * STEP;
        (top - self.area.y as f64).max(0.0).round() as u32 + above
    }

    pub fn drag(&mut self, input: Input) -> Reorder {
        match input {
            Input::At(x, y) => self.follow(x, y),
            Input::Press if self.bar.over() => Reorder::Idle,
            Input::Press => {
                self.hold();
                Reorder::Idle
            }
            Input::Release | Input::Gone => self.let_go(),
        }
    }

    fn hold(&mut self) {
        let Some((x, y)) = self.pointer else {
            return;
        };
        self.held = self.row_at(x, y).map(|(index, area)| Held {
            index,
            start: (x, y),
            grab: y - area.y as f64,
            top: area.y as f64,
            moving: false,
        });
    }

    fn follow(&mut self, x: f64, y: f64) -> Reorder {
        let Some(mut held) = self.held else {
            return Reorder::Idle;
        };
        let travelled = (x - held.start.0).hypot(y - held.start.1);
        if !held.moving && travelled < DRAG_START {
            return Reorder::Idle;
        }
        if !held.moving {
            for row in &mut self.rows {
                row.handle(Input::Gone);
            }
        }
        held.moving = true;
        self.pointer = Some((x, y));
        let shown = self.len.min(self.visible);
        let highest = self.area.y as f64;
        let lowest = highest + (shown.saturating_sub(1) as u32 * STEP) as f64;
        held.top = (y - held.grab).clamp(highest, lowest);
        let place = ((held.top - highest) / STEP as f64).round() as usize;
        let from = held.index;
        let to = (self.offset + place).min(self.len.saturating_sub(1));
        held.index = to;
        self.held = Some(held);
        if from != to {
            self.move_row(from, to);
            self.select(to);
        }
        self.place_held();
        if from == to {
            Reorder::Following
        } else {
            Reorder::Moved(from, to)
        }
    }

    fn move_row(&mut self, from: usize, to: usize) {
        let (Some(start), Some(end)) = (self.place_of(from), self.place_of(to)) else {
            self.rows.clear();
            return;
        };
        let between = start.min(end)..=start.max(end);
        if start < end {
            self.rows[between.clone()].rotate_left(1);
        } else {
            self.rows[between.clone()].rotate_right(1);
        }
        let now = Instant::now();
        for place in between {
            let row = &mut self.rows[place];
            let was = row.shown_y(now);
            row.set_y(place as u32 * STEP);
            row.glide_from(was, motion::SLOW, now);
        }
    }

    fn place_held(&mut self) {
        let Some(held) = self.dragged() else {
            return;
        };
        let Some(place) = self.place_of(held.index) else {
            return;
        };
        let top = self.row_top(held.top);
        let row = &mut self.rows[place];
        row.set_y(top);
        row.glide_from(top as f32, motion::QUICK, Instant::now());
        row.state.set_active(true);
    }

    fn let_go(&mut self) -> Reorder {
        let Some(held) = self.held.take().filter(|held| held.moving) else {
            return Reorder::Idle;
        };
        if let Some(place) = self.place_of(held.index) {
            let top = self.row_top(held.top);
            let row = &mut self.rows[place];
            row.set_y(place as u32 * STEP);
            row.glide_from(top as f32, motion::SLOW, Instant::now());
        }
        Reorder::Following
    }

    pub fn scroll(&mut self, amount: f64) -> bool {
        if self.dragged().is_some() {
            return false;
        }
        self.scrolled += amount;
        let steps = (self.scrolled / NOTCH).trunc();
        self.scrolled -= steps * NOTCH;
        let last = self.len.saturating_sub(self.visible) as isize;
        let offset = (self.offset as isize + steps as isize).clamp(0, last) as usize;
        let moved = offset != self.offset;
        self.offset = offset;
        moved
    }

    pub fn fill(
        &mut self,
        text: &mut Text,
        mut row: impl FnMut(usize, &mut Text) -> (Element, Option<Icon>),
    ) {
        let now = Instant::now();
        let target = (self.offset as u32 * STEP) as f32;
        if (target - self.glide.value(now)).abs() > self.area.height as f32 {
            self.glide = Tween::new(target);
        }
        self.glide.go(target, motion::QUICK, now);
        let mut bar = Scrollbar::new(self.offset, self.visible, self.len);
        bar.follow(self.bar, now);
        self.bar = bar;
        let at = self.glide.value(now) / STEP as f32;
        let first = self.offset.min(at.floor() as usize);
        let last = self.offset.max(at.ceil() as usize);
        let end = (last + self.visible).min(self.len);

        let mut old: Vec<_> = std::mem::take(&mut self.rows)
            .into_iter()
            .enumerate()
            .map(|(place, button)| (self.first + place, Some(button)))
            .collect();
        self.first = first;
        for index in first..end {
            let kept = old.iter_mut().find(|(i, _)| *i == index);
            let mut button = kept.and_then(|(_, b)| b.take()).unwrap_or_else(|| {
                let area = Rect {
                    x: 0,
                    y: 0,
                    width: self.area.width,
                    height: ROW,
                };
                let (content, trailing) = row(index, text);
                let mut button = Button::sized(area, content);
                button.trailing = trailing;
                button.left = true;
                button.state.subtle = true;
                button.state.on_surface = true;
                button
            });
            button.set_y((index - first) as u32 * STEP);
            let selected = index == self.selected;
            button
                .state
                .set_active(selected && (self.keyed || self.searching));
            self.rows.push(button);
        }
        let pointer = match self.dragged() {
            Some(_) => Input::Gone,
            None => self.local(self.pointer),
        };
        for button in &mut self.rows {
            button.handle(pointer);
        }
        self.place_held();
    }

    fn local(&self, pointer: Option<(f64, f64)>) -> Input {
        match pointer {
            Some((x, y)) if self.area.contains(x, y) => {
                let above = (self.offset.saturating_sub(self.first) as u32 * STEP) as f64;
                Input::At(x - self.area.x as f64, y - self.area.y as f64 + above)
            }
            _ => Input::Gone,
        }
    }

    fn area_of(&self, index: usize) -> Option<Rect> {
        let place = index.checked_sub(self.offset)?;
        (place < self.visible && index < self.len).then(|| Rect {
            x: self.area.x,
            y: self.area.y + place as u32 * STEP,
            width: self.area.width,
            height: ROW,
        })
    }

    pub fn pointer(&self) -> Option<(f64, f64)> {
        self.pointer
    }

    pub fn invalidate(&mut self) {
        self.rows.clear();
    }

    pub fn row_at(&mut self, x: f64, y: f64) -> Option<(usize, Rect)> {
        let (index, area) = (self.offset..self.offset + self.visible)
            .filter_map(|i| Some((i, self.area_of(i)?)))
            .find(|(_, area)| area.contains(x, y))?;
        self.select(index);
        Some((index, area))
    }

    pub fn selected_area(&self) -> Option<Rect> {
        self.area_of(self.selected)
    }

    pub fn handle(&mut self, input: Input) -> (bool, Option<usize>) {
        let track = self.track();
        let reply = self.bar.handle(input, track);
        if let Some(progress) = reply.to {
            let last = self.len.saturating_sub(self.visible);
            self.offset = (progress * last as f32).round() as usize;
        }
        let input = match input {
            Input::At(..) if reply.taken => Input::Gone,
            _ if reply.taken => return (true, None),
            other => other,
        };
        let mut taken = reply.redraw;
        match input {
            Input::At(x, y) => {
                if self.pointer.is_some_and(|at| at != (x, y)) {
                    taken |= std::mem::take(&mut self.keyed);
                }
                self.pointer = Some((x, y));
            }
            Input::Gone => self.pointer = None,
            Input::Press | Input::Release => {}
        }
        let input = match input {
            Input::At(..) => self.local(self.pointer),
            other => other,
        };
        let mut redraw = taken;
        let mut chosen = None;
        for (place, row) in self.rows.iter_mut().enumerate() {
            let response = row.handle(input);
            redraw |= response.redraw;
            if response.clicked {
                chosen = Some(self.first + place);
            }
        }
        (redraw, chosen)
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.glide.animating(now)
            || self.bar.animating(now)
            || self.rows.iter().any(|row| row.animating(now))
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        self.bar.paint(canvas, theme, self.track(), scale, now);
        let (width, height) = (self.area.width * scale, self.area.height * scale);
        let all = (self.rows.len() as u32 * STEP * scale).max(1);
        let (Some(mut rows), Some(mut view)) =
            (Pixmap::new(width, all), Pixmap::new(width, height))
        else {
            return;
        };
        rows.fill(super::skia(theme.surface));
        let lifted = self.dragged().and_then(|held| self.place_of(held.index));
        let below = (0..self.rows.len()).filter(|&place| Some(place) != lifted);
        for place in below.chain(lifted) {
            self.rows[place].paint(&mut rows.as_mut(), theme, assets, scale, now);
        }
        let shift = self.glide.value(now) - (self.first as u32 * STEP) as f32;
        let paint = PixmapPaint::default();
        let up = -(shift * scale as f32).round() as i32;
        view.draw_pixmap(0, up, rows.as_ref(), &paint, Transform::identity(), None);
        canvas.draw_pixmap(
            (self.area.x * scale) as i32,
            (self.area.y * scale) as i32,
            view.as_ref(),
            &paint,
            Transform::identity(),
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_wraps_and_stays_in_view() {
        let mut list = List::new(0, 0, 100, 3);
        list.reset(5, true);
        list.step(-1);
        assert_eq!((list.selected, list.offset), (4, 2));
        list.step(1);
        assert_eq!((list.selected, list.offset), (0, 0));
        list.page(1);
        assert_eq!((list.selected, list.offset), (3, 1));
        assert!(list.scroll(NOTCH));
        assert!(!list.scroll(NOTCH));
    }
}
