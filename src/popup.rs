//! The popup surface: what goes in each kind, opening, drawing and closing.

use std::{rc::Rc, time::Instant};

use resvg::tiny_skia::{Pixmap, PixmapMut};
use smithay_client_toolkit::{
    compositor::Region,
    delegate_xdg_popup,
    globals::GlobalData,
    reexports::{
        client::{
            delegate_dispatch,
            protocol::{wl_shm, wl_surface},
            Connection, Dispatch, Proxy, QueueHandle,
        },
        protocols::xdg::{
            decoration::zv1::client::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1,
            shell::client::{
                xdg_positioner::{Anchor as Corner, ConstraintAdjustment, Gravity},
                xdg_wm_base::XdgWmBase,
            },
        },
    },
    shell::{
        wlr_layer::Anchor,
        xdg::{
            popup::{self, PopupConfigure, PopupHandler},
            XdgPositioner, XdgShell,
        },
        WaylandSurface,
    },
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1 as Window;

use crate::{
    app::Coral,
    services::windows,
    ui::{
        button::{self, Button, Mark},
        icon::Icon,
        layout::{icon, image, label, Element},
        motion::{self, Tween},
        popup::{Popup, GAP, PADDING},
        state::Rect,
        theme,
    },
};

/// Space between the bar and the popup.
const OFFSET: i32 = 8;
const CARD_WIDTH: u32 = 216;
const CARD_HEIGHT: u32 = 156;
/// Room for an app's or window's name beside its icon.
const NAME: u32 = 128;
const CLOSE: u32 = theme::CONTROL_S;

#[derive(Clone, PartialEq)]
pub enum Kind {
    /// The right-click menu of an app.
    Menu(String),
    /// The windows of an app, shown on hover.
    Previews(String),
    Overflow,
    /// The name of an icon-only button.
    Tooltip(Tool),
}

/// The buttons on the bar that show only an icon and are not apps.
#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    Launcher,
    Minimize,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Tool::Launcher => "Apps",
            Tool::Minimize => "Minimize all",
        }
    }
}

/// What choosing an item does.
#[derive(Clone, PartialEq)]
pub enum Action {
    Nothing,
    Launch(String),
    /// Pins the app, or unpins it.
    Pin(String, bool),
    CloseAll(String),
    Focus(Window),
    Close(Window),
    /// An app from the overflow popup.
    Activate(String),
}

/// The one popup that can be open.
pub struct OpenPopup {
    pub surface: popup::Popup,
    /// The bar it belongs to.
    pub parent: wl_surface::WlSurface,
    pub content: Popup,
    /// One for each item of `content`.
    pub actions: Vec<Action>,
    pub kind: Kind,
    /// It takes the keyboard and closes on a click elsewhere.
    pub grabbed: bool,
    /// The windows a preview popup was built from.
    windows: Vec<windows::Info>,
    appear: Tween,
    scale: i32,
    configured: bool,
    pub frame_pending: bool,
}

/// The line keeps the focused window visible in the light theme too.
fn mark_focused(card: &mut Button, focused: bool) {
    card.state.set_active(focused);
    let mark = if focused { Mark::Focused } else { Mark::None };
    card.set_mark(mark, Instant::now());
}

struct Built {
    content: Popup,
    actions: Vec<Action>,
    windows: Vec<windows::Info>,
}

impl Coral {
    /// Icon and name, cut to fit.
    fn title(&mut self, icon: Element, name: &str) -> Element {
        let name = self.assets.text.truncate(name, NAME);
        Element::Row(vec![icon, label(&name)])
    }

