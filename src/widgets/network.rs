use std::{
    cmp::Ordering,
    collections::VecDeque,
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
        button::Button,
        graph,
        icon::Icon,
        layout::{icon, label, parted_alert, parted_caption, Element},
        popup::{Key, Popup},
        sheet::{current, Scroll, Sheet, LISTED, NAME},
        state::Fade,
        theme,
    },
};

const STRONG_SIGNAL: u8 = 67;
const FAIR_SIGNAL: u8 = 34;
const SAMPLE: Duration = graph::PERIOD;
const WIDEST_RATE: &str = "999.9 MB/s";
const UNKNOWN_RATE: &str = "Unknown";
const TIP_NAME: u32 = 128;
const QUIET_RATE: u64 = 10_000;
const FULL_SIGNAL: u64 = 100;

#[derive(Clone, Copy)]
struct Sample {
    signal: u8,
    received: u64,
    sent: u64,
}

#[derive(Clone, Default, PartialEq)]
pub enum Page {
    #[default]
    Networks,
    Wired,
    Station(Vec<u8>),
    Forget(Vec<u8>),
    Password(Vec<u8>, Security),
}

impl Page {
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
    shown: Page,
    sample: Option<(String, Instant, u64, u64)>,
    rates: Option<(u64, u64)>,
    unreadable: bool,
    history: VecDeque<Sample>,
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
            unreadable: false,
            history: VecDeque::new(),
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
            Page::Password(..) => self.status.wifi.as_ref().is_some_and(|wifi| wifi.enabled),
        };
        if !keep {
            self.page = Page::Networks;
        }
        let count = self.stations().len();
        self.scroll.clamp(count);
    }

    fn discard_readings(&mut self) {
        self.sample = None;
        self.rates = None;
        self.history.clear();
    }

    fn measure(&mut self, interface: &str) {
        let now = Instant::now();
        let traffic = network::traffic(interface);
        self.unreadable = traffic.is_none();
        let Some((received, sent)) = traffic else {
            self.sample = None;
            self.rates = None;
            self.history.clear();
            return;
        };
        let before = self.sample.as_ref().filter(|sample| sample.0 == interface);
        self.rates = before.map(|&(_, then, old_received, old_sent)| {
            let seconds = now.duration_since(then).as_secs_f64().max(0.001);
            let rate = |new: u64, old: u64| (new.saturating_sub(old) as f64 / seconds) as u64;
            (rate(received, old_received), rate(sent, old_sent))
        });
        self.sample = Some((interface.into(), now, received, sent));
        self.remember();
    }

    fn signal(&self) -> Option<u8> {
        let current = self.stations().iter().find(|station| station.current);
        current.map(|station| station.signal)
    }

    fn remember(&mut self) {
        let Some((received, sent)) = self.rates else {
            return;
        };
        if self.history.len() > graph::SAMPLES {
            self.history.pop_front();
        }
        self.history.push_back(Sample {
            signal: self.signal().unwrap_or(0),
            received,
            sent,
        });
    }

    fn trace(&self, reading: fn(&Sample) -> u64, least_ceiling: u64) -> graph::Trace {
        let values: Vec<u64> = self.history.iter().map(reading).collect();
        let peak = values.iter().copied().max().unwrap_or(0);
        let sampled = self.sample.as_ref().map(|sample| sample.1);
        graph::Trace {
            values,
            ceiling: peak.max(least_ceiling),
            taken: sampled.unwrap_or_else(Instant::now),
        }
    }

    fn speeds(&self, interface: &str) -> Option<(String, String)> {
        if self.unreadable {
            return Some((UNKNOWN_RATE.into(), UNKNOWN_RATE.into()));
        }
        let sampled = self.sample.as_ref().filter(|sample| sample.0 == interface);
        let (received, sent) = sampled.and(self.rates)?;
        Some((rate(received), rate(sent)))
    }
}

