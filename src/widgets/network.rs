use std::{mem, time::Instant};

use smithay_client_toolkit::{reexports::client::QueueHandle, shell::wlr_layer::Anchor};

use crate::{
    app::Coral,
    popup::{Action, Kind, Tool},
    services::network::{Control, Internet, Network, Station, Status},
    ui::{
        button,
        button::{Button, Mark},
        icon::Icon,
        layout::{icon, label, Element},
        popup::{Popup, GAP, PADDING, WIDTH},
        state::{Fade, Rect},
        theme,
    },
};

const STRONG_SIGNAL: u8 = 67;
const FAIR_SIGNAL: u8 = 34;
const LISTED: usize = 7;
const ROWS: u32 = LISTED as u32 + 1;
const NAME: u32 = 150;

pub struct Widget {
    control: Control,
    pub status: Status,
}

impl Widget {
    pub fn new(control: Control) -> Self {
        Self {
            control,
            status: Status::default(),
        }
    }
}

fn strength(signal: u8) -> Icon {
    match signal {
        STRONG_SIGNAL.. => Icon::WifiHigh,
        FAIR_SIGNAL.. => Icon::WifiMedium,
        _ => Icon::WifiLow,
    }
}

fn height(rows: u32) -> u32 {
    rows * button::HEIGHT + rows.saturating_sub(1) * GAP + 2 * PADDING
}

fn symbol(network: &Network) -> Option<Icon> {
    Some(match network {
        Network::Unavailable => return None,
        Network::Offline => Icon::WifiOff,
        Network::Connecting => Icon::WifiNone,
        Network::Connected { signal: None, .. } => Icon::Wired,
        Network::Connected {
            signal: Some(signal),
            ..
        } => strength(*signal),
    })
}

pub fn text(network: &Network) -> String {
    match network {
        Network::Unavailable => String::new(),
        Network::Offline => "Not connected".into(),
        Network::Connecting => "Connecting…".into(),
        Network::Connected { name, internet, .. } => match internet {
            Internet::Reachable => name.clone(),
            Internet::SignInNeeded => format!("{name}, sign-in needed"),
            Internet::Unreachable => format!("{name}, no internet"),
        },
    }
}

fn troubled(network: &Network) -> bool {
    matches!(
        network,
        Network::Connected {
            internet: Internet::SignInNeeded | Internet::Unreachable,
            ..
        }
    )
}

impl Coral {
    pub fn show_network(&mut self, index: usize) {
        let slot = &mut self.bars[index].network;
        let connection = self
            .network
            .as_ref()
            .map(|widget| &widget.status.connection);
        let Some((connection, symbol)) =
            connection.and_then(|connection| Some((connection, symbol(connection)?)))
        else {
            *slot = None;
            return;
        };
        let y = (theme::BAR_HEIGHT - button::TILE) / 2;
        let button = slot.get_or_insert_with(|| Button::tile(0, y, icon(symbol)));
        button.content = icon(symbol);
        button.danger.set(troubled(connection), Instant::now());
    }

    pub fn network_changed(&mut self, qh: &QueueHandle<Self>, status: Status) {
        let Some(widget) = &mut self.network else {
            return;
        };
        let renamed = text(&widget.status.connection) != text(&status.connection);
        let marked = widget.status.connection != status.connection;
        widget.status = status;
        if marked {
            for index in 0..self.bars.len() {
                self.show_network(index);
                self.update_taskbar(index);
                self.draw(qh, index);
            }
        }
        if renamed {
            self.refresh_network_tip(qh);
        }
        self.refresh_network_panel(qh);
    }

    fn refresh_network_tip(&mut self, qh: &QueueHandle<Self>) {
        let tip = Kind::Tooltip(Tool::Network);
        let Some(parent) = self
            .popup
            .as_ref()
            .filter(|open| open.kind == tip)
            .map(|open| open.parent.clone())
        else {
            return;
        };
        let shown = self.bars.iter().any(|bar| bar.network.is_some());
        match self.bar_index(&parent) {
            Some(index) if shown => self.open_popup(qh, index, tip, None),
            _ => self.close_popup(qh),
        }
    }

