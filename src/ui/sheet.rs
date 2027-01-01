use super::{
    button::{self, Button},
    icon::Icon,
    layout::{label, parted, titled, Element},
    popup::{Key, Listing, Popup},
    scrollbar::Scrollbar,
    state::{Fade, Rect},
    text::Text,
    text_input::TextInput,
    theme,
};

pub const WIDTH: u32 = 344;
const PAD: u32 = theme::SPACE_XS;
const EDGE: u32 = theme::SHEET_EDGE;
pub const MARGIN: u32 = EDGE + PAD;
const BETWEEN: u32 = 2 * PAD + EDGE;
const SECTION: u32 = 28;
pub const SPLIT: u32 = theme::SPACE_S + 1;
pub const BODY: u32 = MARGIN + button::TILE + theme::SPACE_XS;
pub const INSET: u32 = theme::ROW_INSET;
pub const LISTED: usize = 5;
pub const INNER: u32 = WIDTH - 2 * MARGIN;
pub const NAME: u32 = WIDTH - MARGIN - BODY - 2 * INSET - theme::ICON_XS - theme::SPACE_S;
const DETAIL: u32 = INNER - 2 * INSET;
const HEIGHT: u32 = 2 * MARGIN
    + theme::CONTROL
    + 3 * BETWEEN
    + 2 * SECTION
    + (theme::ROW + theme::ROW_GAP) * (LISTED as u32 + 3);
const NOTCH: f64 = 15.0;
const ANSWER: u32 = 104;

