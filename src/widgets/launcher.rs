mod menu;

use std::{collections::HashMap, path::PathBuf, rc::Rc, time::Instant};

use resvg::tiny_skia::PixmapMut;

use crate::{
    config::LauncherTab,
    services::{
        apps::App,
        order::Order,
        session::{self, Action},
    },
    ui::{
        footer::Footer,
        icon::Icon,
        layout::{label, Element},
        list::Reorder,
        popup::Key,
        search_panel::{self, SearchPanel},
        state::Input,
        tabs::Tabs,
        text_input::Edit,
        theme::{self, Theme},
        turn::{Axis, Turn},
        Assets,
    },
};
use menu::{Choice, Menu, Moves};

const NAME: u32 = search_panel::WIDTH
    - 2 * search_panel::PADDING
    - 2 * theme::ROW_INSET
    - theme::ICON_L
    - theme::ICON_XS
    - 2 * theme::SPACE_S;
const TABS: u32 = 136;

const CATEGORIES: [(Icon, &str, &[&str]); 8] = [
    (Icon::Launcher, "All apps", &[]),
    (Icon::Pin, "Pinned", &[]),
    (Icon::Globe, "Internet", &["Network"]),
    (
        Icon::Music,
        "Media",
        &["AudioVideo", "Audio", "Video", "Graphics"],
    ),
    (Icon::Code, "Development", &["Development"]),
    (Icon::Game, "Games", &["Game"]),
    (Icon::Gear, "System", &["System", "Settings"]),
    (Icon::Wrench, "Utilities", &["Utility", "Office"]),
];
const SETTINGS: usize = 0;
const POWER: usize = 1;
const BUTTONS: [Icon; 2] = [Icon::Gear, Icon::Power];
const ALL: usize = 0;
const PINNED: usize = 1;

fn tabs() -> [(Icon, &'static str); CATEGORIES.len()] {
    CATEGORIES.map(|(icon, name, _)| (icon, name))
}

fn in_tab(tab: usize, app: &App, order: &Order) -> bool {
    match tab {
        PINNED => order.pinned(&app.id),
        ALL => true,
        _ => app
            .categories
            .split(';')
            .any(|category| CATEGORIES[tab].2.contains(&category)),
    }
}

fn empty_message(query: &str, tab: usize) -> (&'static str, &'static str) {
    match tab {
        _ if !query.is_empty() => ("No apps found", ""),
        PINNED => ("No pinned apps", "Right-click an app to pin it"),
        _ => ("No apps in this category", ""),
    }
}

pub enum Outcome {
    Idle,
    Redraw,
    Close,
    Launch(usize),
    Pin(usize),
    Reorder(String, usize),
    Session(Action),
    Settings,
}

pub struct Launcher {
    panel: SearchPanel,
    menu: Option<Menu>,
    closing_menu: Option<Menu>,
    apps: Rc<[App]>,
    tabs: Tabs,
    tab: usize,
    footer: Footer,
    focus: Option<usize>,
    query: Option<(String, usize)>,
    matches: Vec<usize>,
    icons: HashMap<usize, Option<PathBuf>>,
}

fn rank(name: &str, terms: &str, query: &str) -> Option<u8> {
    let name = name.to_lowercase();
    if name.starts_with(query) {
        Some(0)
    } else if name
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word.starts_with(query))
    {
        Some(1)
    } else if name.contains(query) {
        Some(2)
    } else {
        terms.contains(query).then_some(3)
    }
}

fn local(input: Input, x: u32, y: u32) -> Input {
    match input {
        Input::At(at_x, at_y) => Input::At(at_x - x as f64, at_y - y as f64),
        other => other,
    }
}

impl Launcher {
    pub fn open(apps: Rc<[App]>, first: LauncherTab, order: &Order, assets: &mut Assets) -> Self {
        let panel = SearchPanel::new("Search apps", TABS);
        let (x, y, width) = panel.footer_span();
        let user = session::user();
        let mut launcher = Self {
            footer: Footer::new(x, y, width, (Icon::User, &user), &BUTTONS),
            focus: None,
            panel,
            tabs: Tabs::new(
                search_panel::PADDING,
                search_panel::TOP,
                TABS,
                &[&tabs()[..=PINNED], &tabs()[PINNED + 1..]],
            ),
            tab: match first {
                LauncherTab::All => ALL,
                LauncherTab::Pinned => PINNED,
            },
            menu: None,
            closing_menu: None,
            apps,
            query: None,
            matches: Vec::new(),
            icons: HashMap::new(),
        };
        launcher.refresh(order, assets);
        launcher
    }