fn traffic_tip(name: &str, received: Option<String>, sent: Option<String>) -> Element {
    let direction = |arrow: &str, speed: Option<String>| {
        let speed = speed.map_or(Element::Spinner, Element::Rolling);
        Element::Row(vec![label(arrow), speed])
    };
    Element::Row(vec![
        label(name),
        Element::Rule,
        direction("↓", received),
        direction("↑", sent),
    ])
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

fn hold_order(new: &mut Status, old: &Status) {
    let (Some(new), Some(old)) = (&mut new.wifi, &old.wifi) else {
        return;
    };
    new.stations.sort_by_key(|station| {
        let mut before = old.stations.iter();
        before
            .position(|other| other.ssid == station.ssid)
            .unwrap_or(old.stations.len())
    });
}

fn health(internet: Internet) -> Element {
    match internet {
        Internet::Reachable => parted_caption(reach(internet)),
        _ => parted_alert(reach(internet)),
    }
}

fn summary(station: &Station, status: &Status) -> Option<Element> {
    if joining(status, &station.ssid) {
        Some(parted_caption("Connecting…"))
    } else if let Some(failed) = failure(status, &station.ssid) {
        Some(parted_alert(failed))
    } else if station.current {
        Some(match status.connection {
            Network::Connected {
                signal: Some(_),
                internet,
                ..
            } => health(internet),
            _ => parted_caption("Connected"),
        })
    } else if station.saved {
        Some(parted_caption("Saved"))
    } else if joinable(station) {
        Some(parted_caption("Open"))
    } else {
        None
    }
}

fn usable(station: &Station) -> bool {
    station.current || station.saved || station.security != Security::Enterprise
}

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
        let button = slot.get_or_insert_with(|| Button::tray(0, icon(symbol)));
        button.content = icon(symbol);
        let weak = matches!(
            connection,
            Network::Connected { signal: Some(signal), .. } if *signal < STRONG_SIGNAL
        );
        button.ghost = weak.then_some(Icon::WifiHigh);
        button.danger.set(troubled(connection), Instant::now());
        button.badge = Some(Icon::Dot);
        button.badged.set(troubled(connection), Instant::now());
    }

    pub fn network_changed(&mut self, qh: &QueueHandle<Self>, mut status: Status) {
        let hovered = self
            .popup
            .as_ref()
            .is_some_and(|open| open.kind == Kind::Network && open.content.pointer.is_some());
        let Some(widget) = &mut self.network else {
            return;
        };
        if hovered {
            hold_order(&mut status, &widget.status);
        }
        let renamed = text(&widget.status.connection) != text(&status.connection);
        let marked = widget.status.connection != status.connection;
        widget.status = status;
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
            let shown = self.bars.iter().any(|bar| bar.network.is_some());
            let tip = self.network_tip().filter(|_| shown).map(|(tip, _)| tip);
            self.retitle_tip(qh, Tool::Network, tip);
        }
        self.refresh_network_panel(qh);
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
        let side = match after.cmp(&before) {
            Ordering::Greater => 1.0,
            Ordering::Less => -1.0,
            Ordering::Equal => 0.0,
        };
        self.replace_panel(qh, content, actions, side);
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
            let title = Element::Title("Wi-Fi".into());
            let row = sheet.push(title, theme::CONTROL, Action::ToggleWifi);
            row.switch = Some(Fade::at(wifi.enabled));
            row.state.disabled = wifi.blocked;
            sheet.head();
        }
        let wired = match &status.connection {
            Network::Connected {
                name,
                signal: None,
                internet,
            } => Some((name, *internet)),
            _ => None,
        };
        if let Some((name, internet)) = wired {
            let name = self.assets.text.truncate(name, NAME);
            let row = sheet.entry(Icon::Wired, name, Some(health(internet)), Action::WiredRow);
            current(row);
            row.trailing = Some(Icon::Next);
        }
        let Some(wifi) = &status.wifi else {
            if sheet.is_empty() {
                let message = text(&status.connection);
                sheet.fact(&mut self.assets.text, &message, theme::CONTROL);
            }
            return;
        };
        if wifi.blocked {
            let message = "Turned off by a hardware switch";
            sheet.fact(&mut self.assets.text, message, theme::CONTROL);
        }
        if !wifi.enabled {
            return;
        }
        sheet.section("Networks");
        sheet.start_list(scroll);
        for station in wifi.stations.iter().skip(scroll).take(LISTED) {
            self.station(sheet, status, station);
        }
        sheet.end_list();
        if wifi.stations.is_empty() {
            sheet.notice(&mut self.assets.text, "Searching…", theme::CONTROL);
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
            row.trailing = Some(Icon::Next);
        } else if !joinable(station) {
            row.trailing = Some(Icon::Lock);
            row.state.disabled = !usable(station);
        } else if station.saved {
            let details = Action::Show(Page::Station(station.ssid.clone()));
            sheet.corner(Icon::Next, details);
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
            if !station.current {
                facts.push(("Signal", format!("{}%", station.signal)));
            }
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
        for (key, value) in facts {
            sheet.pair(&mut self.assets.text, key, &value, theme::CONTROL_S);
        }
        if let Some(link) = link {
            let signal = station.map(|station| station.signal);
            self.meters(sheet, &link.interface, signal);
        }

        let Some(station) = station else {
            return;
        };
        if let Some(failed) = failure(status, &station.ssid) {
            sheet.warning(&mut self.assets.text, failed, theme::CONTROL_S);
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
            sheet.action(Icon::Forget, "Forget", action).warns = true;
        }
    }

    fn meters(&self, sheet: &mut Sheet<Action>, interface: &str, signal: Option<u8>) {
        let Some(widget) = &self.network else {
            return;
        };
        let (received, sent) = widget.speeds(interface).unzip();
        sheet.divide();
        if let Some(signal) = signal {
            sheet.live("Signal", Some(format!("{signal}%")), theme::CONTROL_S);
            let trace = widget.trace(|sample| u64::from(sample.signal), FULL_SIGNAL);
            sheet.graph("Signal", trace, theme::CONTROL_S);
        }
        sheet.live("Download", received, theme::CONTROL_S);
        let trace = widget.trace(|sample| sample.received, QUIET_RATE);
        sheet.graph("Download", trace, theme::CONTROL_S);
        sheet.live("Upload", sent, theme::CONTROL_S);
        let trace = widget.trace(|sample| sample.sent, QUIET_RATE);
        sheet.graph("Upload", trace, theme::CONTROL_S);
    }

    fn confirm_forget(&mut self, sheet: &mut Sheet<Action>, ssid: &[u8]) {
        let name = String::from_utf8_lossy(ssid);
        self.heading(sheet, &name, Page::Station(ssid.to_vec()));
        let warning = "Its saved settings will be removed.";
        sheet.fact(&mut self.assets.text, warning, theme::CONTROL);
        let action = Action::Forget(ssid.to_vec());
        sheet.action(Icon::Forget, "Forget network", action).danger = Fade::at(true);
        let back = Action::Show(Page::Station(ssid.to_vec()));
        sheet.action(Icon::Close, "Cancel", back);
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
            sheet.warning(&mut self.assets.text, failed, theme::CONTROL_S);
        }
        let busy = joining(status, ssid);
        let text = if busy { "Connecting…" } else { "Connect" };
        sheet.primary(Icon::Connect, text, !busy && enough, Action::Submit);
    }

    pub fn show_network_page(&mut self, qh: &QueueHandle<Self>, page: Page) {
        if let Some(widget) = &mut self.network {
            if matches!(page, Page::Password(..)) {
                self.keyboard.reset_compose();
            }
            widget.page = page;
            widget.discard_readings();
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

    pub fn choose_station(&mut self, qh: &QueueHandle<Self>, ssid: &[u8], button: u32) {
        let Some(widget) = &self.network else {
            return;
        };
        let station = widget.station(ssid);
        let Some(station) = station.filter(|_| button == BTN_LEFT) else {
            return;
        };
        let page = if station.current {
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

    pub fn network_tip(&mut self) -> Option<(Element, Element)> {
        let widget = self.network.as_ref()?;
        let name = text(&widget.status.connection);
        let name = self.assets.text.truncate(&name, TIP_NAME);
        let widest = Some(WIDEST_RATE.to_string());
        let widest = traffic_tip(&name, widest.clone(), widest);
        let Some(link) = &widget.status.link else {
            return Some((label(&name), widest));
        };
        let (received, sent) = widget.speeds(&link.interface).unzip();
        Some((traffic_tip(&name, received, sent), widest))
    }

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
            if widget.sample.is_none() {
                widget.measure(&interface);
            }
            return;
        }
        widget.watching = true;
        widget.discard_readings();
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
            widget.discard_readings();
            return false;
        };
        widget.measure(&interface);
        if let Some((tip, _)) = self.network_tip() {
            match &mut self.popup {
                Some(open) if open.kind == Kind::Tooltip(Tool::Network) => {
                    open.content.set_content(tip, &mut self.assets);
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
            widget.discard_readings();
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
