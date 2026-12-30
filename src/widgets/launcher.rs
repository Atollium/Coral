use std::{collections::HashMap, path::PathBuf, time::Instant};

use resvg::tiny_skia::{Pixmap, PixmapMut, PixmapPaint, Transform};

use crate::{
    services::{
        apps::{self, App},
        order::Order,
    },
    ui::{
        icon::Icon,
        layout::{label, Element},
        popup::{Key, Popup},
        search_panel::SearchPanel,
        state::Input,
        text_input::Edit,
        theme::Theme,
        Assets,
    },
};

const NAME: u32 = 300;

pub enum Outcome {
    Idle,
    Redraw,
    Close,
    Launch(usize),
    Pin(usize),
}

struct Menu {
    popup: Popup,
    x: u32,
    y: u32,
    result: usize,
}

pub struct Launcher {
    panel: SearchPanel,
    empty: Option<Popup>,
    menu: Option<Menu>,
    apps: Vec<App>,
    query: Option<String>,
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

fn pinned(order: &Order, app: &App) -> bool {
    order.pinned(app.pin_id()) || order.pinned(&app.id)
}

fn local(input: Input, x: u32, y: u32) -> Input {
    match input {
        Input::At(at_x, at_y) => Input::At(at_x - x as f64, at_y - y as f64),
        other => other,
    }
}

impl Launcher {
    pub fn open(order: &Order, assets: &mut Assets) -> Self {
        let mut launcher = Self {
            panel: SearchPanel::new(
                "Search apps",
                "Enter to open   ·   Right-click for options   ·   Ctrl+P to pin",
            ),
            empty: None,
            menu: None,
            apps: apps::all(),
            query: None,
            matches: Vec::new(),
            icons: HashMap::new(),
        };
        launcher.refresh(order, assets);
        launcher
    }

    pub fn size(&self) -> (u32, u32) {
        self.panel.size()
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.panel.animating(now) || self.menu.as_ref().is_some_and(|m| m.popup.animating(now))
    }

