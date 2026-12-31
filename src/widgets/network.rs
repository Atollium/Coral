use std::{
    mem,
    time::{Duration, Instant},
};

use smithay_client_toolkit::{
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        client::QueueHandle,
    },
    shell::wlr_layer::Anchor,
};

use crate::{
    app::Coral,
    popup::{Action, Kind, Tool},
    services::network::{self, Control, Internet, Network, Security, Station, Status},
    ui::{
        button,
        button::{Button, Mark},
        icon::Icon,
        layout::{icon, label, Element},
        popup::{Popup, PADDING},
        state::{Fade, Rect},
        theme,
    },
    widgets::volume::mixer::{AIR, BODY, INSET, MARGIN, ROW, SPLIT, TITLE, WIDTH},
};

const STRONG_SIGNAL: u8 = 67;
const FAIR_SIGNAL: u8 = 34;
const LISTED: usize = 5;
const INNER: u32 = WIDTH - 2 * MARGIN;
const HEIGHT: u32 = 2 * PADDING + theme::CONTROL + SPLIT + ROW * (LISTED as u32 + 1);
const NAME: u32 = WIDTH - MARGIN - BODY - 2 * INSET - TITLE - theme::SPACE_S;
const DETAIL: u32 = INNER - 2 * INSET;
const SAMPLE: Duration = Duration::from_secs(1);
const WIDEST_RATES: &str = "↓ 999.9 MB/s  ↑ 999.9 MB/s";

#[derive(Clone, Default, PartialEq)]
pub enum Page {
    #[default]
    Networks,
    Wired,
    Station(Vec<u8>),
}

pub struct Widget {
    control: Control,
    pub status: Status,
    page: Page,
    sample: Option<(Instant, u64, u64)>,
    rates: Option<(u64, u64)>,
    watching: bool,
}

impl Widget {
    pub fn new(control: Control) -> Self {
        Self {
            control,
            status: Status::default(),
            page: Page::Networks,
            sample: None,
            rates: None,
            watching: false,
        }
    }

    fn measure(&mut self) {
        let now = Instant::now();
        let counted = self
            .status
            .link
            .as_ref()
            .and_then(|link| network::traffic(&link.interface));
        let Some((received, sent)) = counted else {
            self.sample = None;
            self.rates = None;
            return;
        };
        self.rates = self.sample.map(|(then, old_received, old_sent)| {
            let seconds = now.duration_since(then).as_secs_f64().max(0.001);
            let rate = |new: u64, old: u64| (new.saturating_sub(old) as f64 / seconds) as u64;
            (rate(received, old_received), rate(sent, old_sent))
        });
        self.sample = Some((now, received, sent));
    }
}

fn rate(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B/s"),
        1_000..1_000_000 => format!("{} kB/s", bytes / 1_000),
        _ => format!("{:.1} MB/s", bytes as f64 / 1_000_000.0),
    }
}

fn security(kind: Security) -> &'static str {
    match kind {
        Security::Open => "Open",
        Security::Wep => "WEP",
        Security::Wpa => "WPA",
        Security::Wpa2 => "WPA2",
        Security::Wpa3 => "WPA3",
        Security::Enterprise => "Enterprise",
    }
}

fn joinable(station: &Station) -> bool {
    station.saved || station.security == Security::Open
}

fn summary(station: &Station) -> Option<&'static str> {
    if station.current {
        Some("Connected")
    } else if station.saved {
        Some("Saved")
    } else if joinable(station) {
        Some("Open")
    } else {
        None
    }
}

struct Sheet {
    items: Vec<Button>,
    actions: Vec<Action>,
    bottom: u32,
}

impl Sheet {
    fn new() -> Self {
        Self {
            items: Vec::new(),
            actions: Vec::new(),
            bottom: PADDING,
        }
    }

    fn push(&mut self, content: Element, height: u32, action: Action) -> &mut Button {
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
        self.items.push(row);
        self.actions.push(action);
        let last = self.items.len() - 1;
        &mut self.items[last]
    }

    fn entry(
        &mut self,
        symbol: Icon,
        name: String,
        detail: Option<&str>,
        action: Action,
    ) -> &mut Button {
        let mut lines = vec![label(&name)];
        lines.extend(detail.map(|detail| Element::Caption(detail.into())));
        let content = Element::Row(vec![Element::Leading(symbol), Element::Stack(lines)]);
        let row = self.push(content, ROW, action);
        row.inset = 0;
        row
    }

