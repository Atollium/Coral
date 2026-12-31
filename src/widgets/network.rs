use std::{
    cmp::Ordering,
    time::{Duration, Instant},
};

use smithay_client_toolkit::{
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        client::QueueHandle,
    },
    seat::pointer::BTN_LEFT,
    shell::wlr_layer::Anchor,
};

use crate::{
    app::Coral,
    popup::{Action, Kind, Tool},
    services::network::{self, Control, Failure, Internet, Network, Security, Station, Status},
    ui::{
        button,
        button::Button,
        icon::Icon,
        layout::{icon, label},
        popup::{Key, Popup},
        sheet::{current, Scroll, Sheet, LISTED, NAME},
        state::Fade,
        theme,
    },
};

const STRONG_SIGNAL: u8 = 67;
const FAIR_SIGNAL: u8 = 34;
const SAMPLE: Duration = Duration::from_secs(1);
const WIDEST_RATES: &str = "↓ 999.9 MB/s  ↑ 999.9 MB/s";

#[derive(Clone, Default, PartialEq)]
pub enum Page {
    #[default]
    Networks,
    Wired,
    Station(Vec<u8>),
    /// Asks before forgetting it.
    Forget(Vec<u8>),
    Password(Vec<u8>, Security),
}

impl Page {
    /// How many steps from the list it is.
    fn depth(&self) -> u8 {
        match self {
            Page::Networks => 0,
            Page::Forget(_) => 2,
            _ => 1,
        }
    }
}

pub struct Widget {
    control: Control,
    pub status: Status,
    page: Page,
    /// The page the popup's content was last built for.
    shown: Page,
    /// The interface, when it was read, and its byte counts.
    sample: Option<(String, Instant, u64, u64)>,
    rates: Option<(u64, u64)>,
    watching: bool,
    scroll: Scroll,
}

impl Widget {
    pub fn new(control: Control) -> Self {
        Self {
            control,
            status: Status::default(),
            page: Page::Networks,
            shown: Page::Networks,
            sample: None,
            rates: None,
            watching: false,
            scroll: Scroll::default(),
        }
    }

    fn stations(&self) -> &[Station] {
        let wifi = self.status.wifi.as_ref();
        wifi.map_or(&[], |wifi| &wifi.stations)
    }

    fn station(&self, ssid: &[u8]) -> Option<&Station> {
        self.stations().iter().find(|station| station.ssid == ssid)
    }

    /// Leaves a page whose subject is gone.
    fn settle(&mut self) {
        let wired = matches!(
            self.status.connection,
            Network::Connected { signal: None, .. }
        );
        let keep = match &self.page {
            Page::Networks => true,
            Page::Wired => wired,
            Page::Station(ssid) => self.station(ssid).is_some(),
            Page::Forget(ssid) => self.station(ssid).is_some_and(|station| station.saved),
            // A scan can miss it for a moment, and what is typed stays.
            Page::Password(..) => self.status.wifi.as_ref().is_some_and(|wifi| wifi.enabled),
        };
        if !keep {
            self.page = Page::Networks;
        }
        let count = self.stations().len();
        self.scroll.clamp(count);
    }

    fn measure(&mut self, interface: &str) {
        let now = Instant::now();
        let Some((received, sent)) = network::traffic(interface) else {
            self.sample = None;
            self.rates = None;
            return;
        };
        let before = self.sample.as_ref().filter(|sample| sample.0 == interface);
        self.rates = before.map(|&(_, then, old_received, old_sent)| {
            let seconds = now.duration_since(then).as_secs_f64().max(0.001);
            let rate = |new: u64, old: u64| (new.saturating_sub(old) as f64 / seconds) as u64;
            (rate(received, old_received), rate(sent, old_sent))
        });
        self.sample = Some((interface.into(), now, received, sent));
    }