    fn previews(&mut self, index: usize, app: &str) -> Option<Built> {
        let bar = &self.bars[index];
        let info = bar.taskbar.info(app);
        let name = info.map_or_else(|| app.to_string(), |i| i.name.clone());
        let file = info.and_then(|i| i.icon.clone());
        let width = bar.width;
        let windows = self.windows.of(app);

        if windows.is_empty() {
            // A closed pinned app shows only its name.
            let mut content = Popup::new(vec![self.title(image(file), &name)], &mut self.assets);
            content.items[0].state.disabled = true;
            return Some(Built {
                content,
                actions: vec![Action::Nothing],
                windows,
            });
        }

        let count = windows.len() as u32;
        let wide = count * (CARD_WIDTH + GAP) - GAP + 2 * PADDING;
        // Without capture, or with too many windows for the screen, rows of titles.
        let cards = self.captures.available() && wide + 16 <= width;
        let mut items = Vec::new();
        let mut actions = Vec::new();
        for (i, window) in windows.iter().enumerate() {
            let i = i as u32;
            let row = self.title(image(file.clone()), &window.title);
            let (area, content) = if cards {
                let area = Rect {
                    x: PADDING + i * (CARD_WIDTH + GAP),
                    y: PADDING,
                    width: CARD_WIDTH,
                    height: CARD_HEIGHT,
                };
                (area, Element::Column(vec![row, Element::Thumbnail(None)]))
            } else {
                let area = Rect {
                    x: PADDING,
                    y: PADDING + i * (button::HEIGHT + GAP),
                    width: CARD_WIDTH,
                    height: button::HEIGHT,
                };
                (area, row)
            };
            let close = Rect {
                x: area.x + area.width - CLOSE - theme::SPACE_XS,
                y: area.y
                    + if cards {
                        theme::SPACE_XS
                    } else {
                        (button::HEIGHT - CLOSE) / 2
                    },
                width: CLOSE,
                height: CLOSE,
            };
            let mut card = Button::sized(area, content);
            card.state.subtle = true;
            mark_focused(&mut card, window.focused);
            card.left = !cards;
            items.push(card);
            actions.push(Action::Focus(window.handle.clone()));
            items.push(Button::sized(close, icon(Icon::Close)));
            actions.push(Action::Close(window.handle.clone()));
        }
        let size = if cards {
            (wide, CARD_HEIGHT + 2 * PADDING)
        } else {
            let height = count * (button::HEIGHT + GAP) - GAP;
            (CARD_WIDTH + 2 * PADDING, height + 2 * PADDING)
        };
        Some(Built {
            content: Popup::placed(items, size),
            actions,
            windows,
        })
    }

    fn menu(&mut self, index: usize, app: &str) -> Option<Built> {
        let info = self.bars[index].taskbar.info(app);
        let name = info.map_or_else(|| app.to_string(), |i| i.name.clone());
        let file = info.and_then(|i| i.icon.clone());
        let can_launch = info.is_some_and(|i| i.can_launch());
        let windows = self.windows.of(app).len();
        let pinned = self.order.pinned(app);

        let mut rows = vec![self.title(image(file), &name)];
        let mut actions = vec![if can_launch {
            Action::Launch(app.into())
        } else {
            Action::Nothing
        }];
        rows.push(label(if pinned { "Unpin" } else { "Pin" }));
        actions.push(Action::Pin(app.into(), !pinned));
        if windows > 0 {
            rows.push(label(if windows == 1 {
                "Close window"
            } else {
                "Close all"
            }));
            actions.push(Action::CloseAll(app.into()));
        }
        let mut content = Popup::new(rows, &mut self.assets);
        for item in &mut content.items {
            item.left = true;
        }
        content.items[0].state.disabled = !can_launch;
        Some(Built {
            content,
            actions,
            windows: Vec::new(),
        })
    }

    fn tooltip(&mut self, tool: Tool) -> Built {
        let name = tool.name();
        let width = self.assets.text.measure(name, theme::TEXT).0 + 2 * theme::SPACE_S;
        let area = Rect {
            x: 0,
            y: 0,
            width,
            height: CLOSE,
        };
        Built {
            content: Popup::placed(vec![Button::sized(area, label(name))], (width, CLOSE)),
            actions: vec![Action::Nothing],
            windows: Vec::new(),
        }
    }

    fn build(&mut self, index: usize, kind: &Kind) -> Option<Built> {
        match kind {
            Kind::Tooltip(tool) => Some(self.tooltip(*tool)),
            Kind::Previews(app) => self.previews(index, app),
            Kind::Menu(app) => self.menu(index, app),
            Kind::Overflow => {
                let apps = self.bars[index].taskbar.hidden().to_vec();
                if apps.is_empty() {
                    return None;
                }
                let rows = apps
                    .iter()
                    .map(|app| {
                        let info = crate::services::apps::info(app);
                        self.title(image(info.icon), &info.name)
                    })
                    .collect();
                let mut content = Popup::new(rows, &mut self.assets);
                for item in &mut content.items {
                    item.left = true;
                }
                Some(Built {
                    content,
                    actions: apps.into_iter().map(Action::Activate).collect(),
                    windows: Vec::new(),
                })
            }
        }
    }

