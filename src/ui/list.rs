use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    button::Button,
    icon::Icon,
    layout::Element,
    state::{Input, Rect},
    text::Text,
    theme::{self, Theme},
    Assets,
};

const NOTCH: f64 = 15.0;
const ROW: u32 = theme::CONTROL_L;
const BETWEEN: u32 = 2;

pub struct List {
    area: Rect,
    visible: usize,
    len: usize,
    selected: usize,
    offset: usize,
    scrolled: f64,
    pointer: Option<(f64, f64)>,
    shown: usize,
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
            scrolled: 0.0,
            pointer: None,
            shown: 0,
            rows: Vec::new(),
        }
    }

    pub fn height(&self) -> u32 {
        self.area.height
    }

    pub fn selected(&self) -> Option<usize> {
        (self.len > 0).then_some(self.selected)
    }

    pub fn reset(&mut self, len: usize) {
        self.len = len;
        self.selected = 0;
        self.offset = 0;
        self.rows.clear();
    }

    pub fn step(&mut self, by: isize) {
        if self.len > 0 {
            let len = self.len as isize;
            self.select((self.selected as isize + by).rem_euclid(len) as usize);
        }
    }

    pub fn page(&mut self, by: isize) {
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

    pub fn fill(
        &mut self,
        text: &mut Text,
        mut row: impl FnMut(usize, &mut Text) -> (Element, Option<Icon>),
    ) {
        let end = (self.offset + self.visible).min(self.len);
        let same = self.rows.len() == end - self.offset && self.shown == self.offset;
        if !same {
            self.rows = (self.offset..end)
                .enumerate()
                .map(|(place, index)| {
                    let area = Rect {
                        x: self.area.x,
                        y: self.area.y + place as u32 * (ROW + BETWEEN),
                        width: self.area.width,
                        height: ROW,
                    };
                    let (content, trailing) = row(index, text);
                    let mut button = Button::sized(area, content);
                    button.trailing = trailing;
                    button.left = true;
                    button.state.row = true;
                    if let Some((x, y)) = self.pointer {
                        button.handle(Input::At(x, y));
                    }
                    button
                })
                .collect();
            self.shown = self.offset;
        }
        for (place, button) in self.rows.iter_mut().enumerate() {
            button
                .state
                .set_active(self.offset + place == self.selected);
        }
    }

    pub fn pointer(&self) -> Option<(f64, f64)> {
        self.pointer
    }

    pub fn invalidate(&mut self) {
        self.rows.clear();
    }

    pub fn row_at(&mut self, x: f64, y: f64) -> Option<(usize, Rect)> {
        let place = self.rows.iter().position(|r| r.area().contains(x, y))?;
        self.select(self.offset + place);
        Some((self.selected, self.rows[place].area()))
    }

    pub fn selected_area(&self) -> Option<Rect> {
        let place = self.selected.checked_sub(self.offset)?;
        self.rows.get(place).map(Button::area)
    }

    pub fn handle(&mut self, input: Input) -> (bool, Option<usize>) {
        match input {
            Input::At(x, y) => self.pointer = Some((x, y)),
            Input::Gone => self.pointer = None,
            Input::Press | Input::Release => {}
        }
        let mut redraw = false;
        let mut chosen = None;
        for (place, row) in self.rows.iter_mut().enumerate() {
            let response = row.handle(input);
            redraw |= response.redraw;
            if response.clicked {
                chosen = Some(self.offset + place);
            }
        }
        (redraw, chosen)
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.rows.iter().any(|row| row.animating(now))
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        for row in &self.rows {
            row.paint(canvas, theme, assets, scale, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_wraps_and_stays_in_view() {
        let mut list = List::new(0, 0, 100, 3);
        list.reset(5);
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
