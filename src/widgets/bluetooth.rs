use std::{
    cmp::Ordering,
    path::{Path, PathBuf},
};

use smithay_client_toolkit::{reexports::client::QueueHandle, shell::wlr_layer::Anchor};

use crate::{
    app::Coral,
    popup::{Action, Kind, Tool},
    services::{
        bluetooth::{self, Ask, Control, Device, Doing, Failure, Stage, Status},
        obex,
    },
    ui::{
        button::Button,
        icon::Icon,
        layout::{icon, label, parted, parted_alert, parted_caption, Element},
        popup::{Key, Popup},
        sheet::{current, Scroll, Sheet, LISTED, NAME},
        state::Fade,
        theme,
    },
};

const NAMED: usize = 3;
const SHORT: u32 = 128;
const LOW_BATTERY: u8 = 20;

#[derive(Clone, Default, PartialEq)]
pub enum Page {
    #[default]
    Devices,
    Details(String),
    Forget(String),
    Rename(String),
    Browse(String, PathBuf),
    Pairing(String),
}

impl Page {
    fn depth(&self) -> u8 {
        match self {
            Page::Devices => 0,
            Page::Forget(_) | Page::Rename(_) | Page::Browse(..) => 2,
            _ => 1,
        }
    }
}

pub struct Widget {
    control: Control,
    pub status: Status,
    page: Page,
    shown: Page,
    scroll: Scroll,
    rows: usize,
}

impl Widget {
    pub fn new(control: Control) -> Self {
        Self {
            control,
            status: Status::default(),
            page: Page::Devices,
            shown: Page::Devices,
            scroll: Scroll::default(),
            rows: 0,
        }
    }

    fn device(&self, path: &str) -> Option<&Device> {
        self.status
            .devices
            .iter()
            .find(|device| device.path == path)
    }

    fn doing(&self, path: &str) -> Option<Doing> {
        let busy = self.status.busy.iter().find(|busy| busy.0 == path)?;
        Some(busy.1)
    }

    fn settle(&mut self) {
        if let Some(prompt) = &self.status.prompt {
            self.page = Page::Pairing(prompt.device.clone());
        }
        let known = |path: &str| {
            self.device(path)
                .is_some_and(|device| device.paired || device.connected)
        };
        let keep = match &self.page {
            Page::Devices => true,
            Page::Details(path)
            | Page::Forget(path)
            | Page::Rename(path)
            | Page::Browse(path, _) => known(path),
            Page::Pairing(_) => self.status.prompt.is_some(),
        };
        if !keep {
            self.page = Page::Devices;
        }
    }

    fn answered(&mut self) {
        self.status.prompt = None;
        self.page = Page::Devices;
    }

    fn transfer(&self, path: &str) -> Option<String> {
        let transfer = self.status.transfer.as_ref()?;
        if transfer.device != path {
            return None;
        }
        let sending = transfer.sending;
        Some(match transfer.stage {
            Stage::Choosing => "Choosing a file…".into(),
            Stage::Moving(percent) => {
                let verb = if sending { "Sending" } else { "Receiving" };
                format!("{verb}\n{percent}%")
            }
            Stage::Done if sending => "File sent".into(),
            Stage::Done => "Saved to Downloads".into(),
            Stage::Failed if sending => "Could not send".into(),
            Stage::Failed => "Could not receive".into(),
        })
    }

    fn transfer_failed(&self, path: &str) -> bool {
        self.status
            .transfer
            .as_ref()
            .is_some_and(|transfer| transfer.device == path && transfer.stage == Stage::Failed)
    }