    pub fn over_text(&self) -> bool {
        self.panel.input.hovered()
    }

    pub fn selection(&self) -> Option<&str> {
        self.panel.input.selection()
    }

    pub fn size(&self) -> (u32, u32) {
        self.panel.size()
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.panel.animating(now)
            || self.tabs.animating(now)
            || self.footer.animating(now)
            || self.menu.as_ref().is_some_and(|m| m.animating(now))
            || self
                .closing_menu
                .as_ref()
                .is_some_and(|m| m.appear.animating(now))
    }

    pub fn refresh(&mut self, order: &Order, assets: &mut Assets) {
        let query = self.panel.input.value().trim().to_lowercase();
        if !query.is_empty() {
            self.tab = ALL;
        }
        self.tabs.select(self.tab);
        self.panel.empty = empty_message(&query, self.tab);
        let key = (query, self.tab);
        if self.query.as_ref() != Some(&key) {
            let mut ranked: Vec<_> = self
                .apps
                .iter()
                .enumerate()
                .filter(|(_, app)| in_tab(key.1, app, order))
                .filter_map(|(i, app)| Some((rank(&app.name, &app.terms, &key.0)?, i)))
                .collect();
            ranked.sort_unstable();
            self.matches = ranked.into_iter().map(|(_, i)| i).collect();
            if key.1 == PINNED {
                let apps = &self.apps;
                self.matches
                    .sort_by_key(|&index| order.position(&apps[index].id));
            }
            let searching = !key.0.is_empty();
            self.query = Some(key);
            self.panel.list.reset(self.matches.len(), searching);
        }
        self.panel.list.fill(&mut assets.text, |result, text| {
            let index = self.matches[result];
            let app = &self.apps[index];
            let file = self
                .icons
                .entry(index)
                .or_insert_with(|| app.icon())
                .clone();
            let mut lines = vec![label(&text.truncate(&app.name, NAME))];
            if !app.description.is_empty() {
                let description = text.truncate_at(&app.description, NAME, theme::CAPTION_MUTED);
                lines.push(Element::Caption(description));
            }
            let row = Element::Row(vec![
                Element::Image(file, theme::ICON_L),
                Element::Stack(lines),
            ]);
            (row, order.pinned(&app.id).then_some(Icon::Pin))
        });
    }

    fn app(&self, result: usize) -> Option<&App> {
        self.matches.get(result).map(|&i| &self.apps[i])
    }

    pub fn launch(&self, result: usize) -> Option<String> {
        let app = self.app(result)?;
        app.launch().then(|| app.id.clone())
    }

    pub fn toggle_pin(&mut self, result: usize, order: &mut Order) {
        let Some(app) = self.app(result) else {
            return;
        };
        if order.pinned(&app.id) {
            order.unpin(&app.id);
        } else {
            order.pin(&app.id);
        }
        order.save();
        if self.tab == PINNED {
            self.query = None;
        } else {
            self.panel.list.invalidate();
        }
    }

    fn move_pin(&mut self, from: usize, to: usize, order: &Order) -> Outcome {
        let (Some(&moved), Some(&target)) = (self.matches.get(from), self.matches.get(to)) else {
            return Outcome::Redraw;
        };
        let Some(place) = order.position(&self.apps[target].id) else {
            return Outcome::Redraw;
        };
        let app = self.apps[moved].id.clone();
        self.matches.remove(from);
        self.matches.insert(to, moved);
        Outcome::Reorder(app, place)
    }

    fn open_menu(&mut self, result: usize, x: u32, y: u32, order: &Order, assets: &mut Assets) {
        let Some(app) = self.app(result) else {
            return;
        };
        let pinned = order.pinned(&app.id);
        let movable = pinned && self.tab == PINNED;
        let moves = Moves {
            up: movable && result > 0,
            down: movable && result + 1 < self.matches.len(),
        };
        let mut menu = Menu::app(result, pinned, moves, assets);
        let (width, height) = menu.popup.size();
        let (most_x, most_y) = self.panel.size();
        menu.x = x.min(most_x.saturating_sub(width + theme::SCREEN_GAP));
        menu.y = y.min(most_y.saturating_sub(height + theme::SCREEN_GAP));
        self.show_menu(menu);
    }