    fn refresh_network_panel(&mut self, qh: &QueueHandle<Self>) {
        if self
            .popup
            .as_ref()
            .is_none_or(|open| open.kind != Kind::Network)
        {
            return;
        }
        let Some((mut content, actions)) = self.network_panel() else {
            self.close_popup(qh);
            return;
        };
        let Some(open) = &mut self.popup else {
            return;
        };
        let old = open.content.items.iter_mut().zip(&open.actions);
        for ((item, action), (old, old_action)) in content.items.iter_mut().zip(&actions).zip(old) {
            if action != old_action {
                continue;
            }
            let disabled = item.state.disabled;
            item.state = mem::take(&mut old.state);
            item.state.disabled = disabled;
            if let (Some(switch), Some(mut kept)) = (item.switch, old.switch) {
                kept.set(switch == Fade::at(true), Instant::now());
                item.switch = Some(kept);
            }
        }
        content.keep_focus(&open.content);
        open.content = content;
        open.actions = actions;
        self.draw_popup(qh);
    }

    pub fn network_panel(&mut self) -> Option<(Popup, Vec<Action>)> {
        let status = self.network.as_ref()?.status.clone();
        if status.connection == Network::Unavailable {
            return None;
        }
        let mut rows = Vec::new();
        match &status.wifi {
            None => rows.push(self.notice(&text(&status.connection))),
            Some(wifi) => {
                let mut row = row(label("Wi-Fi"));
                row.switch = Some(Fade::at(wifi.enabled));
                rows.push((row, Action::ToggleWifi));
                for station in wifi.stations.iter().filter(|_| wifi.enabled).take(LISTED) {
                    rows.push(self.station(station));
                }
                if wifi.enabled && wifi.stations.is_empty() {
                    rows.push(self.notice("Searching…"));
                }
            }
        }
        let count = rows.len() as u32;
        let top = if self.edge == Anchor::TOP {
            0
        } else {
            height(ROWS) - height(count)
        };
        let (mut items, actions): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
        for (i, item) in items.iter_mut().enumerate() {
            item.set_y(top + PADDING + i as u32 * (button::HEIGHT + GAP));
        }
        let mut content = Popup::placed(items, (WIDTH, height(ROWS)));
        content.visible = Some(Rect {
            x: 0,
            y: top,
            width: WIDTH,
            height: height(count),
        });
        Some((content, actions))
    }

    fn notice(&mut self, message: &str) -> (Button, Action) {
        let message = self.assets.text.truncate(message, NAME);
        let mut row = row(label(&message));
        row.state.disabled = true;
        (row, Action::Nothing)
    }

    fn station(&mut self, station: &Station) -> (Button, Action) {
        let name = String::from_utf8_lossy(&station.ssid);
        let name = self.assets.text.truncate(&name, NAME);
        let mut row = row(Element::Row(vec![
            Element::SmallIcon(strength(station.signal)),
            label(&name),
        ]));
        let joinable = station.saved || !station.secured;
        if station.current {
            row.state.set_active(true);
            row.set_mark(Mark::Focused, Instant::now());
        } else if !joinable {
            row.trailing = Some(Icon::Lock);
            row.state.disabled = true;
        }
        let action = if station.current || !joinable {
            Action::Nothing
        } else {
            Action::Connect(station.ssid.clone())
        };
        (row, action)
    }

    pub fn list_networks(&self, open: bool) {
        if let Some(widget) = &self.network {
            widget.control.list(open);
        }
    }

    pub fn connect_network(&self, ssid: Vec<u8>) {
        if let Some(widget) = &self.network {
            widget.control.connect(ssid);
        }
    }

    pub fn toggle_wifi(&self) {
        let Some(widget) = &self.network else {
            return;
        };
        if let Some(wifi) = &widget.status.wifi {
            widget.control.set_wifi(!wifi.enabled);
        }
    }
}

fn row(content: Element) -> Button {
    let area = Rect {
        x: PADDING,
        y: PADDING,
        width: WIDTH - 2 * PADDING,
        height: button::HEIGHT,
    };
    let mut row = Button::sized(area, content);
    row.left = true;
    row.state.subtle = true;
    row
}