    /// Download and upload speed, once two samples of `interface` exist.
    fn speeds(&self, interface: &str) -> (String, String) {
        let sampled = self.sample.as_ref().filter(|sample| sample.0 == interface);
        sampled.and(self.rates).map_or_else(
            || ("…".into(), "…".into()),
            |(received, sent)| (rate(received), rate(sent)),
        )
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

fn reach(internet: Internet) -> &'static str {
    match internet {
        Internet::Reachable => "Connected",
        Internet::SignInNeeded => "Sign-in needed",
        Internet::Unreachable => "No internet",
    }
}

fn failure(status: &Status, ssid: &[u8]) -> Option<&'static str> {
    let (_, why) = status
        .failed
        .as_ref()
        .filter(|(failed, _)| failed == ssid)?;
    Some(match why {
        Failure::Password => "Wrong password",
        Failure::Other => "Could not connect",
    })
}

fn joining(status: &Status, ssid: &[u8]) -> bool {
    status.joining.as_deref() == Some(ssid)
}

fn summary(station: &Station, status: &Status) -> Option<&'static str> {
    if joining(status, &station.ssid) {
        Some("Connecting…")
    } else if let Some(failed) = failure(status, &station.ssid) {
        Some(failed)
    } else if station.current {
        // The internet check is about the primary connection.
        Some(match status.connection {
            Network::Connected {
                signal: Some(_),
                internet,
                ..
            } => reach(internet),
            _ => "Connected",
        })
    } else if station.saved {
        Some("Saved")
    } else if joinable(station) {
        Some("Open")
    } else {
        None
    }
}

/// Enterprise networks can only be used once saved elsewhere.
fn usable(station: &Station) -> bool {
    station.current || station.saved || station.security != Security::Enterprise
}

