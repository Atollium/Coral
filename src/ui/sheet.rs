//! A popup of pages: a switch, a scrolling list, details and confirmations.

use super::{
    button::{self, Button},
    icon::Icon,
    layout::{label, parted, parted_caption, Element},
    popup::{Key, Listing, Popup, PADDING},
    state::{Fade, Rect},
    text::Text,
    text_input::TextInput,
    theme,
};

pub const WIDTH: u32 = 320;
/// At the sides of the panel's contents.
pub const MARGIN: u32 = theme::PANEL_PADDING;
/// Between the groups of a panel.
pub const SPLIT: u32 = theme::SPACE_S + 1;
/// Where the names beside a leading icon start.
pub const BODY: u32 = MARGIN + button::TILE + theme::SPACE_XS;
/// Space inside a button, left of its text.
pub const INSET: u32 = theme::ROW_INSET;
/// Rows of the list in view. The rest are reached by scrolling.
pub const LISTED: usize = 5;
pub const INNER: u32 = WIDTH - 2 * MARGIN;
/// The room for a row's name.
pub const NAME: u32 = WIDTH - MARGIN - BODY - 2 * INSET - theme::ICON_XS - theme::SPACE_S;
const DETAIL: u32 = INNER - 2 * INSET;
/// The surface keeps this size, which holds the tallest page: a device's
/// details.
const HEIGHT: u32 =
    2 * PADDING + theme::CONTROL + SPLIT + (theme::ROW + theme::ROW_GAP) * (LISTED as u32 + 3);
/// Scrolled distance that moves the list by one.
const NOTCH: f64 = 15.0;

/// A page being laid out, top to bottom. `A` is what choosing an item does.
pub struct Sheet<A> {
    items: Vec<Button>,
    actions: Vec<A>,
    bottom: u32,
    dividers: Vec<u32>,
    list: Option<Listing>,
    /// The line under the header is due before what comes next.
    under_header: bool,
    field: Option<(TextInput, u32)>,
    /// Space is due before the next control.
    spaced: bool,
}

impl<A: Default> Default for Sheet<A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A: Default> Sheet<A> {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            actions: Vec::new(),
            bottom: PADDING,
            dividers: Vec::new(),
            list: None,
            under_header: false,
            field: None,
            spaced: false,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Makes what is there so far the page's header. A line follows it once
    /// something comes under it.
    pub fn head(&mut self) {
        self.under_header = !self.items.is_empty();
    }

    /// Returns whether the header's line was due.
    fn leave_header(&mut self) -> bool {
        let due = std::mem::take(&mut self.under_header);
        if due {
            self.line();
        }
        due
    }

    fn line(&mut self) {
        self.dividers.push(self.bottom + SPLIT / 2);
        self.bottom += SPLIT;
        self.spaced = false;
    }

    pub fn divide(&mut self) {
        // The header's line also serves as this one.
        if !self.leave_header() {
            self.line();
        }
    }

    pub fn push(&mut self, content: Element, height: u32, action: A) -> &mut Button {
        self.leave_header();
        if self.spaced {
            self.bottom += theme::ROW_GAP;
        }
        self.spaced = true;
        let area = Rect {
            x: MARGIN,
            y: self.bottom,
            width: INNER,
            height,
        };
        self.bottom += height;
        let mut row = Button::sized(area, content);
        row.left = true;
        row.state.subtle = true;
        self.items.push(row);
        self.actions.push(action);
        let last = self.items.len() - 1;
        &mut self.items[last]
    }

    /// What comes until `end_list` is a scrolling list, from its row `first`.
    pub fn start_list(&mut self, first: usize) {
        let at = self.items.len();
        self.list = Some(Listing {
            items: at..at,
            top: 0,
            bottom: 0,
            first,
        });
    }

    pub fn end_list(&mut self) {
        let Some(list) = &mut self.list else {
            return;
        };
        list.items.end = self.items.len();
        if let Some(row) = self.items.get(list.items.start) {
            list.top = row.area().y;
            list.bottom = self.bottom;
        }
    }

    /// A row of the list: an icon, a name and a line under it.
    pub fn entry(
        &mut self,
        symbol: Icon,
        name: String,
        detail: Option<&str>,
        action: A,
    ) -> &mut Button {
        let mut lines = vec![label(&name)];
        lines.extend(detail.map(parted_caption));
        let content = Element::Row(vec![Element::Leading(symbol), Element::Stack(lines)]);
        let row = self.push(content, theme::ROW, action);
        row.inset = 0;
        row
    }

