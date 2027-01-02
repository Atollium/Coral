use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use crate::{
    services::{apps, order::Entry},
    ui::{
        button::{Button, Mark, SPACING, TILE},
        layout::{icon, Element},
        motion::{self, Tween},
        state::{Input, Rect},
        theme::{self, Theme},
        Assets,
    },
};

const MIN_TILE: u32 = theme::CONTROL;
const DRAG_START: f64 = 8.0;

struct Item {
    app: String,
    info: apps::Info,
    button: Button,
    x: Tween,
    presence: Tween,
    leaving: bool,
    pinned: bool,
}

struct Drag {
    app: String,
    grab: f64,
    from: f64,
    x: f64,
    moving: bool,
}

#[derive(Default)]
pub struct Taskbar {
    items: Vec<Item>,
    more: Option<Button>,
    hidden: Vec<String>,
    drag: Option<Drag>,
}

#[derive(Default)]
pub struct Response {
    pub redraw: bool,
    pub clicked: Option<String>,
    pub more: bool,
    pub reorder: Option<(String, usize)>,
    pub dropped: bool,
}

fn fit(count: usize, room: u32) -> (usize, u32) {
    let full = (count as u32 * (TILE + SPACING)).saturating_sub(SPACING);
    if full <= room {
        return (count, TILE);
    }
    let slots = ((room + SPACING) / (MIN_TILE + SPACING)) as usize;
    if count > slots {
        return (slots.saturating_sub(1), MIN_TILE);
    }
    (count, MIN_TILE)
}

fn square(x: u32, y: u32, side: u32) -> Rect {
    Rect {
        x,
        y: y + (TILE - side) / 2,
        width: side,
        height: side,
    }
}

fn start(count: usize, width: u32, bar_width: u32, min: u32, max: u32) -> u32 {
    let total = (count as u32 * (width + SPACING)).saturating_sub(SPACING);
    (bar_width.saturating_sub(total) / 2)
        .min(max.saturating_sub(total))
        .max(min)
}

impl Taskbar {
    pub fn update(
        &mut self,
        entries: &[Entry],
        bar_width: u32,
        (min_x, max_x): (u32, u32),
        y: u32,
    ) -> bool {
        if bar_width == 0 {
            return false;
        }
        let now = Instant::now();
        let room = max_x.saturating_sub(min_x);
        let (shown, width) = fit(entries.len(), room);
        let overflow = shown < entries.len();
        let count = shown + usize::from(overflow);
        let mut x = start(count, width, bar_width, min_x, max_x);

        let mut old = std::mem::take(&mut self.items);
        let before = old.iter().filter(|item| !item.leaving).count();
        let mut changed = before != shown;
        for entry in &entries[..shown] {
            let mut item = match old.iter().position(|item| item.app == entry.id) {
                Some(at) => old.remove(at),
                None => {
                    changed = true;
                    let info = apps::info(&entry.id);
                    let mut presence = Tween::new(0.0);
                    presence.go(1.0, motion::SLOW, now);
                    Item {
                        app: entry.id.clone(),
                        button: Button::tile(
                            x,
                            y,
                            Element::Image(info.icon.clone(), theme::ICON_L),
                        ),
                        info,
                        x: Tween::new(x as f32),
                        presence,
                        leaving: false,
                        pinned: entry.pinned,
                    }
                }
            };
            if item.leaving {
                item.leaving = false;
                changed = true;
                item.presence.go(1.0, motion::SLOW, now);
            }
            item.pinned = entry.pinned;
            let mark = match (entry.windows, entry.focused) {
                (0, _) => Mark::None,
                (_, true) => Mark::Focused,
                _ => Mark::Running,
            };
            changed |= item.button.set_mark(mark, now);
            changed |= item.button.set_stacked(entry.windows > 1, now);
            changed |= item.button.state.active() != entry.focused;
            item.button.state.set_active(entry.focused);
            changed |= item.x.target() != x as f32 || item.button.area().width != width;
            item.x.go(x as f32, motion::SLOW, now);
            item.button.place(square(x, y, width));
            x += width + SPACING;
            self.items.push(item);
        }

        let hidden: Vec<String> = entries[shown..].iter().map(|e| e.id.clone()).collect();
        for mut item in old {
            if hidden.contains(&item.app) {
                changed = true;
                continue;
            }
            if !item.leaving {
                item.leaving = true;
                item.presence.go(0.0, motion::SLOW, now);
                item.button.handle(Input::Gone);
            }
            self.items.push(item);
        }

        changed |= self.hidden != hidden;
        self.hidden = hidden;
        if overflow {
            let more = self
                .more
                .get_or_insert_with(|| Button::tile(x, y, icon(crate::ui::icon::Icon::More)));
            changed |= more.area().x != x;
            more.place(square(x, y, width));
        } else {
            self.more = None;
        }
        self.tick(now);
        changed
    }

