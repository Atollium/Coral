use std::time::Instant;

use resvg::tiny_skia::PixmapMut;
use smithay_client_toolkit::{
    compositor::Region,
    reexports::client::{
        protocol::{wl_shm, wl_surface},
        QueueHandle,
    },
    seat::pointer::BTN_LEFT,
    shell::{
        wlr_layer::{Anchor, Layer, LayerSurface},
        WaylandSurface,
    },
};

use super::{title, LASTS, TITLE};
use crate::{
    app::Coral,
    ui::{
        button::{Button, Drain},
        icon::Icon,
        layout::{label, Element},
        motion::{self, Tween},
        popup::Popup,
        sheet::{INNER, MARGIN, SPLIT, WIDTH},
        state::{Input, Rect},
        text::Text,
        theme,
    },
};

const HEIGHT: u32 = 360;
pub const CHOICES: usize = 3;

#[derive(Clone, PartialEq)]
enum Toasted {
    Open(u32),
    Dismiss(u32),
    Invoke(u32, String),
}

pub struct Toast {
    layer: LayerSurface,
    content: Popup,
    actions: Vec<Toasted>,
    cards: Vec<(u32, Rect)>,
    appear: Tween,
    scale: i32,
    configured: bool,
    frame_pending: bool,
    leaving: bool,
}

type Built = (Popup, Vec<Toasted>, Vec<(u32, Rect)>);

fn under(cards: &[(u32, Rect)], at: Option<(f64, f64)>) -> Option<u32> {
    let (x, y) = at?;
    cards
        .iter()
        .find(|(_, area)| area.contains(x, y))
        .map(|&(id, _)| id)
}

fn wrap(text: &mut Text, body: &str) -> Vec<String> {
    let words: Vec<&str> = body.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let style = theme::CAPTION_MUTED;
    let mut fit = 1;
    while fit < words.len() && text.measure(&words[..=fit].join(" "), style).0 <= TITLE {
        fit += 1;
    }
    let mut lines = vec![text.truncate_at(&words[..fit].join(" "), TITLE, style)];
    if fit < words.len() {
        lines.push(text.truncate_at(&words[fit..].join(" "), TITLE, style));
    }
    lines
}

fn card_area(start: u32, end: u32) -> Rect {
    Rect {
        x: MARGIN,
        y: start,
        width: INNER,
        height: end - start,
    }
}

impl Coral {
    fn toast_content(&mut self) -> Option<Built> {
        let widget = self.notifications.as_ref()?;
        if widget.shown.is_empty() {
            return None;
        }
        let text = &mut self.assets.text;
        let mut items = Vec::new();
        let mut actions = Vec::new();
        let mut dividers = Vec::new();
        let mut cards = Vec::new();
        let mut y = MARGIN;
        for entry in widget.shown.iter().filter_map(|&id| widget.entry(id)) {
            if !items.is_empty() {
                dividers.push(y + SPLIT / 2);
                y += SPLIT;
            }
            let note = &entry.note;
            let start = y;
            let mut lines = vec![label(&text.truncate(title(note), TITLE))];
            lines.extend(wrap(text, &note.body).into_iter().map(Element::Caption));
            let content = Element::Row(vec![
                Element::Image(entry.picture.clone(), theme::ICON_L),
                Element::Stack(lines),
            ]);
            let drains = if note.stays { 0 } else { theme::SPACE_XS };
            let height = content.size(text).1.max(theme::CONTROL) + 2 * theme::SPACE_XS + drains;
            let mut card = Button::sized(
                Rect {
                    x: MARGIN,
                    y,
                    width: INNER,
                    height,
                },
                content,
            );
            card.left = true;
            card.state.subtle = true;
            items.push(card);
            actions.push(Toasted::Open(note.id));
            let mut close = Button::sized(
                Rect {
                    x: MARGIN + INNER - theme::CONTROL_S - theme::SPACE_XS,
                    y: y + theme::SPACE_XS,
                    width: theme::CONTROL_S,
                    height: theme::CONTROL_S,
                },
                Element::Badge(Icon::Close),
            );
            close.state.subtle = true;
            items.push(close);
            actions.push(Toasted::Dismiss(note.id));
            y += height;

            let choices: Vec<_> = note
                .actions
                .iter()
                .filter(|(key, _)| key != "default")
                .take(CHOICES)
                .collect();
            if choices.is_empty() {
                cards.push((note.id, card_area(start, y)));
                continue;
            }
            y += theme::SPACE_XS;
            let count = choices.len() as u32;
            let width = (INNER - (count - 1) * theme::SPACE_XS) / count;
            for (i, (key, name)) in (0..).zip(choices) {
                let name = text.truncate(name, width - 2 * theme::SPACE_S);
                let mut choice = Button::sized(
                    Rect {
                        x: MARGIN + i * (width + theme::SPACE_XS),
                        y,
                        width,
                        height: theme::CONTROL,
                    },
                    label(&name),
                );
                choice.state.subtle = true;
                items.push(choice);
                actions.push(Toasted::Invoke(note.id, key.clone()));
            }
            y += theme::CONTROL;
            cards.push((note.id, card_area(start, y)));
        }
        let used = y + MARGIN;
        let top = if self.edge == Anchor::TOP {
            0
        } else {
            HEIGHT.saturating_sub(used)
        };
        for item in &mut items {
            item.set_y(item.area().y + top);
        }
        for (_, area) in &mut cards {
            area.y += top;
        }
        let mut content = Popup::placed(items, (WIDTH, HEIGHT));
        content.dividers = dividers.iter().map(|y| y + top).collect();
        content.visible = Some(Rect {
            x: 0,
            y: top,
            width: WIDTH,
            height: used,
        });
        Some((content, actions, cards))
    }