pub struct Sheet<A> {
    items: Vec<Button>,
    actions: Vec<A>,
    bottom: u32,
    dividers: Vec<u32>,
    cards: Vec<(u32, u32)>,
    block: Option<u32>,
    sections: Vec<Button>,
    list: Option<Listing>,
    under_header: bool,
    field: Option<(TextInput, u32)>,
    spaced: bool,
    height: u32,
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
            bottom: MARGIN,
            dividers: Vec::new(),
            cards: Vec::new(),
            block: None,
            sections: Vec::new(),
            list: None,
            under_header: false,
            field: None,
            spaced: false,
            height: HEIGHT,
        }
    }

    pub fn tall(mut self, height: u32) -> Self {
        self.height = height;
        self
    }

    pub fn choices(&mut self, text: &mut Text, choices: Vec<(&str, A)>) {
        let count = choices.len() as u32;
        if count == 0 {
            return;
        }
        let width = (INNER - (count - 1) * theme::SPACE_XS) / count;
        self.bottom += theme::ROW_GAP;
        self.block.get_or_insert(self.bottom);
        for (i, (name, action)) in (0..).zip(choices) {
            let name = text.truncate(name, width.saturating_sub(2 * INSET));
            let area = Rect {
                x: MARGIN + i * (width + theme::SPACE_XS),
                y: self.bottom,
                width,
                height: theme::CONTROL,
            };
            let mut button = Button::sized(area, label(&name));
            button.state.subtle = true;
            button.state.carded = true;
            self.items.push(button);
            self.actions.push(action);
        }
        self.bottom += theme::CONTROL;
        self.spaced = true;
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn head(&mut self) {
        self.under_header = !self.items.is_empty();
        self.block = None;
        self.dividers.clear();
        for item in &mut self.items {
            item.state.carded = false;
        }
    }

    fn leave_header(&mut self) -> bool {
        let due = std::mem::take(&mut self.under_header);
        if due {
            self.line();
        }
        due
    }

    fn line(&mut self) {
        self.close_card();
        self.bottom += BETWEEN;
        self.spaced = false;
    }

    fn close_card(&mut self) {
        if let Some(top) = self.block.take() {
            self.cards.push((top, self.bottom));
        }
    }

    pub fn divide(&mut self) {
        if !self.leave_header() {
            self.line();
        }
    }

    pub fn push(&mut self, content: Element, height: u32, action: A) -> &mut Button {
        self.leave_header();
        let listing = self.list.as_ref().is_some_and(|list| list.bottom == 0);
        if self.spaced {
            if self.block.is_some() && !listing {
                self.dividers.push(self.bottom + theme::ROW_GAP / 2);
            }
            self.bottom += theme::ROW_GAP;
        }
        self.spaced = true;
        self.block.get_or_insert(self.bottom);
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
        row.state.carded = true;
        self.items.push(row);
        self.actions.push(action);
        let last = self.items.len() - 1;
        &mut self.items[last]
    }

    pub fn start_list(&mut self, first: usize) {
        let at = self.items.len();
        self.list = Some(Listing {
            items: at..at,
            top: 0,
            bottom: 0,
            first,
            count: 0,
        });
    }

    pub fn scrollable(&mut self, count: usize) {
        if let Some(list) = &mut self.list {
            list.count = count;
        }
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

    pub fn entry(
        &mut self,
        symbol: Icon,
        name: String,
        detail: Option<Element>,
        action: A,
    ) -> &mut Button {
        let mut lines = vec![label(&name)];
        lines.extend(detail);
        let content = Element::Row(vec![Element::Leading(symbol), Element::Stack(lines)]);
        let row = self.push(content, theme::ROW, action);
        row.inset = 0;
        row
    }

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
        button.state.nested = true;
        button.state.carded = true;
        self.items.push(button);
        self.actions.push(action);
    }

    pub fn section(&mut self, symbol: Icon, name: &str) {
        self.leave_header();
        let area = Rect {
            x: MARGIN,
            y: self.bottom.saturating_sub(PAD),
            width: INNER,
            height: SECTION - PAD,
        };
        let mut heading = Button::sized(area, titled(symbol, name));
        heading.left = true;
        heading.state.on_surface = true;
        heading.state.disabled = true;
        heading.state.readable = true;
        self.sections.push(heading);
        self.bottom += SECTION;
        self.spaced = false;
    }

    pub fn action(&mut self, symbol: Icon, text: &str, action: A) -> &mut Button {
        let content = Element::Row(vec![Element::SmallIcon(symbol), label(text)]);
        self.push(content, theme::CONTROL, action)
    }

    pub fn answers(&mut self, [back, forward]: [(Icon, &str, A); 2]) {
        let block = self.block.unwrap_or(self.bottom);
        for row in &mut self.items {
            if row.state.disabled && row.area().y >= block {
                row.left = false;
            }
        }
        self.divide();
        self.dividers.push(self.bottom - BETWEEN / 2);
        self.answer(MARGIN, back);
        self.answer(MARGIN + INNER - ANSWER, forward)
            .state
            .show_active();
        self.bottom += theme::CONTROL;
        self.spaced = true;
    }

    fn answer(&mut self, x: u32, (symbol, name, action): (Icon, &str, A)) -> &mut Button {
        let area = Rect {
            x,
            y: self.bottom,
            width: ANSWER,
            height: theme::CONTROL,
        };
        let content = Element::Row(vec![Element::SmallIcon(symbol), label(name)]);
        self.items.push(Button::sized(area, content));
        self.actions.push(action);
        let last = self.items.len() - 1;
        &mut self.items[last]
    }

    pub fn heading(&mut self, text: &mut Text, name: &str, action: A) {
        let name = text.truncate(name, NAME);
        let title = Element::Row(vec![Element::Badge(Icon::Back), Element::Title(name)]);
        self.push(title, theme::CONTROL, action);
        self.head();
    }

    fn still(&mut self, content: Element, height: u32) -> &mut Button {
        self.spaced = false;
        let row = self.push(content, height, A::default());
        row.state.disabled = true;
        row
    }

    pub fn notice(&mut self, text: &mut Text, message: &str, height: u32) -> &mut Button {
        let message = text.truncate(message, DETAIL);
        self.still(parted(&message), height)
    }

    pub fn fact(&mut self, text: &mut Text, message: &str, height: u32) -> &mut Button {
        let row = self.notice(text, message, height);
        row.state.readable = true;
        row
    }

    pub fn warning(&mut self, text: &mut Text, message: &str, height: u32) {
        self.fact(text, message, height).danger = Fade::at(true);
    }

    pub fn reading(&mut self, content: Element, height: u32) {
        self.still(content, height).state.readable = true;
    }

    pub fn field(&mut self, placeholder: &'static str, symbol: Icon, masked: bool) {
        self.leave_header();
        self.bottom += theme::ROW_GAP;
        let mut field = TextInput::new(MARGIN, 0, INNER, placeholder, Some(symbol));
        field.masked = masked;
        self.block.get_or_insert(self.bottom);
        self.field = Some((field, self.bottom));
        self.bottom += theme::CONTROL_L;
        self.spaced = true;
    }

    pub fn finish(mut self, under_bar: bool) -> (Popup, Vec<A>) {
        self.close_card();
        let used = self.bottom + MARGIN;
        let top = if under_bar {
            0
        } else {
            self.height.saturating_sub(used)
        };
        for item in &mut self.items {
            item.set_y(item.area().y + top);
        }
        for heading in &mut self.sections {
            heading.set_y(heading.area().y + top);
        }
        let mut content = Popup::placed(self.items, (WIDTH, self.height));
        content.fixed = self.sections;
        content.radius = theme::RADIUS_SHEET;
        content.inset = MARGIN + PAD;
        content.dividers = self.dividers.iter().map(|y| y + top).collect();
        content.cards = self
            .cards
            .iter()
            .map(|&(from, to)| Rect {
                x: EDGE,
                y: from + top - PAD,
                width: WIDTH - 2 * EDGE,
                height: to - from + 2 * PAD,
            })
            .collect();
        if let Some(list) = &self.list {
            content.scrollbar = Scrollbar::new(list.first, LISTED, list.count);
        }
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

pub fn current(row: &mut Button) {
    row.state.row = true;
    row.state.set_active(true);
    row.cursor = Fade::at(true);
}

#[derive(Default)]
pub struct Scroll {
    pub first: usize,
    distance: f64,
}

pub fn furthest(count: usize) -> usize {
    count.saturating_sub(LISTED)
}

impl Scroll {
    pub fn clamp(&mut self, count: usize) {
        self.first = self.first.min(furthest(count));
    }

    pub fn wheel(&mut self, amount: f64, count: usize) -> bool {
        self.distance += amount;
        let steps = (self.distance / NOTCH).trunc();
        self.distance -= steps * NOTCH;
        let first = (self.first as isize + steps as isize).clamp(0, furthest(count) as isize);
        let moved = first as usize != self.first;
        self.first = first as usize;
        moved
    }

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