    fn summary(&self, device: &Device) -> Option<Element> {
        if let Some(doing) = self.doing(&device.path) {
            return Some(parted_caption(progress(doing)));
        }
        if let Some(failed) = self.failure(&device.path) {
            return Some(parted_alert(failed));
        }
        if let Some(transfer) = self.transfer(&device.path) {
            return Some(if self.transfer_failed(&device.path) {
                parted_alert(&transfer)
            } else {
                parted_caption(&transfer)
            });
        }
        if device.connected {
            let state = Element::Caption("Connected".into());
            let line = (Element::Caption as fn(String) -> Element, theme::CAPTION);
            Some(with_battery(state, device.battery, line))
        } else {
            device.paired.then(|| parted_caption("Paired"))
        }
    }

    fn failure(&self, path: &str) -> Option<&'static str> {
        let (_, why) = self
            .status
            .failed
            .as_ref()
            .filter(|(failed, _)| failed == path)?;
        Some(match why {
            Failure::Refused => "Pairing was refused",
            Failure::Pair => "Could not pair",
            Failure::Connect => "Could not connect",
            Failure::Disconnect => "Could not disconnect",
            Failure::Forget => "Could not forget",
        })
    }
}

fn hold_order(new: &mut Status, old: &Status) {
    new.devices.sort_by_key(|device| {
        let mut before = old.devices.iter();
        before
            .position(|other| other.path == device.path)
            .unwrap_or(old.devices.len())
    });
}

fn with_battery(
    state: Element,
    battery: Option<u8>,
    (plain, size): (fn(String) -> Element, theme::Type),
) -> Element {
    let Some(battery) = battery else {
        return Element::Row(vec![state]);
    };
    let percent = charge(battery, (plain, size));
    Element::Row(vec![state, Element::Rule, percent])
}

fn charge(battery: u8, (plain, size): (fn(String) -> Element, theme::Type)) -> Element {
    let percent = format!("{battery}%");
    if battery <= LOW_BATTERY {
        Element::Alert(percent, size)
    } else {
        plain(percent)
    }
}

fn progress(doing: Doing) -> &'static str {
    match doing {
        Doing::Pairing => "Pairing…",
        Doing::Connecting => "Connecting…",
        Doing::Disconnecting => "Disconnecting…",
    }
}

fn symbol(kind: bluetooth::Kind) -> Icon {
    use bluetooth::Kind::*;
    match kind {
        Headphones => Icon::Headphones,
        Speaker => Icon::VolumeHigh,
        Keyboard => Icon::Keyboard,
        Mouse => Icon::Mouse,
        Controller => Icon::Game,
        Phone => Icon::Phone,
        Computer => Icon::Desktop,
        Other => Icon::Bluetooth,
    }
}

fn describe(kind: bluetooth::Kind) -> &'static str {
    use bluetooth::Kind::*;
    match kind {
        Headphones => "Headphones",
        Speaker => "Speaker",
        Keyboard => "Keyboard",
        Mouse => "Mouse",
        Controller => "Game controller",
        Phone => "Phone",
        Computer => "Computer",
        Other => "Device",
    }
}

fn valid(pin: &str, digits: bool) -> bool {
    if digits {
        (1..=6).contains(&pin.len()) && pin.bytes().all(|byte| byte.is_ascii_digit())
    } else {
        (1..=16).contains(&pin.len())
    }
}

fn scrolls(page: &Page) -> bool {
    matches!(page, Page::Devices | Page::Browse(..))
}

fn above(device: &str, folder: &Path) -> Page {
    match folder.parent().filter(|_| folder != obex::home()) {
        Some(parent) => Page::Browse(device.into(), parent.into()),
        None => Page::Details(device.into()),
    }
}

fn listed(action: &Action) -> bool {
    matches!(
        action,
        Action::PairDevice(_)
            | Action::ConnectDevice(_)
            | Action::SendFile(..)
            | Action::ShowDevices(Page::Details(_) | Page::Browse(..))
    )
}

