//! What goes in each kind of popup, and keeping it up to date.

use std::{rc::Rc, time::Instant};

use resvg::tiny_skia::Pixmap;
use smithay_client_toolkit::reexports::client::QueueHandle;
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1 as Window;

use crate::{
    app::Coral,
    popup::OpenPopup,
    services::windows,
    ui::{
        button::{self, Button, Mark},
        icon::Icon,
        layout::{icon, image, label, parted, Element},
        popup::{Popup, GAP, PADDING},
        state::Rect,
        theme,
    },
};

const CARD_WIDTH: u32 = 216;
const CARD_HEIGHT: u32 = 156;
/// Room for an app's or window's name beside its icon.
const NAME: u32 = 128;
const TIP: u32 = 400;
const CLOSE: u32 = theme::CONTROL_S;

#[derive(Clone, PartialEq)]
pub enum Kind {
    /// The right-click menu of an app.
    Menu(String),
    /// The windows of an app, shown on hover.
    Previews(String),
    Overflow,
    /// The volume of the output and of each app.
    Mixer,
    /// The name of an icon-only button.
    Tooltip(Tool),
    Network,
    Bluetooth,
}

/// The buttons on the bar that show only an icon and are not apps.
#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    Launcher,
    /// Opens the apps that do not fit.
    More,
    Network,
    Bluetooth,
    Volume,
    Minimize,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Tool::Launcher => "Launcher",
            Tool::More => "More apps",
            Tool::Network => "Network",
            Tool::Bluetooth => "Bluetooth",
            Tool::Volume => "Volume",
            Tool::Minimize => "Minimize all",
        }
    }
}

/// What choosing an item does.
#[derive(Clone, Default, PartialEq)]
pub enum Action {
    #[default]
    Nothing,
    ToggleBluetooth,
    PairDevice(String),
    ConnectDevice(String),
    DisconnectDevice(String),
    ForgetDevice(String),
    ShowDevices(crate::widgets::bluetooth::Page),
    /// The shown code matches.
    ConfirmPairing,
    CancelPairing,
    SubmitPin,
    SubmitName,
    ToggleTrust(String),
    NextAdapter,
    SendFile(String, Option<std::path::PathBuf>),
    StopTransfer,
    ToggleWifi,
    /// A network's row. What a click does depends on its state.
    Station(Vec<u8>),
    WiredRow,
    Connect(Vec<u8>),
    /// Sends the typed password.
    Submit,
    Disconnect,
    Forget(Vec<u8>),
    Show(crate::widgets::network::Page),
    Launch(String),
    /// Pins the app, or unpins it.
    Pin(String, bool),
    CloseAll(String),
    Focus(Window),
    Close(Window),
    /// An app from the overflow popup.
    Activate(String),
}

/// The line keeps the focused window visible in the light theme too.
fn mark_focused(card: &mut Button, focused: bool) {
    card.state.set_active(focused);
    let mark = if focused { Mark::Focused } else { Mark::None };
    card.set_mark(mark, Instant::now());
}

pub(super) struct Built {
    pub content: Popup,
    pub actions: Vec<Action>,
    pub windows: Vec<windows::Info>,
    /// Only read, so it never takes the pointer.
    pub passive: bool,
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

        // A closed pinned app shows only its name.
        if windows.is_empty() {
            return Some(self.tooltip(&name, []));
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
            passive: false,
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
            passive: false,
        })
    }

    /// Every tooltip is as wide as its text. One whose text changes while it
    /// is open lists what it can turn into, which makes its surface wide
    /// enough for the panel to glide between them.
    fn tooltip(&mut self, name: &str, can_become: impl IntoIterator<Item = String>) -> Built {
        self.tooltip_within(name, NAME, can_become)
    }

    fn tooltip_within(
        &mut self,
        name: &str,
        limit: u32,
        can_become: impl IntoIterator<Item = String>,
    ) -> Built {
        let name = self.assets.text.truncate(name, limit);
        let mut widest = parted(&name).size(&mut self.assets.text).0;
        for text in can_become {
            widest = widest.max(parted(&text).size(&mut self.assets.text).0);
        }
        let width = widest + 2 * theme::SPACE_S;
        let height = theme::CONTROL_S;
        let area = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        let mut tip = Button::sized(area, parted(&name));
        // It starts where the panel does.
        tip.left = true;
        let mut content = Popup::placed(vec![tip], (width, height));
        content.set_text(&name, &mut self.assets);
        Built {
            content,
            actions: vec![Action::Nothing],
            windows: Vec::new(),
            passive: true,
        }
    }

    pub(super) fn build(&mut self, index: usize, kind: &Kind) -> Option<Built> {
        match kind {
            Kind::Network => {
                let (content, actions) = self.network_panel()?;
                Some(Built {
                    content,
                    actions,
                    windows: Vec::new(),
                    passive: false,
                })
            }
            Kind::Bluetooth => {
                let (content, actions) = self.bluetooth_panel()?;
                Some(Built {
                    content,
                    actions,
                    windows: Vec::new(),
                    passive: false,
                })
            }
            Kind::Mixer => Some(Built {
                content: Popup::placed(Vec::new(), crate::widgets::volume::mixer::SIZE),
                actions: Vec::new(),
                windows: Vec::new(),
                passive: false,
            }),
            Kind::Tooltip(Tool::Network) => {
                let (text, widest) = self.network_tip()?;
                Some(self.tooltip_within(&text, TIP, [widest]))
            }
            Kind::Tooltip(Tool::Bluetooth) => {
                let text = self.bluetooth_tip()?;
                Some(self.tooltip_within(&text, TIP, []))
            }
            Kind::Tooltip(Tool::Volume) => {
                let output = self.volume.as_ref()?.sound.output?;
                use crate::widgets::volume::{text, texts};
                Some(self.tooltip(&text(output), texts()))
            }
            Kind::Tooltip(tool) => Some(self.tooltip(tool.name(), [])),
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
                    passive: false,
                })
            }
        }
    }

    pub(super) fn start_captures(&mut self, qh: &QueueHandle<Self>, open: &OpenPopup) {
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
}