    /// A small button on top of the right end of the last row.
    pub fn corner(&mut self, symbol: Icon, action: A) {
        let Some(row) = self.items.last().map(Button::area) else {
            return;
        };
        let side = theme::CONTROL_S;
        let area = Rect {
            x: row.x + row.width - side - theme::SPACE_XS,
            y: row.y + (row.height - side) / 2,
            width: side,
            height: side,
        };
        let mut button = Button::sized(area, Element::Badge(symbol));
        button.state.subtle = true;
        self.items.push(button);
        self.actions.push(action);
    }

    /// A button that does something to what the page is about.
    pub fn action(&mut self, symbol: Icon, text: &str, action: A) -> &mut Button {
        let content = Element::Row(vec![Element::SmallIcon(symbol), label(text)]);
        self.push(content, theme::CONTROL, action)
    }

    /// The top row of a page, which goes back.
    pub fn heading(&mut self, text: &mut Text, name: &str, action: A) {
        let name = text.truncate(name, NAME);
        let title = Element::Row(vec![Element::SmallIcon(Icon::Back), label(&name)]);
        self.push(title, theme::CONTROL, action);
        self.head();
    }

    /// A line that only informs.
    pub fn notice(&mut self, text: &mut Text, message: &str, height: u32) {
        let message = text.truncate(message, DETAIL);
        self.spaced = false;
        let row = self.push(parted(&message), height, A::default());
        row.state.disabled = true;
    }

    pub fn field(&mut self, placeholder: &'static str, symbol: Icon, masked: bool) {
        self.leave_header();
        self.bottom += theme::ROW_GAP;
        let mut field = TextInput::new(MARGIN, 0, INNER, placeholder, Some(symbol));
        field.masked = masked;
        self.field = Some((field, self.bottom));
        self.bottom += theme::CONTROL_L;
        self.spaced = true;
    }

    /// The popup, with the page against the bar.
    pub fn finish(mut self, under_bar: bool) -> (Popup, Vec<A>) {
        let used = self.bottom + PADDING;
        let top = if under_bar {
            0
        } else {
            HEIGHT.saturating_sub(used)
        };
        for item in &mut self.items {
            item.set_y(item.area().y + top);
        }
        let mut content = Popup::placed(self.items, (WIDTH, HEIGHT));
        content.dividers = self.dividers.iter().map(|y| y + top).collect();
        content.list = self.list.map(|mut list| {
            list.top += top;
            list.bottom += top;
            list
        });
        content.field = self.field.map(|(mut field, y)| {
            field.set_y(y + top);
            field
        });
        content.visible = Some(Rect {
            x: 0,
            y: top,
            width: WIDTH,
            height: used,
        });
        (content, self.actions)
    }
}

/// The connected one, marked like the chosen device in the mixer.
pub fn current(row: &mut Button) {
    row.state.row = true;
    row.state.set_active(true);
    row.cursor = Fade::at(true);
}

/// Which part of a list is in view.
#[derive(Default)]
pub struct Scroll {
    /// The first row in view.
    pub first: usize,
    distance: f64,
}

/// The furthest a list of `count` rows scrolls.
pub fn furthest(count: usize) -> usize {
    count.saturating_sub(LISTED)
}

impl Scroll {
    /// Keeps within a list that got shorter.
    pub fn clamp(&mut self, count: usize) {
        self.first = self.first.min(furthest(count));
    }

    /// Returns whether the list moved.
    pub fn wheel(&mut self, amount: f64, count: usize) -> bool {
        self.distance += amount;
        let steps = (self.distance / NOTCH).trunc();
        self.distance -= steps * NOTCH;
        let first = (self.first as isize + steps as isize).clamp(0, furthest(count) as isize);
        let moved = first as usize != self.first;
        self.first = first as usize;
        moved
    }

    /// Scrolls before the keyboard would step out of view, to the nearest
    /// position that brings a usable row in. `at_start` and `at_end` tell
    /// whether the focus is on the first or last item of the list. Returns
    /// whether it moved.
    pub fn key(
        &mut self,
        key: Key,
        (at_start, at_end): (bool, bool),
        count: usize,
        usable: impl Fn(usize) -> bool,
    ) -> bool {
        let from = self.first;
        let first = match key {
            Key::Next | Key::Right if at_end => {
                (from + 1..=furthest(count)).find(|&at| usable(at + LISTED - 1))
            }
            Key::Previous | Key::Left if at_start => (0..from).rev().find(|&at| usable(at)),
            _ => None,
        };
        self.first = first.unwrap_or(from);
        first.is_some()
    }
}
