use std::time::Instant;

use resvg::tiny_skia::{Pixmap, PixmapMut, PixmapPaint, Transform};

use super::{
    button::Button,
    icon::Icon,
    layout::Element,
    motion::{self, Tween},
    state::{Input, Rect},
    text::Text,
    theme::{self, Theme},
    Assets,
};

const NOTCH: f64 = 15.0;
const ROW: u32 = theme::CONTROL_L;
const BETWEEN: u32 = theme::SPACE_XS;
const STEP: u32 = ROW + BETWEEN;

pub struct List {
    area: Rect,
    visible: usize,
    len: usize,
    selected: usize,
    offset: usize,
    /// The arrows are in use, so the selection shows its line.
    keyed: bool,
    /// A search shows what Enter opens.
    searching: bool,
    scrolled: f64,
    pointer: Option<(f64, f64)>,
    /// Where the view is, in pixels from the top of the whole list.
    glide: Tween,
    /// The first row built. Rows are placed relative to it.
    first: usize,
    rows: Vec<Button>,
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
    }

    pub fn step(&mut self, by: isize) {
        // The first press down only shows where the selection is.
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

    fn select(&mut self, index: usize) {
        self.selected = index;
        let lowest = (index + 1).saturating_sub(self.visible);
        self.offset = self.offset.clamp(lowest, index);
    }

    pub fn scroll(&mut self, amount: f64) -> bool {
        self.scrolled += amount;
        let steps = (self.scrolled / NOTCH).trunc();
        self.scrolled -= steps * NOTCH;
        let last = self.len.saturating_sub(self.visible) as isize;
        let offset = (self.offset as isize + steps as isize).clamp(0, last) as usize;
        let moved = offset != self.offset;
        self.offset = offset;
        moved
    }

    /// Builds the rows in view, and while scrolling those passing through.
    pub fn fill(
        &mut self,
        text: &mut Text,
        mut row: impl FnMut(usize, &mut Text) -> (Element, Option<Icon>),
    ) {
        let now = Instant::now();
        let target = (self.offset as u32 * STEP) as f32;
        // A long jump, as when wrapping around, is not animated.
        if (target - self.glide.value(now)).abs() > self.area.height as f32 {
            self.glide = Tween::new(target);
        }
        self.glide.go(target, motion::QUICK, now);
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
            // Kept rows keep their fades.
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
                button.state.row = true;
                button.state.on_surface = true;
                button
            });
            button.set_y((index - first) as u32 * STEP);
            let selected = index == self.selected;
            button
                .state
                .set_active(selected && (self.keyed || self.searching));
            button.cursor.set(selected && self.keyed, now);
            self.rows.push(button);
        }
        let pointer = self.local(self.pointer);
        for button in &mut self.rows {
            button.handle(pointer);
        }
    }

    /// The pointer in the rows' own coordinates.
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
        // Moving the pointer takes over from the keyboard.
        let mut taken = false;
        match input {
            Input::At(x, y) => {
                if self.pointer.is_some_and(|at| at != (x, y)) {
                    taken = std::mem::take(&mut self.keyed);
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
        self.glide.animating(now) || self.rows.iter().any(|row| row.animating(now))
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        // Drawn apart, so rows are cut off at the edges of the list.
        let (width, height) = (self.area.width * scale, self.area.height * scale);
        let all = (self.rows.len() as u32 * STEP * scale).max(1);
        let (Some(mut rows), Some(mut view)) =
            (Pixmap::new(width, all), Pixmap::new(width, height))
        else {
            return;
        };
        // Text is blended with what is under it, so the layer cannot be clear.
        rows.fill(super::skia(theme.surface));
        for row in &self.rows {
            row.paint(&mut rows.as_mut(), theme, assets, scale, now);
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
