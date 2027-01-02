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
        layout::{action, image, label, parted, Element, THUMBNAIL},
        popup::{Popup, GAP, PADDING},
        state::{Fade, Rect},
        theme,
    },
};

const CARD_WIDTH: u32 = THUMBNAIL.0 + 2 * theme::SPACE_S;
const CARD_HEIGHT: u32 = THUMBNAIL.1 + theme::ICON_APP + theme::SPACE_XS + 2 * theme::SPACE_S;
const NAME: u32 = 120;
const TIP: u32 = 400;
const CLOSE: u32 = theme::CONTROL_S;
const CARD_CLOSE_INSET: u32 = theme::SPACE_S - (CLOSE - theme::ICON_APP) / 2;
const CARD_NAME: u32 = CARD_WIDTH
    - theme::SPACE_S
    - theme::ICON_APP
    - theme::SPACE_S
    - CARD_CLOSE_INSET
    - CLOSE
    - theme::SPACE_XS;
const LISTED_NAME: u32 =
    CARD_WIDTH - theme::ROW_INSET - theme::ICON_APP - theme::SPACE_S - CLOSE - 2 * theme::SPACE_XS;

#[derive(Clone, PartialEq)]
pub enum Kind {
    Menu(String),
    CloseAll(String),
    Name(String),
    Previews(String),
    Overflow,
    Mixer,
    Tooltip(Tool),
    Network,
    Bluetooth,
    Notifications,
    Calendar,
    Clipboard,
    Battery,
}

impl Kind {
    pub fn is_tip(&self) -> bool {
        matches!(self, Kind::Tooltip(_) | Kind::Name(_))
    }
}

pub fn bell_name(quiet: bool) -> &'static str {
    if quiet {
        "Do not disturb"
    } else {
        Tool::Notifications.name()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    Launcher,
    More,
    Network,
    Bluetooth,
    Volume,
    Notifications,
    Minimize,
    Clipboard,
    Battery,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Tool::Launcher => "Launcher",
            Tool::More => "More apps",
            Tool::Network => "Network",
            Tool::Bluetooth => "Bluetooth",
            Tool::Volume => "Volume",
            Tool::Notifications => "Notifications",
            Tool::Minimize => "Show desktop",
            Tool::Clipboard => "Clipboard",
            Tool::Battery => "Battery",
        }
    }
}

#[derive(Clone, Default, PartialEq)]
pub enum Action {
    #[default]
    Nothing,
    ToggleBluetooth,
    ToggleQuiet,
    ReadNote(u32),
    InvokeNote(u32, String),
    DismissNote(u32),
    ClearNotes,
    AskToClear(bool),
    StepMonth(i32),
    StepDuration(i32),
    EnterDuration(usize),
    ToggleCountdown,
    ResetCountdown,
    Readout,
    ToggleStopwatch,
    ResetStopwatch,
    CopyEntry(u32),
    DropEntry(u32),
    ClearHistory,
    AskToClearHistory(bool),
    PairDevice(String),
    ConnectDevice(String),
    DisconnectDevice(String),
    ForgetDevice(String),
    ShowDevices(crate::widgets::bluetooth::Page),
    ConfirmPairing,
    CancelPairing,
    SubmitPin,
    SubmitName,
    ToggleTrust(String),
    NextAdapter,
    SendFile(String, Option<std::path::PathBuf>),
    StopTransfer,
    ToggleWifi,
    Station(Vec<u8>),
    WiredRow,
    Connect(Vec<u8>),
    Submit,
    Disconnect,
    Forget(Vec<u8>),
    Show(crate::widgets::network::Page),
    Launch(String),
    Pin(String, bool),
    AskToClose(String),
    CloseAll(String),
    Cancel,
    MoveApp(String, usize),
    Focus(Window),
    Close(Window),
    Activate(String),
}

fn mark_focused(card: &mut Button, focused: bool) {
    card.state.set_active(focused);
    let mark = if focused { Mark::Focused } else { Mark::None };
    card.set_mark(mark, Instant::now());
}

pub(super) struct Built {
    pub content: Popup,
    pub actions: Vec<Action>,
    pub windows: Vec<windows::Info>,
    pub passive: bool,
}

impl Coral {
    fn title(&mut self, icon: Element, name: &str, limit: u32) -> Element {
        let name = self.assets.text.truncate(name, limit);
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
            return Some(self.tooltip_within(&name, TIP, []));
        }

