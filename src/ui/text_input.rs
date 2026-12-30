use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    fill_rounded,
    icon::Icon,
    layout::{icon, Style},
    state::{Input, Rect, State},
    theme::{self, Theme},
    Assets,
};

const RADIUS: u32 = theme::RADIUS;
const PADDING: u32 = theme::SPACE_S;
const ICON: u32 = 20;
const GAP: u32 = theme::SPACE_S;
const TEXT: u32 = theme::TEXT;
const HEIGHT: u32 = theme::CONTROL_L;
const CARET: u32 = 2;
const LIMIT: usize = 100;

#[derive(Clone, Copy)]
pub enum Edit {
    Insert(char),
    Backspace,
    Delete,
    DeleteWord,
    Clear,
    Left,
    Right,
    Home,
    End,
    Up,
    Down,
    PageUp,
    PageDown,
    Menu,
    Pin,
    Submit,
    Cancel,
}

pub struct TextInput {
    area: Rect,
    placeholder: &'static str,
    value: String,
    cursor: usize,
    preedit: String,
    state: State,
}

impl TextInput {
    pub fn new(x: u32, y: u32, width: u32, placeholder: &'static str) -> Self {
        let mut state = State::default();
        state.subtle = true;
        Self {
            area: Rect {
                x,
                y,
                width,
                height: HEIGHT,
            },
            placeholder,
            value: String::new(),
            cursor: 0,
            preedit: String::new(),
            state,
        }
    }

    pub fn value(&self) -> &str {
        &self.value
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

    pub fn edit(&mut self, edit: Edit) {
        match edit {
            Edit::Insert(c) if self.value.chars().count() < LIMIT => {
                self.value.insert(self.cursor, c);
                self.cursor += c.len_utf8();
            }
            Edit::Backspace if self.cursor > 0 => {
                self.cursor = self.before();
                self.value.remove(self.cursor);
            }
            Edit::Delete if self.cursor < self.value.len() => {
                self.value.remove(self.cursor);
            }
            Edit::DeleteWord => {
                let head = self.value[..self.cursor].trim_end();
                let start = head.rfind(' ').map_or(0, |space| space + 1);
                self.value.replace_range(start..self.cursor, "");
                self.cursor = start;
            }
            Edit::Clear => {
                self.value.clear();
                self.cursor = 0;
            }
            Edit::Left => self.cursor = self.before(),
            Edit::Right => self.cursor = self.after(),
            Edit::Home => self.cursor = 0,
            Edit::End => self.cursor = self.value.len(),
            _ => {}
        }
    }

    pub fn compose(&mut self, commit: &str, preedit: String) {
        for c in commit.chars().filter(|c| !c.is_control()) {
            self.edit(Edit::Insert(c));
        }
        self.preedit = preedit;
    }

    pub fn handle(&mut self, input: Input) -> bool {
        self.state.handle(self.area, input).redraw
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
        now: Instant,
    ) {
        let area = self.area;
        let (background, color) = self.state.colors(theme, now);
        if let Some(background) = background {
            fill_rounded(canvas, area, RADIUS, background, scale);
        }
        let style = |color| Style {
            color,
            fill: 0.0,
            scale,
            zoom: 1.0,
            opacity: 1.0,
        };
        let top = area.y + (area.height - ICON) / 2;
        icon(Icon::Search).paint(canvas, assets, &style(theme.muted), area.x + PADDING, top);

        let left = area.x + PADDING + ICON + GAP;
        let room = area.x + area.width - PADDING - CARET - left;
        let mut start = 0;
        while assets.text.measure(&self.value[start..self.cursor], TEXT).0 > room {
            start += self.value[start..].chars().next().map_or(1, char::len_utf8);
        }
        let mut end = self.value.len();
        while end > self.cursor && assets.text.measure(&self.value[start..end], TEXT).0 > room {
            end -= self.value[..end]
                .chars()
                .next_back()
                .map_or(1, char::len_utf8);
        }
        let height = assets.text.measure("", TEXT).1;
        let top = area.y + (area.height - height) / 2;
        let before = &self.value[start..self.cursor];
        let typed = if self.preedit.is_empty() {
            self.value[start..end].to_string()
        } else {
            format!("{before}{}{}", self.preedit, &self.value[self.cursor..end])
        };
        let (shown, color) = if typed.is_empty() {
            (self.placeholder.to_string(), theme.muted)
        } else {
            (assets.text.truncate_at(&typed, room, TEXT), color)
        };
        assets.text.draw(
            canvas,
            &shown,
            TEXT,
            scale,
            color,
            left * scale,
            top * scale,
        );

        let mut x = left + assets.text.measure(before, TEXT).0;
        if !self.preedit.is_empty() {
            let width = assets.text.measure(&self.preedit, TEXT).0;
            let underline = Rect {
                x,
                y: top + height,
                width: width.min(room),
                height: 1,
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
        fill_rounded(canvas, caret, 1, theme.accent_text, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_whole_characters_and_words() {
        let mut input = TextInput::new(0, 0, 200, "");
        for c in "foot é".chars() {
            input.edit(Edit::Insert(c));
        }
        input.edit(Edit::Backspace);
        assert_eq!(input.value(), "foot ");
        input.edit(Edit::DeleteWord);
        assert_eq!(input.value(), "");
    }
}