    /// Opens a popup above (or below) its button. With the serial of a press,
    /// it also takes the keyboard and closes on a click elsewhere.
    pub fn open_popup(
        &mut self,
        qh: &QueueHandle<Self>,
        index: usize,
        kind: Kind,
        serial: Option<u32>,
    ) {
        self.close_launcher(qh);
        self.close_popup(qh);
        let Some(built) = self.build(index, &kind) else {
            return;
        };
        let bar = &self.bars[index];
        let area = match &kind {
            Kind::Menu(app) | Kind::Previews(app) => bar.taskbar.anchor(app),
            Kind::Overflow => bar.taskbar.more_area(),
            Kind::Tooltip(tool) => bar.tool_area(*tool),
        };
        let Some(area) = area else {
            return;
        };

        let Ok(positioner) = XdgPositioner::new(&self.xdg) else {
            return;
        };
        let (width, height) = built.content.size();
        positioner.set_size(width as i32, height as i32);
        positioner.set_anchor_rect(
            area.x as i32,
            0,
            area.width as i32,
            theme::BAR_HEIGHT as i32,
        );
        let top = self.edge == Anchor::TOP;
        let (corner, gravity) = if top {
            (Corner::Bottom, Gravity::Bottom)
        } else {
            (Corner::Top, Gravity::Top)
        };
        positioner.set_anchor(corner);
        positioner.set_gravity(gravity);
        positioner.set_offset(0, if top { OFFSET } else { -OFFSET });
        positioner.set_constraint_adjustment(ConstraintAdjustment::SlideX);

        let surface = self.compositor.create_surface(qh);
        let Ok(surface) = popup::Popup::from_surface(None, &positioner, qh, surface, &self.xdg)
        else {
            return;
        };
        bar.layer.get_popup(surface.xdg_popup());
        // A tooltip is only read, so it never takes the pointer.
        if let Kind::Tooltip(_) = kind {
            if let Ok(nothing) = Region::new(&self.compositor) {
                surface
                    .wl_surface()
                    .set_input_region(Some(nothing.wl_region()));
            }
        }
        let grab = serial.zip(self.seat.as_ref());
        if let Some((serial, seat)) = grab {
            surface.xdg_popup().grab(seat, serial);
        }
        surface.wl_surface().commit();

        let mut appear = Tween::new(0.0);
        appear.go(1.0, motion::SLOW, Instant::now());
        let open = OpenPopup {
            surface,
            parent: bar.layer.wl_surface().clone(),
            content: built.content,
            actions: built.actions,
            grabbed: grab.is_some(),
            kind,
            windows: built.windows,
            appear,
            scale: bar.scale,
            configured: false,
            frame_pending: false,
        };
        self.start_captures(qh, &open);
        self.popup = Some(open);
        // The bar holds the keyboard only while it is needed.
        self.update_keyboard(index);
        self.draw(qh, index);
    }

    fn start_captures(&mut self, qh: &QueueHandle<Self>, open: &OpenPopup) {
        let has_thumbnails = open
            .content
            .items
            .iter()
            .any(|item| matches!(item.content, Element::Column(_)));
        if !has_thumbnails {
            return;
        }
        for (i, window) in open.windows.iter().enumerate() {
            // Windows that look alike are told apart by their order.
            let nth = open.windows[..i]
                .iter()
                .filter(|w| w.app_id == window.app_id && w.title == window.title)
                .count();
            self.captures.start(
                window.handle.clone(),
                &window.app_id,
                &window.title,
                nth,
                qh,
            );
        }
    }

    /// A new frame of a window arrived.
    pub fn set_preview(&mut self, qh: &QueueHandle<Self>, window: &Window, image: Rc<Pixmap>) {
        let Some(open) = &mut self.popup else {
            return;
        };
        let card = open
            .actions
            .iter()
            .position(|a| matches!(a, Action::Focus(w) if w == window));
        if let Some(Element::Column(parts)) = card.map(|i| &mut open.content.items[i].content) {
            if let Some(slot) = parts.last_mut() {
                *slot = Element::Thumbnail(Some(image));
                self.draw_popup(qh);
            }
        }
    }

