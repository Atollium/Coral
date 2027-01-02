use smithay_client_toolkit::{reexports::client::QueueHandle, shell::wlr_layer::Anchor};

use crate::{
    app::Coral,
    popup::{Action, Kind},
    services::history::Content,
    ui::{
        icon::Icon,
        layout::{label, Element},
        popup::{Key, Popup},
        sheet::{self, Scroll, Sheet, LISTED},
        state::Fade,
        text::Text,
        theme,
    },
    widgets::osd::Notice,
};

const ENTRY_WIDTH: u32 = sheet::INNER - 2 * sheet::INSET - theme::CONTROL_S - theme::SPACE_S;
const PREVIEW_WORDS: usize = 100;

#[derive(Default)]
pub struct Panel {
    scroll: Scroll,
    clearing: bool,
}

fn preview(text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().take(PREVIEW_WORDS).collect();
    words.join(" ")
}

fn row(text: &mut Text, content: &Content) -> Element {
    match content {
        Content::Text(copied) => label(&text.truncate(&preview(copied), ENTRY_WIDTH)),
        Content::Image(picture) => {
            let size = format!("{} × {}", picture.width, picture.height);
            Element::Row(vec![
                Element::Preview(picture.thumbnail.clone()),
                label("Image"),
                Element::Caption(size),
            ])
        }
    }
}

impl Coral {
    fn browsing_clipboard(&self) -> bool {
        self.popup
            .as_ref()
            .is_some_and(|open| open.kind == Kind::Clipboard)
    }

    pub fn clipboard_panel(&mut self) -> (Popup, Vec<Action>) {
        let count = self.history.entries.len();
        self.clipboard_view.clearing &= count > 0;
        self.clipboard_view.scroll.clamp(count);
        let text = &mut self.assets.text;
        let mut sheet = Sheet::<Action>::new();
        if self.clipboard_view.clearing {
            sheet.heading(text, "Clipboard", Action::AskToClearHistory(false));
            let warning = "The whole history will be removed.";
            sheet.fact(text, warning, theme::CONTROL);
            let clear = sheet.action(Icon::Forget, "Clear all", Action::ClearHistory);
            clear.danger = Fade::at(true);
            sheet.action(Icon::Close, "Cancel", Action::AskToClearHistory(false));
            return sheet.finish(self.edge == Anchor::TOP);
        }
        sheet.title("Clipboard");
        if count == 0 {
            sheet.notice(text, "Nothing copied yet", theme::CONTROL);
            return sheet.finish(self.edge == Anchor::TOP);
        }
        sheet.section("History");
        let first = self.clipboard_view.scroll.first;
        sheet.start_list(first);
        sheet.scrollable(count);
        for entry in self.history.entries.iter().skip(first).take(LISTED) {
            let content = row(text, &entry.content);
            sheet.push(content, theme::CONTROL, Action::CopyEntry(entry.id));
            sheet.corner(Icon::Close, Action::DropEntry(entry.id));
        }
        sheet.end_list();
        sheet.divide();
        let ask = Action::AskToClearHistory(true);
        sheet.action(Icon::Forget, "Clear all", ask).warns = true;
        sheet.finish(self.edge == Anchor::TOP)
    }

    pub fn refresh_clipboard_panel(&mut self, qh: &QueueHandle<Self>) {
        if !self.browsing_clipboard() {
            return;
        }
        let (content, actions) = self.clipboard_panel();
        self.replace_panel(qh, content, actions, 0.0);
    }

    pub fn copy_entry(&mut self, qh: &QueueHandle<Self>, id: u32) {
        self.history.copy(id, qh);
        self.close_popup(qh);
        self.show_osd(qh, Notice::Copied);
    }

    pub fn drop_entry(&mut self, qh: &QueueHandle<Self>, id: u32) {
        self.history.entries.remove(id);
        self.clipboard_view.scroll.clamp(self.history.entries.len());
        self.refresh_clipboard_panel(qh);
    }

    pub fn ask_to_clear_history(&mut self, qh: &QueueHandle<Self>, clearing: bool) {
        self.clipboard_view.clearing = clearing;
        if !self.browsing_clipboard() {
            return;
        }
        let (content, actions) = self.clipboard_panel();
        let side = if clearing { 1.0 } else { -1.0 };
        self.replace_panel(qh, content, actions, side);
    }

    pub fn clear_history(&mut self, qh: &QueueHandle<Self>) {
        self.history.entries.clear();
        self.clipboard_view = Panel::default();
        self.refresh_clipboard_panel(qh);
    }

    pub fn clipboard_back(&mut self, qh: &QueueHandle<Self>) -> bool {
        if !self.clipboard_view.clearing || !self.browsing_clipboard() {
            return false;
        }
        self.ask_to_clear_history(qh, false);
        true
    }

    pub fn scroll_clipboard(&mut self, qh: &QueueHandle<Self>, amount: f64) {
        let count = self.history.entries.len();
        if self.clipboard_view.scroll.wheel(amount, count) {
            self.refresh_clipboard_panel(qh);
        }
    }

    pub fn scroll_clipboard_for_key(&mut self, qh: &QueueHandle<Self>, key: Key) {
        let Some(open) = self.popup.as_ref().filter(|p| p.kind == Kind::Clipboard) else {
            return;
        };
        let (Some(focus), Some(list)) = (open.content.focus(), &open.content.list) else {
            return;
        };
        let ends = (focus == list.items.start, focus + 1 == list.items.end);
        let count = self.history.entries.len();
        if self.clipboard_view.scroll.key(key, ends, count, |_| true) {
            self.refresh_clipboard_panel(qh);
        }
    }
}