impl Coral {
    pub fn show_bluetooth(&mut self, index: usize) {
        let slot = &mut self.bars[index].bluetooth;
        let status = self.bluetooth.as_ref().map(|widget| &widget.status);
        let Some((status, adapter)) = status.and_then(|status| Some((status, status.adapter?)))
        else {
            *slot = None;
            return;
        };
        let symbol = if !adapter.powered {
            Icon::BluetoothOff
        } else if status.devices.iter().any(|device| device.connected) {
            Icon::BluetoothConnected
        } else {
            Icon::Bluetooth
        };
        let button = slot.get_or_insert_with(|| Button::tray(0, icon(symbol)));
        button.content = icon(symbol);
    }

    pub fn bluetooth_changed(&mut self, qh: &QueueHandle<Self>, mut status: Status) {
        let hovered = self
            .popup
            .as_ref()
            .is_some_and(|open| open.kind == Kind::Bluetooth && open.content.pointer.is_some());
        let before = self.bluetooth_tip();
        let Some(widget) = &mut self.bluetooth else {
            return;
        };
        if hovered {
            hold_order(&mut status, &widget.status);
        }
        let asked = status.prompt.is_some() && widget.status.prompt != status.prompt;
        let browse = status.browse.clone();
        if let Some(path) = browse.filter(|_| widget.status.browse != status.browse) {
            widget.page = Page::Browse(path, obex::home());
            widget.scroll = Scroll::default();
        }
        let mark = |status: &Status| {
            let powered = status.adapter.map(|adapter| adapter.powered);
            (
                powered,
                status.devices.iter().any(|device| device.connected),
            )
        };
        let marked = mark(&widget.status) != mark(&status);
        widget.status = status;
        if asked {
            self.keyboard.reset_compose();
        }
        if marked {
            for index in 0..self.bars.len() {
                self.show_bluetooth(index);
                self.update_taskbar(index);
                self.draw(qh, index);
            }
        }
        if before != self.bluetooth_tip() {
            let tip = self.bluetooth_tip();
            self.retitle_tip(qh, Tool::Bluetooth, tip.map(|tip| parted(&tip)));
        }
        self.refresh_bluetooth_panel(qh);
    }

    pub fn refresh_bluetooth_panel(&mut self, qh: &QueueHandle<Self>) {
        if self
            .popup
            .as_ref()
            .is_none_or(|open| open.kind != Kind::Bluetooth)
        {
            return;
        }
        let before = self.bluetooth.as_ref().map(|widget| widget.shown.depth());
        let Some((content, actions)) = self.bluetooth_panel() else {
            self.close_popup(qh);
            return;
        };
        let after = self.bluetooth.as_ref().map(|widget| widget.shown.depth());
        let side = match after.cmp(&before) {
            Ordering::Greater => 1.0,
            Ordering::Less => -1.0,
            Ordering::Equal => 0.0,
        };
        self.replace_panel(qh, content, actions, side);
    }