    /// Keeps a preview popup up to date with its app's windows.
    pub fn refresh_popup(&mut self, qh: &QueueHandle<Self>) {
        let Some(open) = &self.popup else {
            return;
        };
        let Kind::Previews(app) = &open.kind else {
            return;
        };
        let app = app.clone();
        let now = self.windows.of(&app);
        if now == open.windows {
            return;
        }
        let same = now
            .iter()
            .map(|w| &w.handle)
            .eq(open.windows.iter().map(|w| &w.handle));
        let grabbed = open.grabbed;
        let parent = open.parent.clone();
        let Some(index) = self.bar_index(&parent) else {
            return;
        };
        if !same {
            // Windows opened or closed, so the size changes too.
            if now.is_empty() || grabbed {
                self.close_popup(qh);
            } else {
                self.open_popup(qh, index, Kind::Previews(app), None);
                self.close_unless_entered(qh);
            }
            return;
        }
        // Titles or focus changed. Update in place and keep the pictures.
        let file = self.bars[index]
            .taskbar
            .info(&app)
            .and_then(|i| i.icon.clone());
        for (i, window) in now.iter().enumerate() {
            let row = self.title(image(file.clone()), &window.title);
            let Some(card) = self
                .popup
                .as_mut()
                .and_then(|open| open.content.items.get_mut(2 * i))
            else {
                continue;
            };
            mark_focused(card, window.focused);
            match &mut card.content {
                Element::Column(parts) => parts[0] = row,
                content => *content = row,
            }
        }
        if let Some(open) = &mut self.popup {
            open.windows = now;
        }
        self.draw_popup(qh);
    }

    pub fn close_popup(&mut self, qh: &QueueHandle<Self>) {
        // Dropping it destroys the surface.
        let Some(open) = self.popup.take() else {
            return;
        };
        self.captures.clear();
        let Some(index) = self.bar_index(&open.parent) else {
            return;
        };
        self.update_keyboard(index);
        self.draw(qh, index);
    }

    pub fn draw_popup(&mut self, qh: &QueueHandle<Self>) {
        let Some(open) = &mut self.popup else {
            return;
        };
        if !open.configured {
            return;
        }
        let (width, height) = open.content.size();
        let (width, height) = (width as i32 * open.scale, height as i32 * open.scale);
        let (buffer, canvas) = self
            .pool
            .create_buffer(width, height, width * 4, wl_shm::Format::Argb8888)
            .expect("failed to create buffer");
        // Buffers are reused, and the corners stay transparent.
        canvas.fill(0);
        let now = Instant::now();
        if let Some(mut pixmap) = PixmapMut::from_bytes(canvas, width as u32, height as u32) {
            open.content.paint(
                &mut pixmap,
                &self.theme,
                &mut self.assets,
                open.scale as u32,
                now,
                open.appear.value(now),
                // It comes out of the bar.
                if self.edge == Anchor::TOP { -1.0 } else { 1.0 },
            );
        }

        let surface = open.surface.wl_surface();
        if !open.frame_pending && (open.appear.animating(now) || open.content.animating(now)) {
            surface.frame(qh, surface.clone());
            open.frame_pending = true;
        }
        surface.set_buffer_scale(open.scale);
        surface.damage_buffer(0, 0, width, height);
        buffer.attach_to(surface).expect("failed to attach buffer");
        surface.commit();
    }
}

impl PopupHandler for Coral {
    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        surface: &popup::Popup,
        _: PopupConfigure,
    ) {
        if let Some(open) = self.popup.as_mut().filter(|open| &open.surface == surface) {
            open.configured = true;
            self.draw_popup(qh);
        }
    }

    fn done(&mut self, _: &Connection, qh: &QueueHandle<Self>, surface: &popup::Popup) {
        if self
            .popup
            .as_ref()
            .is_some_and(|open| &open.surface == surface)
        {
            self.close_popup(qh);
        }
    }
}

// Not `delegate_xdg_shell!`, which also expects Coral to have windows.
delegate_dispatch!(Coral: [XdgWmBase: GlobalData] => XdgShell);

/// `XdgShell` also binds the decoration manager, which sends no events.
impl Dispatch<ZxdgDecorationManagerV1, GlobalData> for Coral {
    fn event(
        _: &mut Self,
        _: &ZxdgDecorationManagerV1,
        _: <ZxdgDecorationManagerV1 as Proxy>::Event,
        _: &GlobalData,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_xdg_popup!(Coral);