    fn open_power_menu(&mut self, mut menu: Menu) {
        let button = self.footer.area(POWER);
        let (width, height) = menu.popup.size();
        menu.x = (button.x + button.width).saturating_sub(width);
        menu.y = button.y.saturating_sub(height + theme::SPACE_XS);
        self.footer.open(Some(POWER));
        self.show_menu(menu);
    }

    fn show_menu(&mut self, menu: Menu) {
        self.menu = Some(menu);
        self.closing_menu = None;
    }

    fn close_menu(&mut self) -> bool {
        let Some(mut menu) = self.menu.take() else {
            return false;
        };
        menu.appear.vanish(Instant::now());
        self.closing_menu = Some(menu);
        self.footer.open(None);
        true
    }

    fn press_power(&mut self, keyed: bool, assets: &mut Assets) {
        let mut menu = Menu::power(session::actions(), assets);
        if keyed {
            menu.popup.key(Key::Next);
        }
        self.open_power_menu(menu);
    }

    fn focus_button(&mut self, button: Option<usize>) {
        self.focus = button;
        self.footer.focus(button);
        self.tabs.focus(None);
    }

    fn cycle(&mut self, back: bool) {
        let tabs = CATEGORIES.len();
        let count = tabs + BUTTONS.len();
        let at = self.focus.map_or(self.tab, |button| tabs + button);
        let step = if back { count - 1 } else { 1 };
        let next = (at + step) % count;
        if next < tabs {
            self.focus_button(None);
            self.show(next);
            self.tabs.focus(Some(next));
        } else {
            self.focus_button(Some(next - tabs));
        }
    }

    fn show(&mut self, tab: usize) {
        self.panel.input.edit(Edit::Clear);
        if tab != self.tab {
            let turn = Turn::new(self.tab, tab, Axis::Down, Instant::now());
            self.panel.turn = Some(turn);
        }
        self.tab = tab;
        self.close_menu();
    }

    fn chosen(&mut self, item: usize, keyed: bool, order: &Order, assets: &mut Assets) -> Outcome {
        let Some(menu) = &self.menu else {
            return Outcome::Idle;
        };
        let choice = menu.target.choice(item);
        let hasty = !keyed && menu.hasty() && matches!(choice, Choice::Run(_));
        if hasty || matches!(choice, Choice::Nothing) {
            return Outcome::Redraw;
        }
        self.close_menu();
        match choice {
            Choice::Nothing | Choice::Cancel => Outcome::Redraw,
            Choice::Launch(result) => Outcome::Launch(result),
            Choice::Pin(result) => Outcome::Pin(result),
            Choice::Move { from, to } => {
                let outcome = self.move_pin(from, to, order);
                self.panel.list.invalidate();
                self.panel.list.select(to);
                outcome
            }
            Choice::Ask(action) => {
                self.open_power_menu(Menu::confirm(action, keyed, assets));
                Outcome::Redraw
            }
            Choice::Run(action) => Outcome::Session(action),
        }
    }

    pub fn pointer(
        &mut self,
        input: Input,
        secondary: bool,
        order: &Order,
        assets: &mut Assets,
    ) -> Outcome {
        let Some(menu) = &mut self.menu else {
            return self.panel_pointer(input, secondary, order, assets);
        };
        let response = menu.popup.handle(local(input, menu.x, menu.y));
        if let Some(item) = response.chosen.filter(|_| !secondary) {
            return self.chosen(item, false, order, assets);
        }
        let covered = menu.covers_pointer();
        let dismissed = !covered && matches!(input, Input::Press);
        if dismissed {
            self.close_menu();
            if !secondary {
                return Outcome::Redraw;
            }
        }
        let behind = if covered { Input::Gone } else { input };
        match self.panel_pointer(behind, secondary && !covered, order, assets) {
            Outcome::Idle if response.redraw || dismissed => Outcome::Redraw,
            outcome => outcome,
        }
    }