    pub fn refresh(&mut self, order: &Order, assets: &mut Assets) {
        let query = self.panel.input.value().trim().to_lowercase();
        if self.query.as_ref() != Some(&query) {
            let mut ranked: Vec<_> = self
                .apps
                .iter()
                .enumerate()
                .filter_map(|(i, app)| Some((rank(&app.name, &app.terms, &query)?, i)))
                .collect();
            ranked.sort_unstable();
            self.matches = ranked.into_iter().map(|(_, i)| i).collect();
            self.query = Some(query);
            self.panel.list.reset(self.matches.len());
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
                let description = text.truncate_at(&app.description, NAME, 12);
                lines.push(Element::Caption(description));
            }
            let row = Element::Row(vec![Element::LargeImage(file), Element::Stack(lines)]);
            (row, pinned(order, app).then_some(Icon::Pin))
        });
        self.empty = self.matches.is_empty().then(|| {
            let mut popup = Popup::new(vec![label("No apps found")], assets);
            popup.items[0].state.disabled = true;
            popup
        });
    }

    fn app(&self, result: usize) -> Option<&App> {
        self.matches.get(result).map(|&i| &self.apps[i])
    }

    pub fn launch(&self, result: usize) {
        if let Some(app) = self.app(result) {
            app.launch();
        }
    }

    pub fn toggle_pin(&mut self, result: usize, order: &mut Order) {
        let Some(app) = self.app(result) else {
            return;
        };
        if pinned(order, app) {
            order.unpin(app.pin_id());
            if order.pinned(&app.id) {
                order.unpin(&app.id);
            }
        } else {
            order.pin(app.pin_id());
        }
        order.save();
        self.panel.list.invalidate();
    }

    fn open_menu(&mut self, result: usize, x: u32, y: u32, order: &Order, assets: &mut Assets) {
        let Some(app) = self.app(result) else {
            return;
        };
        let pin = if pinned(order, app) {
            "Unpin from taskbar"
        } else {
            "Pin to taskbar"
        };
        let mut popup = Popup::new(vec![label("Open"), label(pin)], assets);
        for item in &mut popup.items {
            item.left = true;
        }
        let (width, height) = popup.size();
        let (most_x, most_y) = self.panel.size();
        self.menu = Some(Menu {
            popup,
            x: x.min(most_x.saturating_sub(width + 8)),
            y: y.min(most_y.saturating_sub(height + 8)),
            result,
        });
    }

    fn chosen(&mut self, item: usize, result: usize) -> Outcome {
        self.menu = None;
        if item == 0 {
            Outcome::Launch(result)
        } else {
            Outcome::Pin(result)
        }
    }

    pub fn pointer(
        &mut self,
        input: Input,
        secondary: bool,
        order: &Order,
        assets: &mut Assets,
    ) -> Outcome {
        if let Some(menu) = &mut self.menu {
            let response = menu.popup.handle(local(input, menu.x, menu.y));
            let (result, inside) = (menu.result, menu.popup.items.iter());
            let inside = inside.into_iter().any(|item| item.state.hovered());
            if let Some(item) = response.chosen.filter(|_| !secondary) {
                return self.chosen(item, result);
            }
            if matches!(input, Input::Press) && !inside {
                self.menu = None;
                return Outcome::Redraw;
            }
            return if response.redraw {
                Outcome::Redraw
            } else {
                Outcome::Idle
            };
        }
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
        let field = self.panel.input.handle(input);
        let (rows, chosen) = self.panel.list.handle(input);
        match chosen {
            Some(result) => Outcome::Launch(result),
            None if field || rows => Outcome::Redraw,
            None => Outcome::Idle,
        }
    }

    pub fn edit(&mut self, edit: Edit, order: &Order, assets: &mut Assets) -> Outcome {
        if let Some(menu) = &mut self.menu {
            let key = match edit {
                Edit::Up => Key::Previous,
                Edit::Down => Key::Next,
                Edit::Submit => Key::Activate,
                Edit::Cancel | Edit::Menu => {
                    self.menu = None;
                    return Outcome::Redraw;
                }
                _ => return Outcome::Idle,
            };
            let result = menu.result;
            return match menu.popup.key(key).chosen {
                Some(item) => self.chosen(item, result),
                None => Outcome::Redraw,
            };
        }
        let list = &mut self.panel.list;
        match edit {
            Edit::Up => list.step(-1),
            Edit::Down => list.step(1),
            Edit::PageUp => list.page(-1),
            Edit::PageDown => list.page(1),
            Edit::Submit => return list.selected().map_or(Outcome::Idle, Outcome::Launch),
            Edit::Pin => return list.selected().map_or(Outcome::Idle, Outcome::Pin),
            Edit::Cancel => return Outcome::Close,
            Edit::Menu => {
                self.refresh(order, assets);
                let list = &self.panel.list;
                if let (Some(result), Some(area)) = (list.selected(), list.selected_area()) {
                    self.open_menu(result, area.x + 40, area.y + area.height, order, assets);
                }
            }
            _ => self.panel.input.edit(edit),
        }
        Outcome::Redraw
    }

    pub fn compose(&mut self, commit: &str, preedit: String) {
        self.menu = None;
        self.panel.input.compose(commit, preedit);
    }

    pub fn scroll(&mut self, amount: f64) -> bool {
        self.menu = None;
        self.panel.list.scroll(amount)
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
        let empty = self.empty.as_ref().map(|popup| {
            let x = (self.panel.size().0 - popup.size().0) / 2;
            (popup, x, 80)
        });
        let menu = self.menu.as_ref().map(|m| (&m.popup, m.x, m.y));
        for (popup, x, y) in empty.into_iter().chain(menu) {
            let (width, height) = popup.size();
            let Some(mut layer) = Pixmap::new(width * scale, height * scale) else {
                continue;
            };
            popup.paint(&mut layer.as_mut(), theme, assets, scale, now, 1.0, 0.0);
            canvas.draw_pixmap(
                (x * scale) as i32,
                (y * scale) as i32,
                layer.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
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