    pub fn bluetooth_panel(&mut self) -> Option<(Popup, Vec<Action>)> {
        let typed = self.field_value(&Kind::Bluetooth).unwrap_or_default();
        let typed = typed.to_string();
        let widget = self.bluetooth.as_mut()?;
        widget.settle();
        widget.shown = widget.page.clone();
        let adapter = widget.status.adapter?;
        let text = &mut self.assets.text;
        let mut sheet: Sheet<Action> = Sheet::new();
        match &widget.page {
            Page::Devices => {
                widget.rows = widget.status.devices.len();
                widget.scroll.clamp(widget.rows);
                let title = Element::Title("Bluetooth".into());
                let row = sheet.push(title, theme::CONTROL, Action::ToggleBluetooth);
                row.switch = Some(Fade::at(adapter.powered));
                row.state.disabled = adapter.blocked;
                sheet.head();
                if adapter.blocked {
                    sheet.fact(text, "Blocked, as by airplane mode", theme::CONTROL);
                } else if widget.status.refused {
                    sheet.warning(text, "Could not switch Bluetooth", theme::CONTROL_S);
                }
                if let Some(name) = widget.status.adapters.get(widget.status.chosen) {
                    if widget.status.adapters.len() > 1 {
                        let name = text.truncate(&format!("Adapter: {name}"), NAME);
                        sheet.push(label(&name), theme::CONTROL, Action::NextAdapter);
                    }
                }
                if adapter.powered {
                    let devices = widget.status.devices.iter();
                    sheet.section("Devices");
                    sheet.start_list(widget.scroll.first);
                    for device in devices.skip(widget.scroll.first).take(LISTED) {
                        let name = text.truncate(&device.name, NAME);
                        let detail = widget.summary(device);
                        let path = device.path.clone();
                        let details = Action::ShowDevices(Page::Details(path.clone()));
                        let action = if device.connected {
                            details.clone()
                        } else if device.paired {
                            Action::ConnectDevice(path)
                        } else {
                            Action::PairDevice(path)
                        };
                        let row = sheet.entry(symbol(device.kind), name, detail, action);
                        if device.connected {
                            current(row);
                            row.trailing = Some(Icon::Next);
                        } else if device.paired {
                            sheet.corner(Icon::Next, details);
                        }
                    }
                    sheet.end_list();
                    if widget.status.devices.is_empty() {
                        sheet.notice(text, "Searching…", theme::CONTROL);
                    }
                }
            }
            Page::Details(path) => {
                let device = widget.device(path)?;
                let back = Action::ShowDevices(Page::Devices);
                sheet.heading(text, &device.name, back);
                if let Some(failed) = widget.failure(path) {
                    sheet.warning(text, failed, theme::CONTROL);
                } else if let Some(transfer) = widget.transfer(path) {
                    if widget.transfer_failed(path) {
                        sheet.warning(text, &transfer, theme::CONTROL);
                    } else {
                        sheet.fact(text, &transfer, theme::CONTROL);
                    }
                } else {
                    let state = if device.connected {
                        "Connected"
                    } else {
                        "Not connected"
                    };
                    let line = (Element::Detail as fn(String) -> Element, theme::CAPTION);
                    match device.battery {
                        Some(battery) => {
                            let percent = charge(battery, line);
                            sheet.spread(label(state), percent, theme::CONTROL);
                        }
                        None => sheet.reading(label(state), theme::CONTROL),
                    }
                }
                sheet.divide();
                let mut facts = vec![
                    ("Type", describe(device.kind).to_string()),
                    ("Address", device.address.clone()),
                ];
                if !device.services.is_empty() {
                    facts.push(("Services", device.services.join(", ")));
                }
                if let Some(signal) = device.signal {
                    facts.push(("Signal", format!("{signal} dBm")));
                }
                for (key, value) in facts {
                    sheet.pair(text, key, &value, theme::CONTROL_S);
                }
                sheet.divide();
                let doing = widget.doing(path);
                let (mark, verb, action) = if device.connected {
                    let action = Action::DisconnectDevice(path.clone());
                    (Icon::Disconnect, "Disconnect", action)
                } else {
                    let action = Action::ConnectDevice(path.clone());
                    (Icon::Connect, "Connect", action)
                };
                let verb = doing.map_or(verb, progress);
                sheet.action(mark, verb, action).state.disabled = doing.is_some();
                if device.paired && device.services.contains(&"Files") {
                    let transfer = widget.status.transfer.as_ref();
                    let running = transfer.filter(|transfer| transfer.running());
                    match running {
                        Some(running) if running.device == *path => {
                            let stop = Action::StopTransfer;
                            let row = sheet.action(Icon::Close, "Cancel transfer", stop);
                            row.warns = true;
                            row.state.disabled = running.stage == Stage::Choosing;
                        }
                        _ => {
                            let send = Action::SendFile(path.clone(), None);
                            let row = sheet.action(Icon::Send, "Send file", send);
                            row.state.disabled = running.is_some();
                        }
                    }
                }
                let rename = Action::ShowDevices(Page::Rename(path.clone()));
                sheet.action(Icon::Rename, "Rename", rename);
                let forget = Action::ShowDevices(Page::Forget(path.clone()));
                sheet.action(Icon::Forget, "Forget", forget).warns = true;
                sheet.divide();
                let trust = Action::ToggleTrust(path.clone());
                let row = sheet.push(label("Trusted"), theme::CONTROL, trust);
                row.switch = Some(Fade::at(device.trusted));
            }
            Page::Browse(path, folder) => {
                let name = folder.file_name().unwrap_or("/".as_ref());
                let back = Action::ShowDevices(above(path, folder));
                sheet.heading(text, &name.to_string_lossy(), back);
                let entries = obex::entries(folder);
                widget.rows = entries.len();
                widget.scroll.clamp(widget.rows);
                sheet.start_list(widget.scroll.first);
                for entry in entries.iter().skip(widget.scroll.first).take(LISTED) {
                    let (mark, action) = if entry.folder {
                        let page = Page::Browse(path.clone(), entry.path.clone());
                        (Icon::Folder, Action::ShowDevices(page))
                    } else {
                        let file = Some(entry.path.clone());
                        (Icon::File, Action::SendFile(path.clone(), file))
                    };
                    let name = text.truncate(&entry.name, NAME);
                    sheet.entry(mark, name, None, action);
                }
                sheet.end_list();
                if entries.is_empty() {
                    sheet.notice(text, "Nothing here", theme::CONTROL);
                }
            }
            Page::Forget(path) => {
                let device = widget.device(path)?;
                let back = Action::ShowDevices(Page::Details(path.clone()));
                sheet.heading(text, &device.name, back.clone());
                let warning = "It will have to be paired again.";
                sheet.fact(text, warning, theme::CONTROL);
                let action = Action::ForgetDevice(path.clone());
                sheet.action(Icon::Forget, "Forget device", action).danger = Fade::at(true);
                sheet.action(Icon::Close, "Cancel", back);
            }
            Page::Rename(path) => {
                let device = widget.device(path)?;
                let back = Action::ShowDevices(Page::Details(path.clone()));
                sheet.heading(text, &device.name, back);
                sheet.field("New name", Icon::Rename, false);
                let named = !typed.trim().is_empty();
                sheet.primary(Icon::Check, "Save", named, Action::SubmitName);
            }
            Page::Pairing(path) => {
                let name = widget.device(path).map_or("Pairing", |device| &device.name);
                sheet.heading(text, name, Action::CancelPairing);
                match &widget.status.prompt.as_ref()?.ask {
                    Ask::Confirm(code) => {
                        let question = "Does the device show this code?";
                        sheet.fact(text, question, theme::CONTROL_S);
                        sheet.reading(
                            Element::Row(vec![Element::Display(code.clone())]),
                            theme::CONTROL,
                        );
                        sheet.answers([
                            (Icon::Close, "Cancel", Action::CancelPairing),
                            (Icon::Connect, "Pair", Action::ConfirmPairing),
                        ]);
                    }
                    Ask::Receive(file) => {
                        let question = "Receive this file?";
                        sheet.fact(text, question, theme::CONTROL_S);
                        sheet.fact(text, file, theme::CONTROL_S);
                        sheet.answers([
                            (Icon::Close, "Cancel", Action::CancelPairing),
                            (Icon::Check, "Receive", Action::ConfirmPairing),
                        ]);
                    }
                    Ask::Allow => {
                        let question = "Allow this device to pair?";
                        sheet.fact(text, question, theme::CONTROL_S);
                        sheet.answers([
                            (Icon::Close, "Cancel", Action::CancelPairing),
                            (Icon::Connect, "Pair", Action::ConfirmPairing),
                        ]);
                    }
                    Ask::Show(code) => {
                        let request = "Type this on the device, then Enter:";
                        sheet.fact(text, request, theme::CONTROL_S);
                        sheet.reading(
                            Element::Row(vec![Element::Display(code.clone())]),
                            theme::CONTROL,
                        );
                        sheet.divide();
                        sheet.action(Icon::Close, "Cancel", Action::CancelPairing);
                    }
                    Ask::Pin { digits } => {
                        sheet.field("PIN", Icon::Lock, false);
                        let ready = valid(&typed, *digits);
                        sheet.primary(Icon::Connect, "Pair", ready, Action::SubmitPin);
                    }
                }
            }
        }
        Some(sheet.finish(self.edge == Anchor::TOP))
    }