    pub fn set_loading(&mut self, loading: impl Fn(&str) -> bool) -> bool {
        let now = Instant::now();
        let mut changed = false;
        for item in &mut self.items {
            let waiting = !item.leaving && loading(&item.app);
            changed |= item.button.set_loading(waiting, now);
        }
        changed
    }

    pub fn set_marks_above(&mut self, above: bool) {
        for item in &mut self.items {
            item.button.mark_above = above;
        }
    }

    pub fn tick(&mut self, now: Instant) {
        self.items
            .retain(|item| !item.leaving || item.presence.animating(now));
        for item in &mut self.items {
            let x = match &self.drag {
                Some(drag) if drag.moving && drag.app == item.app => drag.x as f32,
                _ => item.x.value(now),
            };
            item.button.set_x(x.round().max(0.0) as u32);
            item.button.presence = item.presence.value(now);
        }
    }

    fn open(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|item| !item.leaving)
    }

    pub fn dragging(&self) -> bool {
        self.drag.as_ref().is_some_and(|drag| drag.moving)
    }

    pub fn app_at(&self, x: f64, y: f64) -> Option<&str> {
        self.open()
            .find(|item| item.button.area().contains(x, y))
            .map(|item| item.app.as_str())
    }

    pub fn anchor(&self, app: &str) -> Option<Rect> {
        let button = self.open().find(|item| item.app == app);
        button
            .map(|item| &item.button)
            .or(self.more.as_ref())
            .map(Button::area)
    }

    pub fn more_area(&self) -> Option<Rect> {
        self.more.as_ref().map(Button::area)
    }

    pub fn info(&self, app: &str) -> Option<&apps::Info> {
        self.open()
            .find(|item| item.app == app)
            .map(|item| &item.info)
    }

    pub fn hidden(&self) -> &[String] {
        &self.hidden
    }

    pub fn count(&self) -> usize {
        self.open().count() + usize::from(self.more.is_some())
    }

    pub fn index_of(&self, app: &str) -> Option<usize> {
        self.open().position(|item| item.app == app)
    }

    pub fn place_in_group(&self, app: &str) -> Option<(usize, usize)> {
        let pinned = self.open().find(|item| item.app == app)?.pinned;
        let group = || self.open().filter(move |item| item.pinned == pinned);
        let place = group().position(|item| item.app == app)?;
        Some((place, group().count()))
    }

    pub fn app(&self, index: usize) -> Option<&str> {
        self.open().nth(index).map(|item| item.app.as_str())
    }

    pub fn set_more_active(&mut self, active: bool) {
        if let Some(more) = &mut self.more {
            more.state.set_active(active);
        }
    }

    pub fn focus(&mut self, index: Option<usize>) {
        let mut position = 0;
        for item in &mut self.items {
            item.button.state.focused = !item.leaving && Some(position) == index;
            position += usize::from(!item.leaving);
        }
        if let Some(more) = &mut self.more {
            more.state.focused = Some(position) == index;
        }
    }

    fn drag_to(&mut self, pointer: f64) -> Option<(String, usize)> {
        let drag = self.drag.as_mut()?;
        if !drag.moving && (pointer - drag.from).abs() < DRAG_START {
            return None;
        }
        drag.moving = true;
        let open = self.items.iter().filter(|item| !item.leaving);
        let dragged = open.clone().find(|item| item.app == drag.app)?;
        let group = open.filter(|item| item.pinned == dragged.pinned);
        let ends = group.clone().map(|item| item.x.target() as f64);
        let low = ends.clone().fold(f64::MAX, f64::min);
        let high = ends.fold(f64::MIN, f64::max);
        drag.x = (pointer - drag.grab).clamp(low, high);
        let slot = (dragged.button.area().width + SPACING) as f64;
        let index = ((drag.x - low) / slot).round() as usize;
        Some((drag.app.clone(), index))
    }

    pub fn handle(&mut self, input: Input) -> Response {
        let mut response = Response::default();
        match input {
            Input::At(x, _) => {
                response.reorder = self.drag_to(x);
                response.redraw |= self.dragging();
            }
            Input::Release => {
                if let Some(drag) = self.drag.take().filter(|drag| drag.moving) {
                    let now = Instant::now();
                    for item in &mut self.items {
                        item.button.handle(Input::Gone);
                        if item.app == drag.app {
                            let target = item.x.target();
                            item.x = Tween::new(drag.x as f32);
                            item.x.go(target, motion::SLOW, now);
                        }
                    }
                    response.dropped = true;
                    response.redraw = true;
                }
            }
            _ => {}
        }
        let input = match input {
            Input::At(..) if self.dragging() => return response,
            other => other,
        };
        for item in self.items.iter_mut().filter(|item| !item.leaving) {
            let button = item.button.handle(input);
            response.redraw |= button.redraw;
            if button.clicked {
                response.clicked = Some(item.app.clone());
            }
        }
        if let Some(more) = &mut self.more {
            let button = more.handle(input);
            response.redraw |= button.redraw;
            response.more = button.clicked;
        }
        response
    }

    pub fn grab(&mut self, x: f64, y: f64) {
        let drag = self
            .open()
            .find(|item| item.button.area().contains(x, y))
            .map(|item| Drag {
                app: item.app.clone(),
                grab: x - item.button.area().x as f64,
                from: x,
                x: item.button.area().x as f64,
                moving: false,
            });
        self.drag = drag;
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.items.iter().any(|item| {
            item.button.animating(now) || item.x.animating(now) || item.presence.animating(now)
        }) || self.more.as_ref().is_some_and(|more| more.animating(now))
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        let dragged = |item: &&Item| {
            self.drag
                .as_ref()
                .is_some_and(|drag| drag.moving && drag.app == item.app)
        };
        let below = self.items.iter().filter(|item| !dragged(item));
        for item in below.chain(self.items.iter().filter(dragged)) {
            item.button.paint(canvas, theme, assets, scale, now);
        }
        if let Some(more) = &self.more {
            more.paint(canvas, theme, assets, scale, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_are_centered_shrink_and_overflow() {
        assert_eq!(start(1, TILE, 1000, 48, 900), 480);
        assert_eq!(start(2, TILE, 1000, 48, 900), 458);
        assert_eq!(start(30, TILE, 1000, 48, 900), 48);
        assert_eq!(start(10, TILE, 1000, 48, 600), 164);
        assert_eq!(fit(2, 500), (2, TILE));
        assert_eq!(fit(11, 392), (11, MIN_TILE));
        assert_eq!(fit(30, 316), (7, MIN_TILE));
    }

    #[test]
    fn updates_report_visible_changes() {
        let mut taskbar = Taskbar::default();
        let app = |id: &str, focused| Entry {
            id: id.into(),
            pinned: false,
            focused,
            windows: 1,
        };
        let both = [app("a", false), app("b", false)];
        assert!(taskbar.update(&both, 1000, (48, 1000), 4));
        assert!(!taskbar.update(&both, 1000, (48, 1000), 4));
        assert!(taskbar.update(&both, 800, (48, 800), 4));
        assert!(taskbar.update(&[app("a", true), app("b", false)], 800, (48, 800), 4));
        assert!(taskbar.update(&[app("b", false)], 800, (48, 800), 4));
        assert_eq!(taskbar.count(), 1);
    }
}