    fn new_toast(&self, qh: &QueueHandle<Self>) -> Toast {
        let surface = self.compositor.create_surface(qh);
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Overlay,
            Some("coral-notifications"),
            None,
        );
        layer.set_anchor(self.edge | Anchor::RIGHT);
        layer.set_size(WIDTH, HEIGHT);
        let gap = theme::SCREEN_GAP as i32;
        layer.set_margin(gap, gap, gap, gap);
        layer.commit();
        Toast {
            layer,
            content: Popup::placed(Vec::new(), (WIDTH, HEIGHT)),
            actions: Vec::new(),
            cards: Vec::new(),
            appear: Tween::appear(Instant::now()),
            scale: 1,
            configured: false,
            frame_pending: false,
            leaving: false,
        }
    }

    pub fn update_toast(&mut self, qh: &QueueHandle<Self>) {
        let Some((mut content, actions, cards)) = self.toast_content() else {
            self.retire_toast(qh);
            return;
        };
        let mut toast = match self.toast.take() {
            Some(toast) => toast,
            None => self.new_toast(qh),
        };
        let now = Instant::now();
        let fresh = toast.content.items.is_empty();
        for (item, action) in content.items.iter_mut().zip(&actions) {
            if let Some(at) = toast.actions.iter().position(|old| old == action) {
                let old = &toast.content.items[at];
                item.carry(old, now);
                item.glide_from(old.shown_y(now), motion::SLOW, now);
            } else if !fresh {
                item.arrive(now);
            }
        }
        content.turn_from(&toast.content, 0.0, now);
        let pointer = toast.content.pointer;
        if let Some((x, y)) = pointer {
            content.handle(Input::At(x, y));
        }
        let over = under(&cards, pointer);
        toast.content = content;
        toast.actions = actions;
        toast.cards = cards;
        toast.leaving = false;
        toast.appear.go(1.0, motion::SLOW, now);
        self.toast = Some(toast);
        self.hover_toast(qh, over);
        self.draw_toast(qh);
    }

    fn retire_toast(&mut self, qh: &QueueHandle<Self>) {
        self.hover_toast(qh, None);
        let Some(toast) = &mut self.toast else {
            return;
        };
        if motion::reduced() || !toast.configured {
            self.toast = None;
            return;
        }
        if toast.leaving {
            return;
        }
        toast.leaving = true;
        toast.content.pointer = None;
        toast.appear.vanish(Instant::now());
        let surface = toast.layer.wl_surface().clone();
        self.ignore_pointer(&surface);
        self.draw_toast(qh);
    }

    fn draw_toast(&mut self, qh: &QueueHandle<Self>) {
        let toward = if self.edge == Anchor::TOP { -1.0 } else { 1.0 };
        let Some(toast) = &mut self.toast else {
            return;
        };
        if !toast.configured {
            return;
        }
        let surface = toast.layer.wl_surface();
        if let Some(panel) = toast.content.visible.filter(|_| !toast.leaving) {
            if let Ok(region) = Region::new(&self.compositor) {
                region.add(
                    panel.x as i32,
                    panel.y as i32,
                    panel.width as i32,
                    panel.height as i32,
                );
                surface.set_input_region(Some(region.wl_region()));
            }
        }
        let (width, height) = (WIDTH as i32 * toast.scale, HEIGHT as i32 * toast.scale);
        let Ok((buffer, canvas)) =
            self.pool
                .create_buffer(width, height, width * 4, wl_shm::Format::Argb8888)
        else {
            return;
        };
        canvas.fill(0);
        let now = Instant::now();
        let mut draining = false;
        if let Some(widget) = self.notifications.as_ref().filter(|_| !toast.leaving) {
            for (item, action) in toast.content.items.iter_mut().zip(&toast.actions) {
                let Toasted::Open(id) = action else {
                    continue;
                };
                let countdown = widget.countdowns.get(id).filter(|_| !motion::reduced());
                item.drain = countdown.map(|countdown| Drain {
                    left: countdown.remaining(now).as_secs_f32() / LASTS.as_secs_f32(),
                    held: countdown.held.level(now),
                });
                draining |= countdown.is_some_and(|countdown| {
                    countdown.since.is_some() || countdown.held.animating(now)
                });
            }
        }
        if let Some(mut pixmap) = PixmapMut::from_bytes(canvas, width as u32, height as u32) {
            toast.content.paint(
                &mut pixmap,
                &self.theme,
                &mut self.assets,
                toast.scale as u32,
                now,
                toast.appear.value(now),
                toward,
            );
        }
        let moving = draining || toast.appear.animating(now) || toast.content.animating(now);
        if !toast.frame_pending && moving {
            surface.frame(qh, surface.clone());
            toast.frame_pending = true;
        }
        surface.set_buffer_scale(toast.scale);
        surface.damage_buffer(0, 0, width, height);
        if buffer.attach_to(surface).is_ok() {
            surface.commit();
        }
    }

    pub fn configure_toast(&mut self, qh: &QueueHandle<Self>, layer: &LayerSurface) -> bool {
        let Some(toast) = self.toast.as_mut().filter(|toast| &toast.layer == layer) else {
            return false;
        };
        toast.configured = true;
        self.draw_toast(qh);
        true
    }

    pub fn forget_toast(&mut self, qh: &QueueHandle<Self>, layer: &LayerSurface) {
        if self
            .toast
            .as_ref()
            .is_some_and(|toast| &toast.layer == layer)
        {
            self.toast = None;
            self.hover_toast(qh, None);
        }
    }

    pub fn toast_scale(
        &mut self,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        scale: i32,
    ) -> bool {
        let Some(toast) = self
            .toast
            .as_mut()
            .filter(|toast| toast.layer.wl_surface() == surface)
        else {
            return false;
        };
        toast.scale = scale;
        self.draw_toast(qh);
        true
    }

    pub fn toast_frame(&mut self, qh: &QueueHandle<Self>, surface: &wl_surface::WlSurface) -> bool {
        let Some(toast) = self
            .toast
            .as_mut()
            .filter(|toast| toast.layer.wl_surface() == surface)
        else {
            return false;
        };
        toast.frame_pending = false;
        if toast.leaving && !toast.appear.animating(Instant::now()) {
            self.toast = None;
        } else {
            self.draw_toast(qh);
        }
        true
    }

    pub fn toast_pointer(
        &mut self,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        input: Input,
        button: u32,
        serial: u32,
    ) -> bool {
        let Some(toast) = self
            .toast
            .as_mut()
            .filter(|toast| toast.layer.wl_surface() == surface)
        else {
            return false;
        };
        let clicking = matches!(input, Input::Press | Input::Release);
        if toast.leaving || (clicking && button != BTN_LEFT) {
            return true;
        }
        let response = toast.content.handle(input);
        let chosen = response.chosen.map(|i| toast.actions[i].clone());
        match input {
            Input::At(x, y) => {
                let over = under(&toast.cards, Some((x, y)));
                self.hover_toast(qh, over);
            }
            Input::Gone => self.hover_toast(qh, None),
            Input::Press | Input::Release => {}
        }
        let click = Some((surface.clone(), serial));
        match chosen {
            Some(Toasted::Open(id)) => {
                self.open_note(qh, id, click);
            }
            Some(Toasted::Dismiss(id)) => self.dismiss_note(qh, id),
            Some(Toasted::Invoke(id, action)) => self.invoke_note(qh, id, &action, click),
            None if response.redraw => self.draw_toast(qh),
            None => {}
        }
        true
    }
}