    pub fn show_bluetooth_page(&mut self, qh: &QueueHandle<Self>, page: Page) {
        if let Some(widget) = &mut self.bluetooth {
            if matches!(page, Page::Browse(..)) || matches!(widget.page, Page::Browse(..)) {
                widget.scroll = Scroll::default();
            }
            widget.page = page;
        }
        self.refresh_bluetooth_panel(qh);
    }

    pub fn bluetooth_back(&mut self, qh: &QueueHandle<Self>) -> bool {
        let open = self
            .popup
            .as_ref()
            .is_some_and(|open| open.kind == Kind::Bluetooth);
        let page = self.bluetooth.as_ref().map(|widget| widget.page.clone());
        let Some(page) = page.filter(|_| open) else {
            return false;
        };
        match page {
            Page::Devices => return false,
            Page::Details(_) => self.show_bluetooth_page(qh, Page::Devices),
            Page::Forget(path) | Page::Rename(path) => {
                self.show_bluetooth_page(qh, Page::Details(path));
            }
            Page::Browse(path, folder) => {
                self.show_bluetooth_page(qh, above(&path, &folder));
            }
            Page::Pairing(_) => self.cancel_pairing(qh),
        }
        true
    }

    pub fn confirm_pairing(&mut self, qh: &QueueHandle<Self>) {
        if let Some(widget) = &mut self.bluetooth {
            widget.control.confirm();
            widget.answered();
        }
        self.refresh_bluetooth_panel(qh);
    }