    fn more(&mut self, page: Page) {
        let Some(row) = self.items.last().map(Button::area) else {
            return;
        };
        let area = Rect {
            x: WIDTH - MARGIN - TITLE,
            y: row.y + AIR + theme::SPACE_XXS,
            width: TITLE,
            height: TITLE,
        };
        let mut dots = Button::sized(area, Element::SmallIcon(Icon::More));
        dots.state.subtle = true;
        self.items.push(dots);
        self.actions.push(Action::Show(page));
    }
}

fn strength(signal: u8) -> Icon {
    match signal {
        STRONG_SIGNAL.. => Icon::WifiHigh,
        FAIR_SIGNAL.. => Icon::WifiMedium,
        _ => Icon::WifiLow,
    }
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
        let widget = self.network.as_ref()?;
        let (status, page) = (widget.status.clone(), widget.page.clone());
        if status.connection == Network::Unavailable {
            return None;
        }
        let station = match &page {
            Page::Station(ssid) => status
                .wifi
                .iter()
                .flat_map(|wifi| &wifi.stations)
                .find(|station| &station.ssid == ssid),
            _ => None,
        };
        let mut sheet = Sheet::new();
        match (&page, station) {
            (Page::Wired, _) => self.details(&mut sheet, &status, None),
            (_, Some(station)) => self.details(&mut sheet, &status, Some(station)),
            _ => self.networks(&mut sheet, &status),
        }
        let used = sheet.bottom + PADDING;
        let top = if self.edge == Anchor::TOP {
            0
        } else {
            HEIGHT.saturating_sub(used)
        };
        for item in &mut sheet.items {
            item.set_y(item.area().y + top);
        }
        let mut content = Popup::placed(sheet.items, (WIDTH, HEIGHT));
        content.visible = Some(Rect {
            x: 0,
            y: top,
            width: WIDTH,
            height: used,
        });
        Some((content, sheet.actions))
    }

    fn networks(&mut self, sheet: &mut Sheet, status: &Status) {
        if let Some(wifi) = &status.wifi {
            let row = sheet.push(label("Wi-Fi"), theme::CONTROL, Action::ToggleWifi);
            row.switch = Some(Fade::at(wifi.enabled));
            sheet.bottom += SPLIT;
        }
        if let Network::Connected {
            name, signal: None, ..
        } = &status.connection
        {
            let name = self.assets.text.truncate(name, NAME);
            let action = Action::Show(Page::Wired);
            let row = sheet.entry(Icon::Wired, name, Some("Connected"), action);
            row.state.set_active(true);
            row.set_mark(Mark::Focused, Instant::now());
            sheet.more(Page::Wired);
        }
        let Some(wifi) = &status.wifi else {
            if sheet.items.is_empty() {
                self.notice(sheet, &text(&status.connection), theme::CONTROL);
            }
            return;
        };
        if !wifi.enabled {
            return;
        }
        for station in wifi.stations.iter().take(LISTED) {
            self.station(sheet, station);
        }
        if wifi.stations.is_empty() {
            self.notice(sheet, "Searching…", theme::CONTROL);
        }
    }

    fn station(&mut self, sheet: &mut Sheet, station: &Station) {
        let name = String::from_utf8_lossy(&station.ssid);
        let name = self.assets.text.truncate(&name, NAME);
        let page = Page::Station(station.ssid.clone());
        let action = if station.current {
            Action::Show(page.clone())
        } else if joinable(station) {
            Action::Connect(station.ssid.clone())
        } else {
            Action::Nothing
        };
        let row = sheet.entry(strength(station.signal), name, summary(station), action);
        if station.current {
            row.state.set_active(true);
            row.set_mark(Mark::Focused, Instant::now());
        }
        if !joinable(station) && !station.current {
            row.trailing = Some(Icon::Lock);
            row.state.disabled = true;
        } else if station.current || station.saved {
            sheet.more(page);
        }
    }

    fn details(&mut self, sheet: &mut Sheet, status: &Status, station: Option<&Station>) {
        let name = match station {
            Some(station) => String::from_utf8_lossy(&station.ssid).into_owned(),
            None => text(&status.connection),
        };
        let name = self.assets.text.truncate(&name, NAME);
        let title = Element::Row(vec![Element::SmallIcon(Icon::Back), label(&name)]);
        sheet.push(title, theme::CONTROL, Action::Show(Page::Networks));

        let mut facts = Vec::new();
        if let Some(station) = station {
            facts.push(("Signal", format!("{}%", station.signal)));
            facts.push(("Security", security(station.security).into()));
        }
        let current = station.is_none_or(|station| station.current);
        if let Some(link) = status.link.as_ref().filter(|_| current) {
            if let Some(address) = &link.address {
                facts.push(("IP address", address.clone()));
            }
            if let Some(router) = &link.router {
                facts.push(("Router", router.clone()));
            }
        }
        for (key, value) in facts {
            let fact = self
                .assets
                .text
                .truncate(&format!("{key}: {value}"), DETAIL);
            self.notice(sheet, &fact, theme::CONTROL_S);
        }

        let Some(station) = station else {
            return;
        };
        if station.current {
            sheet.push(label("Disconnect"), theme::CONTROL, Action::Disconnect);
        } else if joinable(station) {
            let action = Action::Connect(station.ssid.clone());
            sheet.push(label("Connect"), theme::CONTROL, action);
        }
    }

    fn notice(&mut self, sheet: &mut Sheet, message: &str, height: u32) {
        let message = self.assets.text.truncate(message, DETAIL);
        let row = sheet.push(label(&message), height, Action::Nothing);
        row.state.disabled = true;
    }

    pub fn show_network_page(&mut self, qh: &QueueHandle<Self>, page: Page) {
        if let Some(widget) = &mut self.network {
            widget.page = page;
        }
        self.refresh_network_panel(qh);
    }

    pub fn network_back(&mut self, qh: &QueueHandle<Self>) -> bool {
        let open = self
            .popup
            .as_ref()
            .is_some_and(|open| open.kind == Kind::Network);
        let deeper = self
            .network
            .as_ref()
            .is_some_and(|widget| widget.page != Page::Networks);
        if open && deeper {
            self.show_network_page(qh, Page::Networks);
        }
        open && deeper
    }

    pub fn network_tip(&self) -> Option<(String, String)> {
        let widget = self.network.as_ref()?;
        let name = text(&widget.status.connection);
        let widest = format!("{name}   {WIDEST_RATES}");
        if widget.status.link.is_none() {
            return Some((name, widest));
        }
        let (received, sent) = widget.rates.map_or_else(
            || ("…".into(), "…".into()),
            |(received, sent)| (rate(received), rate(sent)),
        );
        Some((format!("{name}   ↓ {received}  ↑ {sent}"), widest))
    }

    pub fn watch_traffic(&mut self, qh: &QueueHandle<Self>) {
        let Some(widget) = &mut self.network else {
            return;
        };
        if widget.watching {
            return;
        }
        widget.watching = true;
        widget.sample = None;
        widget.rates = None;
        widget.measure();
        let qh = qh.clone();
        let timer = Timer::from_duration(SAMPLE);
        let added = self.handle.insert_source(timer, move |_, _, coral| {
            if coral.show_traffic(&qh) {
                TimeoutAction::ToDuration(SAMPLE)
            } else {
                TimeoutAction::Drop
            }
        });
        if added.is_err() {
            if let Some(widget) = &mut self.network {
                widget.watching = false;
            }
        }
    }

    fn show_traffic(&mut self, qh: &QueueHandle<Self>) -> bool {
        let tip = Kind::Tooltip(Tool::Network);
        let open = self.popup.as_ref().is_some_and(|open| open.kind == tip);
        let Some(widget) = &mut self.network else {
            return false;
        };
        if !open {
            widget.watching = false;
            widget.rates = None;
            return false;
        }
        widget.measure();
        let Some((text, _)) = self.network_tip() else {
            return true;
        };
        if let Some(open) = &mut self.popup {
            open.content.set_text(&text, &mut self.assets);
        }
        self.draw_popup(qh);
        true
    }

    pub fn list_networks(&mut self, open: bool) {
        if let Some(widget) = &mut self.network {
            widget.page = Page::Networks;
            widget.control.list(open);
        }
    }

    pub fn connect_network(&self, ssid: Vec<u8>) {
        if let Some(widget) = &self.network {
            widget.control.connect(ssid);
        }
    }

    pub fn disconnect_network(&self) {
        if let Some(widget) = &self.network {
            widget.control.disconnect();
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
