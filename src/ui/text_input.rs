use std::{
    borrow::Cow,
    cell::Cell,
    time::{Duration, Instant},
};

use resvg::tiny_skia::{PixmapMut, PixmapPaint, Transform};

use super::{
    fill_rounded,
    icon::Icon,
    state::{Input, Rect, State},
    text::Text,
    theme::{self, Theme},
    Assets,
};

const RADIUS: u32 = theme::RADIUS;
const PADDING: u32 = theme::SPACE_S;
const ICON: u32 = theme::ICON_S;
const GAP: u32 = theme::SPACE_S;
const HEIGHT: u32 = theme::CONTROL_L;
const CARET: u32 = theme::STROKE_FOCUS;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const LIMIT: usize = 100;

#[derive(Clone, Copy)]
pub enum Edit {
    Insert(char),
    Backspace,
    Delete,
    DeleteWord,
    Clear,
    /// The cursor moves. True keeps the other end of the selection.
    Left(bool),
    Right(bool),
    Home(bool),
    End(bool),
    SelectAll,
    Copy,
    Cut,
    Paste,
    Up,
    Down,
    NextTab,
    PreviousTab,
    PageUp,
    PageDown,
    Menu,
    Pin,
    Submit,
    Cancel,
}

pub struct TextInput {
    area: Rect,
    icon: Option<Icon>,
    placeholder: &'static str,
    value: String,
    cursor: usize,
    /// The other end of the selection. At the cursor when nothing is selected.
    anchor: usize,
    /// The first byte in view, so long text scrolls only when it has to.
    scroll: Cell<usize>,
    pointer: f64,
    dragging: bool,
    clicked: Option<Instant>,
    preedit: String,
    state: State,
    /// Without a fill, as the header of a panel.
    pub bare: bool,
    /// Draws dots in place of the text, as for a password.
    pub masked: bool,
}