    pub fn cancel_pairing(&mut self, qh: &QueueHandle<Self>) {
        if let Some(widget) = &mut self.bluetooth {
            widget.control.cancel();
            widget.answered();
        }
        self.refresh_bluetooth_panel(qh);
    }

    pub fn submit_pin(&mut self, qh: &QueueHandle<Self>) {
        let Some(pin) = self.field_value(&Kind::Bluetooth).map(str::to_string) else {
            return;
        };
        let Some(widget) = &mut self.bluetooth else {
            return;
        };
        let Some(Ask::Pin { digits }) = widget.status.prompt.as_ref().map(|p| &p.ask) else {
            return;
        };
        if valid(&pin, *digits) {
            widget.control.pin(pin);
            widget.answered();
            self.refresh_bluetooth_panel(qh);
        }
    }

    pub fn submit_bluetooth(&mut self, qh: &QueueHandle<Self>) {
        match self.bluetooth.as_ref().map(|widget| &widget.page) {
            Some(Page::Rename(_)) => self.submit_name(qh),
            _ => self.submit_pin(qh),
        }
    }

    pub fn submit_name(&mut self, qh: &QueueHandle<Self>) {
        let typed = self.field_value(&Kind::Bluetooth).unwrap_or_default();
        let name = typed.trim().to_string();
        let Some(widget) = &self.bluetooth else {
            return;
        };
        let Page::Rename(path) = widget.page.clone() else {
            return;
        };
        if name.is_empty() {
            return;
        }
        widget.control.rename(path.clone(), name);
        self.show_bluetooth_page(qh, Page::Details(path));
    }

    pub fn toggle_trust(&self, path: String) {
        let Some(widget) = &self.bluetooth else {
            return;
        };
        if let Some(trusted) = widget.device(&path).map(|device| device.trusted) {
            widget.control.trust(path, !trusted);
        }
    }