        let count = windows.len() as u32;
        let wide = count * (CARD_WIDTH + GAP) - GAP + 2 * PADDING;
        let cards = self.captures.available() && wide + 2 * theme::SCREEN_GAP <= width;
        let mut items = Vec::new();
        let mut actions = Vec::new();
        for (i, window) in windows.iter().enumerate() {
            let i = i as u32;
            let limit = if cards { CARD_NAME } else { LISTED_NAME };
            let row = self.title(image(file.clone()), &window.title, limit);
            let (area, content) = if cards {
                let area = Rect {
                    x: PADDING + i * (CARD_WIDTH + GAP),
                    y: PADDING,
                    width: CARD_WIDTH,
                    height: CARD_HEIGHT,
                };
                let nothing = Box::new(Element::Row(Vec::new()));
                let heading = Element::Spread(Box::new(row), nothing, THUMBNAIL.0);
                (
                    area,
                    Element::Column(vec![heading, Element::Thumbnail(None)]),
                )
            } else {
                let area = Rect {
                    x: PADDING,
                    y: PADDING + i * (button::HEIGHT + GAP),
                    width: CARD_WIDTH,
                    height: button::HEIGHT,
                };
                (area, row)
            };
            let (right, top) = if cards {
                (CARD_CLOSE_INSET, CARD_CLOSE_INSET)
            } else {
                (theme::SPACE_XS, (button::HEIGHT - CLOSE) / 2)
            };
            let close = Rect {
                x: area.x + area.width - CLOSE - right,
                y: area.y + top,
                width: CLOSE,
                height: CLOSE,
            };
            let mut card = Button::sized(area, content);
            card.state.subtle = true;
            mark_focused(&mut card, window.focused);
            card.left = !cards;
            items.push(card);
            actions.push(Action::Focus(window.handle.clone()));
            let mut dismiss = Button::sized(close, Element::Badge(Icon::Close));
            dismiss.state.subtle = true;
            dismiss.state.nested = true;
            dismiss.warns = true;
            items.push(dismiss);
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
        let can_launch = info.is_some_and(|i| i.can_launch());
        let windows = self.windows.of(app).len();
        let pinned = self.order.pinned(app);

        let mut rows = Vec::new();
        let mut actions = Vec::new();
        if can_launch {
            rows.push(action(Icon::Plus, "New window"));
            actions.push(Action::Launch(app.into()));
        }
        let mut breaks = vec![rows.len()];
        if let Some((place, count)) = self.bars[index].taskbar.place_in_group(app) {
            if place > 0 {
                rows.push(action(Icon::Back, "Move left"));
                actions.push(Action::MoveApp(app.into(), place - 1));
            }
            if place + 1 < count {
                rows.push(action(Icon::Next, "Move right"));
                actions.push(Action::MoveApp(app.into(), place + 1));
            }
        }
        let pin_at = rows.len();
        breaks.push(pin_at);
        rows.push(if pinned {
            action(Icon::Unpin, "Unpin")
        } else {
            action(Icon::Pin, "Pin")
        });
        actions.push(Action::Pin(app.into(), !pinned));
        if windows > 0 {
            breaks.push(rows.len());
        }
        if windows == 1 {
            rows.push(action(Icon::Close, "Close window"));
            actions.push(Action::CloseAll(app.into()));
        } else if windows > 1 {
            rows.push(action(Icon::Close, "Close all"));
            actions.push(Action::AskToClose(app.into()));
        }
        let mut content = Popup::new(rows, &mut self.assets);
        for item in &mut content.items {
            item.left = true;
        }
        content.items[pin_at].warns = pinned;
        breaks.retain(|&before| before > 0);
        breaks.dedup();
        for before in breaks {
            content.separate(before);
        }
        if windows > 0 {
            if let Some(close) = content.items.last_mut() {
                close.warns = true;
            }
        }
        Some(Built {
            content,
            actions,
            windows: Vec::new(),
            passive: false,
        })
    }