impl TextInput {
    /// `icon` leads the field, such as a magnifying glass for a search.
    pub fn new(x: u32, y: u32, width: u32, placeholder: &'static str, icon: Option<Icon>) -> Self {
        let mut state = State::default();
        state.subtle = true;
        Self {
            area: Rect {
                x,
                y,
                width,
                height: HEIGHT,
            },
            icon,
            placeholder,
            value: String::new(),
            cursor: 0,
            anchor: 0,
            scroll: Cell::new(0),
            pointer: 0.0,
            dragging: false,
            clicked: None,
            preedit: String::new(),
            state,
            bare: false,
            masked: false,
        }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn area(&self) -> Rect {
        self.area
    }

    pub fn set_y(&mut self, y: u32) {
        self.area.y = y;
    }

    /// What is drawn for a stretch of the value.
    fn shown<'a>(&self, part: &'a str) -> Cow<'a, str> {
        if self.masked {
            "•".repeat(part.chars().count()).into()
        } else {
            part.into()
        }
    }

    fn before(&self) -> usize {
        self.value[..self.cursor]
            .chars()
            .next_back()
            .map_or(0, |c| self.cursor - c.len_utf8())
    }

    fn after(&self) -> usize {
        self.value[self.cursor..]
            .chars()
            .next()
            .map_or(self.cursor, |c| self.cursor + c.len_utf8())
    }

    pub fn selection(&self) -> Option<&str> {
        let (from, to) = self.range();
        (from < to).then(|| &self.value[from..to])
    }

    fn range(&self) -> (usize, usize) {
        (self.cursor.min(self.anchor), self.cursor.max(self.anchor))
    }

    fn move_to(&mut self, cursor: usize, selecting: bool) {
        self.cursor = cursor;
        if !selecting {
            self.anchor = cursor;
        }
    }

    /// Removes the selection. Returns whether there was one.
    fn remove_selection(&mut self) -> bool {
        let (from, to) = self.range();
        self.value.replace_range(from..to, "");
        self.move_to(from, false);
        from < to
    }

    pub fn edit(&mut self, edit: Edit) {
        match edit {
            Edit::Insert(c) => {
                self.remove_selection();
                if self.value.chars().count() < LIMIT {
                    self.value.insert(self.cursor, c);
                    self.move_to(self.cursor + c.len_utf8(), false);
                }
            }
            Edit::Backspace => {
                if !self.remove_selection() && self.cursor > 0 {
                    self.move_to(self.before(), false);
                    self.value.remove(self.cursor);
                }
            }
            Edit::Delete => {
                if !self.remove_selection() && self.cursor < self.value.len() {
                    self.value.remove(self.cursor);
                }
            }
            Edit::DeleteWord => {
                if !self.remove_selection() {
                    let head = self.value[..self.cursor].trim_end();
                    let start = head.rfind(' ').map_or(0, |space| space + 1);
                    self.value.replace_range(start..self.cursor, "");
                    self.move_to(start, false);
                }
            }
            Edit::Cut => {
                self.remove_selection();
            }
            Edit::Clear => {
                self.value.clear();
                self.move_to(0, false);
            }
            Edit::SelectAll => {
                self.anchor = 0;
                self.cursor = self.value.len();
            }
            // Without Shift, an arrow goes to that end of the selection.
            Edit::Left(false) if self.selection().is_some() => self.move_to(self.range().0, false),
            Edit::Right(false) if self.selection().is_some() => self.move_to(self.range().1, false),
            Edit::Left(selecting) => self.move_to(self.before(), selecting),
            Edit::Right(selecting) => self.move_to(self.after(), selecting),
            Edit::Home(selecting) => self.move_to(0, selecting),
            Edit::End(selecting) => self.move_to(self.value.len(), selecting),
            _ => {}
        }
    }

    pub fn compose(&mut self, commit: &str, preedit: String) {
        for c in commit.chars().filter(|c| !c.is_control()) {
            self.edit(Edit::Insert(c));
        }
        if !preedit.is_empty() {
            self.remove_selection();
        }
        self.preedit = preedit;
    }

    /// Where the text starts, and the width it has.
    fn span(&self) -> (u32, u32) {
        let lead = if self.icon.is_some() { ICON + GAP } else { 0 };
        let left = self.area.x + PADDING + lead;
        (left, self.area.x + self.area.width - PADDING - CARET - left)
    }

    /// The character boundary nearest to the pointer.
    fn index_at(&self, x: f64, text: &mut Text) -> usize {
        let start = self.scroll.get().min(self.value.len());
        let left = self.span().0 as f64;
        self.value
            .char_indices()
            .map(|(i, _)| i)
            .chain([self.value.len()])
            .filter(|&i| i >= start)
            .map(|i| {
                let at = left
                    + text
                        .measure(&self.shown(&self.value[start..i]), theme::BODY)
                        .0 as f64;
                (i, (at - x).abs())
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(start, |(i, _)| i)
    }

    pub fn handle(&mut self, input: Input, text: &mut Text) -> bool {
        let mut redraw = self.state.handle(self.area, input).redraw;
        match input {
            Input::At(x, _) => {
                self.pointer = x;
                if self.dragging {
                    let cursor = self.index_at(x, text);
                    redraw |= cursor != self.cursor;
                    self.move_to(cursor, true);
                }
            }
            Input::Press if self.state.hovered() => {
                let now = Instant::now();
                // A second click selects everything.
                if self.clicked.is_some_and(|at| now - at < DOUBLE_CLICK) {
                    self.edit(Edit::SelectAll);
                } else {
                    let cursor = self.index_at(self.pointer, text);
                    self.move_to(cursor, false);
                    self.dragging = true;
                }
                self.clicked = Some(now);
                redraw = true;
            }
            Input::Release => self.dragging = false,
            Input::Press | Input::Gone => {}
        }
        redraw
    }

    pub fn hovered(&self) -> bool {
        self.state.hovered()
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.state.animating(now)
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        _: Instant,
    ) {
        let area = self.area;
        // A field keeps one fill, so the selection stands out in every state.
        if !self.bare {
            fill_rounded(canvas, area, RADIUS, theme.hover, scale);
        }
        let color = theme::BODY.color(theme);
        if let Some(name) = self.icon {
            let image = assets.icons.get(name, false, ICON * scale, theme.muted);
            let x = (area.x + PADDING) * scale;
            let y = (area.y + (area.height - ICON) / 2) * scale;
            canvas.draw_pixmap(
                x as i32,
                y as i32,
                image,
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        let (left, room) = self.span();
        let mut start = self.scroll.get().min(self.cursor);
        while !self.value.is_char_boundary(start) {
            start -= 1;
        }
        while assets
            .text
            .measure(&self.shown(&self.value[start..self.cursor]), theme::BODY)
            .0
            > room
        {
            start += self.value[start..].chars().next().map_or(1, char::len_utf8);
        }
        // Scroll back when deleting leaves room.
        while let Some(c) = self.value[..start].chars().next_back() {
            if assets
                .text
                .measure(
                    &self.shown(&self.value[start - c.len_utf8()..]),
                    theme::BODY,
                )
                .0
                > room
            {
                break;
            }
            start -= c.len_utf8();
        }
        self.scroll.set(start);
        let mut end = self.value.len();
        while end > self.cursor
            && assets
                .text
                .measure(&self.shown(&self.value[start..end]), theme::BODY)
                .0
                > room
        {
            end -= self.value[..end]
                .chars()
                .next_back()
                .map_or(1, char::len_utf8);
        }
        let height = assets.text.measure("", theme::BODY).1;
        let top = area.y + (area.height - height) / 2;
        let before = &self.value[start..self.cursor];
        let typed = if self.preedit.is_empty() {
            self.shown(&self.value[start..end]).into_owned()
        } else {
            let after = self.shown(&self.value[self.cursor..end]);
            format!("{}{}{after}", self.shown(before), self.preedit)
        };
        let (shown, color) = if typed.is_empty() {
            (self.placeholder.to_string(), theme::BODY_MUTED.color(theme))
        } else {
            (assets.text.truncate_at(&typed, room, theme::BODY), color)
        };
        let (from, to) = self.range();
        let (from, to) = (from.max(start), to.min(end));
        if from < to {
            let x = assets
                .text
                .measure(&self.shown(&self.value[start..from]), theme::BODY)
                .0;
            let right = assets
                .text
                .measure(&self.shown(&self.value[start..to]), theme::BODY)
                .0;
            let selected = Rect {
                x: left + x,
                y: top,
                width: right.min(room).saturating_sub(x),
                height,
            };
            fill_rounded(canvas, selected, 0, theme.selection, scale);
        }
        assets.text.draw(
            canvas,
            &shown,
            theme::BODY,
            scale,
            color,
            left * scale,
            top * scale,
        );

        let mut x = left + assets.text.measure(&self.shown(before), theme::BODY).0;
        if !self.preedit.is_empty() {
            let width = assets.text.measure(&self.preedit, theme::BODY).0;
            let underline = Rect {
                x,
                y: top + height,
                width: width.min(room),
                height: theme::DIVIDER,
            };
            fill_rounded(canvas, underline, 0, theme.accent_text, scale);
            x += width;
        }
        let caret = Rect {
            x: x.min(left + room),
            y: top,
            width: CARET,
            height,
        };
        fill_rounded(canvas, caret, theme::RADIUS_MARK, theme.accent_text, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_whole_characters_and_words() {
        let mut input = TextInput::new(0, 0, 200, "", None);
        for c in "foot é".chars() {
            input.edit(Edit::Insert(c));
        }
        input.edit(Edit::Backspace);
        assert_eq!(input.value(), "foot ");
        input.edit(Edit::DeleteWord);
        assert_eq!(input.value(), "");
    }
}