    pub fn send_file(&mut self, qh: &QueueHandle<Self>, path: String, file: Option<PathBuf>) {
        let Some(widget) = &self.bluetooth else {
            return;
        };
        let picked = file.is_some();
        widget.control.send_file(path.clone(), file);
        if picked {
            self.show_bluetooth_page(qh, Page::Details(path));
        }
    }

    pub fn stop_transfer(&self) {
        if let Some(widget) = &self.bluetooth {
            widget.control.stop_transfer();
        }
    }

    pub fn next_adapter(&mut self) {
        if let Some(widget) = &mut self.bluetooth {
            widget.scroll = Scroll::default();
            widget.control.next_adapter();
        }
    }

    pub fn scroll_devices(&mut self, qh: &QueueHandle<Self>, amount: f64) {
        let Some(widget) = &mut self.bluetooth else {
            return;
        };
        if !scrolls(&widget.page) {
            return;
        }
        if widget.scroll.wheel(amount, widget.rows) {
            self.refresh_bluetooth_panel(qh);
        }
    }

    pub fn scroll_devices_for_key(&mut self, qh: &QueueHandle<Self>, key: Key) {
        let (Some(open), Some(widget)) = (&self.popup, &mut self.bluetooth) else {
            return;
        };
        if open.kind != Kind::Bluetooth || !scrolls(&widget.page) {
            return;
        }
        let Some(focus) = open.content.focus() else {
            return;
        };
        let first = open
            .actions
            .iter()
            .skip(1)
            .position(listed)
            .map(|at| at + 1);
        let last = open.content.items.len().checked_sub(1);
        let ends = (Some(focus) == first, Some(focus) == last);
        let count = widget.rows;
        if widget.scroll.key(key, ends, count, |_| true) {
            self.refresh_bluetooth_panel(qh);
        }
    }

    pub fn bluetooth_tip(&mut self) -> Option<String> {
        let status = &self.bluetooth.as_ref()?.status;
        let adapter = status.adapter?;
        if !adapter.powered {
            return Some("Bluetooth, off".into());
        }
        let text = &mut self.assets.text;
        let connected: Vec<_> = status
            .devices
            .iter()
            .filter(|device| device.connected)
            .take(NAMED)
            .map(|device| {
                let name = text.truncate(&device.name, SHORT);
                match device.battery {
                    Some(battery) => format!("{name}\n{battery}%"),
                    None => name,
                }
            })
            .collect();
        Some(if connected.is_empty() {
            "Bluetooth, not connected".into()
        } else {
            connected.join("\n")
        })
    }

    pub fn list_bluetooth(&mut self, open: bool) {
        if let Some(widget) = &mut self.bluetooth {
            widget.page = Page::Devices;
            widget.scroll = Scroll::default();
            widget.control.list(open);
        }
    }

    pub fn pair_device(&self, path: String) {
        if let Some(widget) = &self.bluetooth {
            widget.control.pair(path);
        }
    }

    pub fn connect_device(&self, path: String) {
        if let Some(widget) = &self.bluetooth {
            widget.control.connect(path);
        }
    }

    pub fn disconnect_device(&self, path: String) {
        if let Some(widget) = &self.bluetooth {
            widget.control.disconnect(path);
        }
    }

    pub fn forget_device(&mut self, qh: &QueueHandle<Self>, path: String) {
        if let Some(widget) = &self.bluetooth {
            widget.control.forget(path);
        }
        self.show_bluetooth_page(qh, Page::Devices);
    }

    pub fn toggle_bluetooth(&self) {
        let Some(widget) = &self.bluetooth else {
            return;
        };
        if let Some(adapter) = widget.status.adapter.filter(|adapter| !adapter.blocked) {
            widget.control.set_power(!adapter.powered);
        }
    }
}