    fn confirm_close(&mut self, app: &str) -> Option<Built> {
        let count = self.windows.of(app).len();
        if count == 0 {
            return None;
        }
        let question = format!("Close {count} windows?");
        let rows = vec![label(&question), label("Close all"), label("Cancel")];
        let mut content = Popup::new(rows, &mut self.assets);
        for item in &mut content.items {
            item.left = true;
        }
        content.items[0].state.disabled = true;
        content.items[0].state.readable = true;
        content.items[1].danger = Fade::at(true);
        Some(Built {
            content,
            actions: vec![
                Action::Nothing,
                Action::CloseAll(app.into()),
                Action::Cancel,
            ],
            windows: Vec::new(),
            passive: false,
        })
    }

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
        tip.left = true;
        let mut content = Popup::placed(vec![tip], (width, height));
        content.set_content(parted(&name), &mut self.assets);
        Built {
            content,
            actions: vec![Action::Nothing],
            windows: Vec::new(),
            passive: true,
        }
    }

    fn live_tooltip(&mut self, content: Element, widest: Element) -> Built {
        let widest = widest.size(&mut self.assets.text).0;
        let now = content.size(&mut self.assets.text).0;
        let width = widest.max(now) + 2 * theme::SPACE_S;
        let height = theme::CONTROL_S;
        let area = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        let mut tip = Button::sized(area, content.clone());
        tip.left = true;
        let mut popup = Popup::placed(vec![tip], (width, height));
        popup.set_content(content, &mut self.assets);
        Built {
            content: popup,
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
            Kind::Notifications => {
                let (content, actions) = self.notification_panel()?;
                Some(Built {
                    content,
                    actions,
                    windows: Vec::new(),
                    passive: false,
                })
            }
            Kind::Battery => {
                let (content, actions) = self.battery_panel()?;
                Some(Built {
                    content,
                    actions,
                    windows: Vec::new(),
                    passive: false,
                })
            }
            Kind::Clipboard => {
                let (content, actions) = self.clipboard_panel();
                Some(Built {
                    content,
                    actions,
                    windows: Vec::new(),
                    passive: false,
                })
            }
            Kind::Calendar => {
                let (content, actions) = self.calendar_panel();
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
                let (content, widest) = self.network_tip()?;
                Some(self.live_tooltip(content, widest))
            }
            Kind::Tooltip(Tool::Bluetooth) => {
                let text = self.bluetooth_tip()?;
                Some(self.tooltip_within(&text, TIP, []))
            }
            Kind::Tooltip(Tool::Battery) => {
                let text = self.battery_tip()?;
                Some(self.tooltip_within(&text, TIP, []))
            }
            Kind::Tooltip(Tool::Volume) => {
                let output = self.volume.as_ref()?.sound.output?;
                use crate::widgets::volume::{text, texts};
                Some(self.tooltip(&text(output), texts()))
            }
            Kind::Tooltip(Tool::Notifications) => {
                let widget = self.notifications.as_ref();
                let name = widget.map_or("Notifications unavailable", |widget| {
                    bell_name(widget.quiet())
                });
                Some(self.tooltip(name, []))
            }
            Kind::Tooltip(tool) => Some(self.tooltip(tool.name(), [])),
            Kind::Previews(app) => self.previews(index, app),
            Kind::Menu(app) => self.menu(index, app),
            Kind::CloseAll(app) => self.confirm_close(app),
            Kind::Name(app) => {
                let info = self.bars[index].taskbar.info(app);
                let name = info.map_or_else(|| app.clone(), |i| i.name.clone());
                Some(self.tooltip_within(&name, TIP, []))
            }
            Kind::Overflow => {
                let apps = self.bars[index].taskbar.hidden().to_vec();
                if apps.is_empty() {
                    return None;
                }
                let rows = apps
                    .iter()
                    .map(|app| {
                        let info = crate::services::apps::info(app);
                        self.title(image(info.icon), &info.name, NAME)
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
            if now.is_empty() || grabbed {
                self.close_popup(qh);
            } else {
                self.open_popup(qh, index, Kind::Previews(app), None);
                self.close_unless_entered(qh);
            }
            return;
        }
        let file = self.bars[index]
            .taskbar
            .info(&app)
            .and_then(|i| i.icon.clone());
        for (i, window) in now.iter().enumerate() {
            let thumbnailed = self
                .popup
                .as_ref()
                .and_then(|open| open.content.items.get(2 * i))
                .is_some_and(|card| matches!(card.content, Element::Column(_)));
            let limit = if thumbnailed { CARD_NAME } else { LISTED_NAME };
            let row = self.title(image(file.clone()), &window.title, limit);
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