    fn panel_pointer(
        &mut self,
        input: Input,
        secondary: bool,
        order: &Order,
        assets: &mut Assets,
    ) -> Outcome {
        if secondary {
            if let (Input::Press, Some((x, y))) = (input, self.panel.list.pointer()) {
                if let Some((result, _)) = self.panel.list.row_at(x, y) {
                    self.refresh(order, assets);
                    self.open_menu(result, x as u32, y as u32, order, assets);
                    return Outcome::Redraw;
                }
            }
            return Outcome::Idle;
        }
        if matches!(input, Input::Press) {
            self.focus_button(None);
        }
        if self.tab == PINNED {
            match self.panel.list.drag(input) {
                Reorder::Idle => {}
                Reorder::Following => return Outcome::Redraw,
                Reorder::Moved(from, to) => return self.move_pin(from, to, order),
            }
        }
        let (footer, button) = self.footer.handle(input);
        if button == Some(SETTINGS) {
            return Outcome::Settings;
        }
        if button == Some(POWER) {
            self.press_power(false, assets);
        }
        let field = self.panel.input.handle(input, &mut assets.text);
        let (rows, chosen) = self.panel.list.handle(input);
        let (tabs, tab) = self.tabs.handle(input);
        if let Some(tab) = tab {
            self.show(tab);
        }
        let rows = rows || tabs || tab.is_some() || footer || button.is_some();
        match chosen {
            Some(result) => Outcome::Launch(result),
            None if field || rows => Outcome::Redraw,
            None => Outcome::Idle,
        }
    }

    pub fn edit(&mut self, edit: Edit, order: &Order, assets: &mut Assets) -> Outcome {
        if let Some(menu) = &mut self.menu {
            let key = match edit {
                Edit::Up | Edit::PreviousTab => Key::Previous,
                Edit::Down | Edit::NextTab => Key::Next,
                Edit::Submit => Key::Activate,
                Edit::Cancel | Edit::Menu => {
                    self.close_menu();
                    return Outcome::Redraw;
                }
                _ => return Outcome::Idle,
            };
            return match menu.popup.key(key).chosen {
                Some(item) => self.chosen(item, true, order, assets),
                None => Outcome::Redraw,
            };
        }
        match edit {
            Edit::NextTab | Edit::PreviousTab => {
                self.cycle(matches!(edit, Edit::PreviousTab));
                return Outcome::Redraw;
            }
            Edit::Submit => {
                if self.focus == Some(SETTINGS) {
                    return Outcome::Settings;
                }
                if self.focus.is_some() {
                    self.press_power(true, assets);
                    return Outcome::Redraw;
                }
            }
            Edit::Cancel if self.panel.input.value().is_empty() => return Outcome::Close,
            Edit::Cancel => {
                self.focus_button(None);
                self.panel.input.edit(Edit::Clear);
                return Outcome::Redraw;
            }
            _ => self.focus_button(None),
        }
        let list = &mut self.panel.list;
        match edit {
            Edit::Up => list.step(-1),
            Edit::Down => list.step(1),
            Edit::PageUp => list.page(-1),
            Edit::PageDown => list.page(1),
            Edit::Submit => return list.selected().map_or(Outcome::Idle, Outcome::Launch),
            Edit::Pin => return list.selected().map_or(Outcome::Idle, Outcome::Pin),
            Edit::Menu => {
                self.refresh(order, assets);
                let list = &self.panel.list;
                if let (Some(result), Some(area)) = (list.selected(), list.selected_area()) {
                    let x = area.x + theme::CONTROL_L;
                    self.open_menu(result, x, area.y + area.height, order, assets);
                }
            }
            _ => self.panel.input.edit(edit),
        }
        Outcome::Redraw
    }

    pub fn compose(&mut self, commit: &str, preedit: String) {
        self.close_menu();
        self.focus_button(None);
        self.panel.input.compose(commit, preedit);
    }

    pub fn scroll(&mut self, amount: f64) -> bool {
        let closed = self.close_menu();
        self.panel.list.scroll(amount) || closed
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        self.panel.paint(canvas, theme, assets, scale, now);
        self.tabs.paint(canvas, theme, assets, scale, now);
        self.footer.paint(canvas, theme, assets, scale, now);
        for menu in self.closing_menu.iter().chain(&self.menu) {
            menu.paint(canvas, theme, assets, scale, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn better_matches_rank_first() {
        assert_eq!(rank("Files", "", "fi"), Some(0));
        assert_eq!(rank("GNOME Files", "", "fi"), Some(1));
        assert_eq!(rank("Profiler", "", "fi"), Some(2));
        assert_eq!(rank("Nautilus", "file manager", "fi"), Some(3));
        assert_eq!(rank("Terminal", "", "fi"), None);
    }
}