/// The shortest password worth sending.
fn shortest(security: Security) -> usize {
    match security {
        Security::Wpa | Security::Wpa2 => 8,
        _ => 1,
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
        // What is missing to full strength shows dimly behind it.
        let weak = matches!(
            connection,
            Network::Connected { signal: Some(signal), .. } if *signal < STRONG_SIGNAL
        );
        button.ghost = weak.then_some(Icon::WifiHigh);
        button.danger.set(troubled(connection), Instant::now());
    }

    pub fn network_changed(&mut self, qh: &QueueHandle<Self>, status: Status) {
        let Some(widget) = &mut self.network else {
            return;
        };
        let renamed = text(&widget.status.connection) != text(&status.connection);
        let marked = widget.status.connection != status.connection;
        widget.status = status;
        // The password worked.
        if let Page::Password(ssid, _) = &widget.page {
            let settled = widget.status.joining.is_none() && widget.status.failed.is_none();
            if settled && widget.station(ssid).is_some_and(|station| station.current) {
                widget.page = Page::Networks;
            }
        }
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

    pub fn refresh_network_panel(&mut self, qh: &QueueHandle<Self>) {
        if self
            .popup
            .as_ref()
            .is_none_or(|open| open.kind != Kind::Network)
        {
            return;
        }
        let before = self.network.as_ref().map(|widget| widget.shown.depth());
        let Some((content, actions)) = self.network_panel() else {
            self.close_popup(qh);
            return;
        };
        let after = self.network.as_ref().map(|widget| widget.shown.depth());
        // Deeper pages come from the right, and going back from the left.
        let side = match after.cmp(&before) {
            Ordering::Greater => 1.0,
            Ordering::Less => -1.0,
            Ordering::Equal => 0.0,
        };
        self.replace_panel(qh, content, actions, side);
        // Details of a connected network show its speeds.
        self.watch_traffic(qh);
    }

    pub fn network_panel(&mut self) -> Option<(Popup, Vec<Action>)> {
        let typed = self.field_value(&Kind::Network).map_or(0, str::len);
        let widget = self.network.as_mut()?;
        widget.settle();
        let (status, page) = (widget.status.clone(), widget.page.clone());
        widget.shown = page.clone();
        let scroll = widget.scroll.first;
        if status.connection == Network::Unavailable {
            return None;
        }
        let station = match &page {
            Page::Station(ssid) | Page::Forget(ssid) | Page::Password(ssid, _) => {
                widget.station(ssid).cloned()
            }
            Page::Networks | Page::Wired => None,
        };
        let mut sheet = Sheet::new();
        match &page {
            Page::Networks => self.networks(&mut sheet, &status, scroll),
            Page::Wired => self.details(&mut sheet, &status, None),
            Page::Station(_) => self.details(&mut sheet, &status, station.as_ref()),
            Page::Forget(ssid) => self.confirm_forget(&mut sheet, ssid),
            Page::Password(ssid, security) => {
                self.password_page(&mut sheet, &status, ssid, typed >= shortest(*security));
            }
        }
        let (content, actions) = sheet.finish(self.edge == Anchor::TOP);
        Some((content, actions))
    }

    fn networks(&mut self, sheet: &mut Sheet<Action>, status: &Status, scroll: usize) {
        if let Some(wifi) = &status.wifi {
            let row = sheet.push(label("Wi-Fi"), theme::CONTROL, Action::ToggleWifi);
            row.switch = Some(Fade::at(wifi.enabled));
            row.state.disabled = wifi.blocked;
        }
        let wired = match &status.connection {
            Network::Connected {
                name,
                signal: None,
                internet,
            } => Some((name, *internet)),
            _ => None,
        };
        let below = |wifi: &network::Wifi| wired.is_some() || wifi.enabled || wifi.blocked;
        if status.wifi.as_ref().is_some_and(below) {
            sheet.divide();
        }
        if let Some((name, internet)) = wired {
            let name = self.assets.text.truncate(name, NAME);
            let row = sheet.entry(Icon::Wired, name, Some(reach(internet)), Action::WiredRow);
            current(row);
            row.trailing = Some(Icon::Next);
        }
        let Some(wifi) = &status.wifi else {
            if sheet.is_empty() {
                self.notice(sheet, &text(&status.connection), theme::CONTROL);
            }
            return;
        };
        if wifi.blocked {
            self.notice(sheet, "Turned off by a hardware switch", theme::CONTROL);
        }
        if !wifi.enabled {
            return;
        }
        for station in wifi.stations.iter().skip(scroll).take(LISTED) {
            self.station(sheet, status, station);
        }
        if wifi.stations.is_empty() {
            self.notice(sheet, "Searching…", theme::CONTROL);
        }
    }

    fn station(&mut self, sheet: &mut Sheet<Action>, status: &Status, station: &Station) {
        let name = String::from_utf8_lossy(&station.ssid);
        let name = self.assets.text.truncate(&name, NAME);
        let action = Action::Station(station.ssid.clone());
        let detail = summary(station, status);
        let row = sheet.entry(strength(station.signal), name, detail, action);
        row.ghost = (station.signal < STRONG_SIGNAL).then_some(Icon::WifiHigh);
        if station.current {
            current(row);
        }
        if !joinable(station) && !station.current {
            row.trailing = Some(Icon::Lock);
            row.state.disabled = !usable(station);
        } else if station.current || station.saved {
            row.trailing = Some(Icon::Next);
        }
    }

    fn heading(&mut self, sheet: &mut Sheet<Action>, name: &str, to: Page) {
        sheet.heading(&mut self.assets.text, name, Action::Show(to));
    }

    fn details(&mut self, sheet: &mut Sheet<Action>, status: &Status, station: Option<&Station>) {
        let name = match station {
            Some(station) => String::from_utf8_lossy(&station.ssid).into_owned(),
            None => text(&status.connection),
        };
        self.heading(sheet, &name, Page::Networks);

        let mut facts = Vec::new();
        if let Some(station) = station {
            facts.push(("Signal", format!("{}%", station.signal)));
            facts.push(("Security", security(station.security).into()));
        }
        let link = match station {
            Some(station) if station.current => {
                status.wifi.as_ref().and_then(|wifi| wifi.link.as_ref())
            }
            Some(_) => None,
            None => status.link.as_ref(),
        };
        if let Some(link) = link {
            if let Some(address) = &link.address {
                facts.push(("IP address", address.clone()));
            }
            if let Some(router) = &link.router {
                facts.push(("Router", router.clone()));
            }
        }
        if let (Some(link), Some(widget)) = (link, &self.network) {
            let (received, sent) = widget.speeds(&link.interface);
            facts.push(("Download", received));
            facts.push(("Upload", sent));
        }
        for (key, value) in facts {
            self.notice(sheet, &format!("{key}: {value}"), theme::CONTROL_S);
        }

        let Some(station) = station else {
            return;
        };
        if let Some(failed) = failure(status, &station.ssid) {
            self.notice(sheet, failed, theme::CONTROL_S);
        }
        sheet.divide();
        if station.current {
            sheet.action(Icon::Disconnect, "Disconnect", Action::Disconnect);
        } else if joinable(station) {
            let busy = joining(status, &station.ssid);
            let text = if busy { "Connecting…" } else { "Connect" };
            let action = Action::Connect(station.ssid.clone());
            sheet.action(Icon::Connect, text, action).state.disabled = busy;
        }
        if station.saved {
            let action = Action::Show(Page::Forget(station.ssid.clone()));
            sheet.action(Icon::Forget, "Forget", action).danger = Fade::at(true);
        }
    }

    fn confirm_forget(&mut self, sheet: &mut Sheet<Action>, ssid: &[u8]) {
        let name = String::from_utf8_lossy(ssid);
        self.heading(sheet, &name, Page::Station(ssid.to_vec()));
        let warning = "Its saved settings will be removed.";
        self.notice(sheet, warning, theme::CONTROL);
        let action = Action::Forget(ssid.to_vec());
        sheet.action(Icon::Forget, "Forget network", action).danger = Fade::at(true);
    }

    fn password_page(
        &mut self,
        sheet: &mut Sheet<Action>,
        status: &Status,
        ssid: &[u8],
        enough: bool,
    ) {
        let name = String::from_utf8_lossy(ssid);
        self.heading(sheet, &name, Page::Networks);
        sheet.field("Password", Icon::Lock, true);
        if let Some(failed) = failure(status, ssid) {
            self.notice(sheet, failed, theme::CONTROL_S);
        }
        let busy = joining(status, ssid);
        let text = if busy { "Connecting…" } else { "Connect" };
        let button = sheet.action(Icon::Connect, text, Action::Submit);
        button.state.disabled = busy || !enough;
    }

    fn notice(&mut self, sheet: &mut Sheet<Action>, message: &str, height: u32) {
        sheet.notice(&mut self.assets.text, message, height);
    }

    pub fn show_network_page(&mut self, qh: &QueueHandle<Self>, page: Page) {
        if let Some(widget) = &mut self.network {
            if matches!(page, Page::Password(..)) {
                self.keyboard.reset_compose();
            }
            widget.page = page;
        }
        self.refresh_network_panel(qh);
    }

    pub fn network_back(&mut self, qh: &QueueHandle<Self>) -> bool {
        let open = self
            .popup
            .as_ref()
            .is_some_and(|open| open.kind == Kind::Network);
        let back = self.network.as_ref().and_then(|widget| match &widget.page {
            Page::Networks => None,
            Page::Forget(ssid) => Some(Page::Station(ssid.clone())),
            _ => Some(Page::Networks),
        });
        let Some(page) = back.filter(|_| open) else {
            return false;
        };
        self.show_network_page(qh, page);
        true
    }

    /// A connected or saved network shows its details. An open one connects,
    /// and a secured one asks for its password.
    pub fn choose_station(&mut self, qh: &QueueHandle<Self>, ssid: &[u8], button: u32) {
        let Some(widget) = &self.network else {
            return;
        };
        let station = widget.station(ssid);
        let Some(station) = station.filter(|_| button == BTN_LEFT) else {
            return;
        };
        let page = if station.current || station.saved {
            Page::Station(ssid.to_vec())
        } else if joinable(station) {
            if !joining(&widget.status, ssid) {
                widget.control.connect(ssid.to_vec(), None);
            }
            return;
        } else if station.security != Security::Enterprise {
            Page::Password(ssid.to_vec(), station.security)
        } else {
            return;
        };
        self.show_network_page(qh, page);
    }

    pub fn submit_password(&mut self) {
        let password = self.field_value(&Kind::Network);
        let (Some(widget), Some(password)) = (&self.network, password) else {
            return;
        };
        let Page::Password(ssid, security) = &widget.page else {
            return;
        };
        if password.len() >= shortest(*security) && !joining(&widget.status, ssid) {
            widget.control.connect(ssid.clone(), Some(password.into()));
        }
    }

    pub fn scroll_networks(&mut self, qh: &QueueHandle<Self>, amount: f64) {
        let Some(widget) = &mut self.network else {
            return;
        };
        if widget.page != Page::Networks {
            return;
        }
        let count = widget.stations().len();
        if widget.scroll.wheel(amount, count) {
            self.refresh_network_panel(qh);
        }
    }

    /// Scrolls before the keyboard would step out of view.
    pub fn scroll_for_key(&mut self, qh: &QueueHandle<Self>, key: Key) {
        let (Some(open), Some(widget)) = (&self.popup, &mut self.network) else {
            return;
        };
        if open.kind != Kind::Network || widget.page != Page::Networks {
            return;
        }
        let Some(focus) = open.content.focus() else {
            return;
        };
        let items = &open.content.items;
        let first = items.iter().zip(&open.actions).position(|(item, action)| {
            matches!(action, Action::Station(_)) && !item.state.disabled
        });
        let last = items.iter().rposition(|item| !item.state.disabled);
        let ends = (Some(focus) == first, Some(focus) == last);
        let stations = widget.status.wifi.as_ref();
        let stations = stations.map_or(&[][..], |wifi| &wifi.stations);
        let usable = |at: usize| usable(&stations[at]);
        if widget.scroll.key(key, ends, stations.len(), usable) {
            self.refresh_network_panel(qh);
        }
    }

    pub fn network_tip(&self) -> Option<(String, String)> {
        let widget = self.network.as_ref()?;
        let name = text(&widget.status.connection);
        let widest = format!("{name}\n{WIDEST_RATES}");
        let Some(link) = &widget.status.link else {
            return Some((name, widest));
        };
        let (received, sent) = widget.speeds(&link.interface);
        Some((format!("{name}\n↓ {received}  ↑ {sent}"), widest))
    }

    /// The interface whose speeds are on screen.
    fn watched(&self) -> Option<String> {
        let open = self.popup.as_ref()?;
        let widget = self.network.as_ref()?;
        let status = &widget.status;
        let link = match (&open.kind, &widget.page) {
            (Kind::Tooltip(Tool::Network), _) | (Kind::Network, Page::Wired) => {
                status.link.as_ref()
            }
            (Kind::Network, Page::Station(ssid)) if widget.station(ssid)?.current => {
                status.wifi.as_ref()?.link.as_ref()
            }
            _ => None,
        };
        Some(link?.interface.clone())
    }

    pub fn watch_traffic(&mut self, qh: &QueueHandle<Self>) {
        let watched = self.watched();
        let (Some(interface), Some(widget)) = (watched, &mut self.network) else {
            return;
        };
        if widget.watching {
            return;
        }
        widget.watching = true;
        widget.sample = None;
        widget.rates = None;
        widget.measure(&interface);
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
        let watched = self.watched();
        let Some(widget) = &mut self.network else {
            return false;
        };
        let Some(interface) = watched else {
            widget.watching = false;
            widget.rates = None;
            return false;
        };
        widget.measure(&interface);
        if let Some((text, _)) = self.network_tip() {
            match &mut self.popup {
                Some(open) if open.kind == Kind::Tooltip(Tool::Network) => {
                    open.content.set_text(&text, &mut self.assets);
                    self.draw_popup(qh);
                }
                _ => self.refresh_network_panel(qh),
            }
        }
        true
    }

    pub fn list_networks(&mut self, open: bool) {
        if let Some(widget) = &mut self.network {
            widget.page = Page::Networks;
            widget.scroll = Scroll::default();
            widget.control.list(open);
        }
    }

    pub fn connect_network(&self, ssid: Vec<u8>) {
        if let Some(widget) = &self.network {
            widget.control.connect(ssid, None);
        }
    }

    pub fn forget_network(&mut self, qh: &QueueHandle<Self>, ssid: Vec<u8>) {
        if let Some(widget) = &self.network {
            widget.control.forget(ssid);
        }
        self.show_network_page(qh, Page::Networks);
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
        if let Some(wifi) = widget.status.wifi.as_ref().filter(|wifi| !wifi.blocked) {
            widget.control.set_wifi(!wifi.enabled);
        }
    }
}
