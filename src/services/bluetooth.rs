//! Bluetooth through BlueZ, with Coral as the pairing agent.

use std::{
    collections::HashMap,
    iter,
    sync::mpsc::{self, Receiver, Sender},
    thread,
};

use smithay_client_toolkit::reexports::calloop::channel;
use zbus::{
    blocking::{fdo::DBusProxy, Connection, MessageIterator},
    message::Type,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
    MatchRule,
};

const SERVICE: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
const AGENT: &str = "org.bluez.Agent1";
const AGENT_PATH: &str = "/com/atollium/coral/agent";
const REJECTED: &str = "org.bluez.Error.Rejected";
const CANCELED: &str = "org.bluez.Error.Canceled";
const EXISTS: &str = "org.bluez.Error.AlreadyExists";
/// The highest passkey there is.
const PASSKEY: u32 = 999_999;

#[derive(Clone, Default, PartialEq)]
pub struct Status {
    /// Missing without BlueZ or an adapter.
    pub adapter: Option<Adapter>,
    /// Connected ones first, then paired ones, then those nearby.
    pub devices: Vec<Device>,
    /// What pairing is waiting for.
    pub prompt: Option<Prompt>,
    /// What is being done to which device.
    pub busy: Vec<(String, Doing)>,
    /// The last thing that did not work, until the list is closed.
    pub failed: Option<(String, Failure)>,
    /// Turning it on or off did not work.
    pub refused: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Adapter {
    pub powered: bool,
    /// Held off by rfkill, as in airplane mode.
    pub blocked: bool,
}

#[derive(Clone, PartialEq)]
pub struct Device {
    /// Its D-Bus path, which tells devices apart.
    pub path: String,
    pub name: String,
    pub kind: Kind,
    pub paired: bool,
    pub connected: bool,
    /// Percent, where the device reports it.
    pub battery: Option<u8>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Headphones,
    Speaker,
    Keyboard,
    Mouse,
    Controller,
    Phone,
    Computer,
    Other,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Doing {
    Pairing,
    Connecting,
    Disconnecting,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Failure {
    /// The code was refused or not given in time.
    Refused,
    Pair,
    Connect,
    Disconnect,
}

#[derive(Clone, PartialEq)]
pub struct Prompt {
    pub device: String,
    pub ask: Ask,
}

#[derive(Clone, PartialEq)]
pub enum Ask {
    /// Whether the device shows the same code.
    Confirm(String),
    /// The code to type on the device.
    Show(String),
    /// The device's PIN, which is only digits for some.
    Pin { digits: bool },
}

enum Message {
    Changed,
    /// BlueZ started or stopped.
    Restarted,
    Lost,
    /// Whether the list is open, so nearby devices are searched for.
    List(bool),
    Power(bool),
    Pair(String),
    Connect(String),
    Disconnect(String),
    Forget(String),
    Confirm,
    Pin(String),
    Cancel,
    /// A call BlueZ makes on the pairing agent.
    Agent(zbus::Message),
    /// Pairing worked, and connecting follows.
    Paired(String),
    /// Something asked for has ended, with the name of its error.
    Done(String, Doing, Option<String>),
}

pub struct Control(Sender<Message>);

impl Control {
    fn send(&self, message: Message) {
        let _ = self.0.send(message);
    }

    pub fn list(&self, open: bool) {
        self.send(Message::List(open));
    }

    pub fn set_power(&self, on: bool) {
        self.send(Message::Power(on));
    }

    pub fn pair(&self, path: String) {
        self.send(Message::Pair(path));
    }

    pub fn connect(&self, path: String) {
        self.send(Message::Connect(path));
    }

    pub fn disconnect(&self, path: String) {
        self.send(Message::Disconnect(path));
    }

    pub fn forget(&self, path: String) {
        self.send(Message::Forget(path));
    }

    /// The shown code matches.
    pub fn confirm(&self) {
        self.send(Message::Confirm);
    }

    pub fn pin(&self, pin: String) {
        self.send(Message::Pin(pin));
    }

    /// Gives up on pairing.
    pub fn cancel(&self) {
        self.send(Message::Cancel);
    }
}

pub fn start(updates: channel::Sender<Status>) -> Control {
    let (sender, messages) = mpsc::channel();
    let events = sender.clone();
    thread::spawn(move || {
        if let Err(error) = serve(&updates, events, messages) {
            eprintln!("coral: bluetooth is off: {error}");
        }
        let _ = updates.send(Status::default());
    });
    Control(sender)
}

/// Forwards signals and calls on the agent. It never waits, so the replies to
/// our own calls keep arriving.
fn watch(connection: &Connection, sender: Sender<Message>) -> zbus::Result<()> {
    let changes = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SERVICE)?
        .build();
    let restarts = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg(0, SERVICE)?
        .build();
    let messages = MessageIterator::from(connection);
    let bus = DBusProxy::new(connection)?;
    bus.add_match_rule(changes)?;
    bus.add_match_rule(restarts)?;
    thread::spawn(move || {
        for message in messages {
            let Ok(message) = message else {
                break;
            };
            let header = message.header();
            let forwarded = match message.message_type() {
                Type::Signal => {
                    let member = header.member().map(|member| member.as_str());
                    match member {
                        Some("NameOwnerChanged") => Message::Restarted,
                        Some("NameAcquired") => continue,
                        _ => Message::Changed,
                    }
                }
                Type::MethodCall => {
                    let interface = header.interface().map(|name| name.as_str());
                    if interface != Some(AGENT) {
                        continue;
                    }
                    drop(header);
                    Message::Agent(message)
                }
                _ => continue,
            };
            if sender.send(forwarded).is_err() {
                return;
            }
        }
        let _ = sender.send(Message::Lost);
    });
    Ok(())
}

struct Service {
    connection: Connection,
    sender: Sender<Message>,
    listing: bool,
    /// We asked BlueZ to search, which lasts until we ask it to stop.
    discovering: bool,
    busy: Vec<(String, Doing)>,
    failed: Option<(String, Failure)>,
    refused: bool,
    prompt: Option<Prompt>,
    /// The agent call that the prompt has yet to answer.
    call: Option<zbus::Message>,
    /// The pairing that was given up, whose error is expected.
    cancelled: Option<String>,
}

fn serve(
    updates: &channel::Sender<Status>,
    events: Sender<Message>,
    messages: Receiver<Message>,
) -> zbus::Result<()> {
    let connection = Connection::system()?;
    watch(&connection, events.clone())?;
    let mut service = Service {
        connection,
        sender: events,
        listing: false,
        discovering: false,
        busy: Vec::new(),
        failed: None,
        refused: false,
        prompt: None,
        call: None,
        cancelled: None,
    };
    let mut shown = Status::default();
    let mut next = Some(Message::Changed);
    while let Some(first) = next {
        for message in iter::once(first).chain(messages.try_iter()) {
            if matches!(message, Message::Lost) {
                return Ok(());
            }
            if let Err(error) = service.handle(message) {
                eprintln!("coral: bluetooth: {error}");
            }
        }
        let (adapter, mut status) = service.read().unwrap_or_default();
        service.search(adapter.as_deref(), status.adapter);
        if status.adapter.is_some() {
            status.prompt.clone_from(&service.prompt);
            status.busy.clone_from(&service.busy);
            status.failed.clone_from(&service.failed);
            status.refused = service.refused;
        }
        if status != shown {
            shown = status.clone();
            if updates.send(status).is_err() {
                break;
            }
        }
        next = messages.recv().ok();
    }
    Ok(())
}

impl Service {
    fn handle(&mut self, message: Message) -> zbus::Result<()> {
        match message {
            Message::Changed | Message::Lost => {}
            Message::Restarted => {
                self.discovering = false;
                self.prompt = None;
                self.call = None;
            }
            Message::List(open) => {
                self.listing = open;
                if !open {
                    self.failed = None;
                    self.refused = false;
                    // A code can no longer be seen or answered.
                    self.cancel()?;
                }
            }
            Message::Power(on) => {
                if !on {
                    self.cancel()?;
                }
                let adapter = self.read()?.0;
                if let Some(adapter) = adapter {
                    let done = set(&self.connection, &adapter, ADAPTER, "Powered", on);
                    self.refused = done.is_err();
                    done?;
                }
            }
            Message::Pair(path) => {
                // One pairing at a time, as there is one prompt.
                if self.pairing().is_none() && !self.is_busy(&path) {
                    self.begin(path.clone(), Doing::Pairing);
                    let (connection, sender) = (self.connection.clone(), self.sender.clone());
                    thread::spawn(move || pair(&connection, path, &sender));
                }
            }
            Message::Connect(path) => self.ask(path, Doing::Connecting, "Connect"),
            Message::Disconnect(path) => self.ask(path, Doing::Disconnecting, "Disconnect"),
            Message::Forget(path) => {
                self.failed = None;
                if let Some(adapter) = self.read()?.0 {
                    let device = ObjectPath::try_from(path.as_str())?;
                    self.connection.call_method(
                        Some(SERVICE),
                        adapter.as_str(),
                        Some(ADAPTER),
                        "RemoveDevice",
                        &(device,),
                    )?;
                }
            }
            Message::Confirm => {
                if matches!(
                    self.prompt,
                    Some(Prompt {
                        ask: Ask::Confirm(_),
                        ..
                    })
                ) {
                    self.prompt = None;
                    if let Some(call) = self.call.take() {
                        self.connection.reply(&call.header(), &())?;
                    }
                }
            }
            Message::Pin(pin) => {
                let Some(Prompt {
                    ask: Ask::Pin { digits },
                    ..
                }) = self.prompt
                else {
                    return Ok(());
                };
                self.prompt = None;
                let Some(call) = self.call.take() else {
                    return Ok(());
                };
                if !digits {
                    self.connection.reply(&call.header(), &pin)?;
                } else if let Some(key) = pin.parse::<u32>().ok().filter(|&key| key <= PASSKEY) {
                    self.connection.reply(&call.header(), &key)?;
                } else {
                    self.connection.reply_error(&call.header(), REJECTED, &())?;
                }
            }
            Message::Cancel => self.cancel()?,
            Message::Agent(call) => self.agent(call)?,
            Message::Paired(path) => {
                self.prompt = None;
                self.call = None;
                for busy in self.busy.iter_mut().filter(|busy| busy.0 == path) {
                    busy.1 = Doing::Connecting;
                }
            }
            Message::Done(path, doing, error) => {
                self.busy.retain(|busy| busy.0 != path);
                if self.prompt.as_ref().is_some_and(|p| p.device == path) {
                    self.prompt = None;
                    self.call = None;
                }
                let cancelled = self.cancelled.take_if(|given_up| *given_up == path);
                if let Some(error) = error.filter(|_| cancelled.is_none()) {
                    eprintln!("coral: bluetooth: {error}");
                    let why = match doing {
                        Doing::Pairing if error.contains("Authentication") => Failure::Refused,
                        Doing::Pairing => Failure::Pair,
                        Doing::Connecting => Failure::Connect,
                        Doing::Disconnecting => Failure::Disconnect,
                    };
                    self.failed = Some((path, why));
                }
            }
        }
        Ok(())
    }

    fn is_busy(&self, path: &str) -> bool {
        self.busy.iter().any(|busy| busy.0 == path)
    }

    fn pairing(&self) -> Option<&str> {
        let busy = self.busy.iter().find(|busy| busy.1 == Doing::Pairing)?;
        Some(&busy.0)
    }

    fn begin(&mut self, path: String, doing: Doing) {
        self.failed = None;
        self.cancelled = None;
        self.busy.push((path, doing));
    }

    /// Calls a slow method of a device from its own thread.
    fn ask(&mut self, path: String, doing: Doing, method: &'static str) {
        if self.is_busy(&path) {
            return;
        }
        self.begin(path.clone(), doing);
        let (connection, sender) = (self.connection.clone(), self.sender.clone());
        thread::spawn(move || {
            let error = failure(call(&connection, &path, method));
            let _ = sender.send(Message::Done(path, doing, error));
        });
    }

    fn cancel(&mut self) -> zbus::Result<()> {
        let Some(path) = self.pairing().map(str::to_string) else {
            return Ok(());
        };
        self.prompt = None;
        if let Some(asked) = self.call.take() {
            self.connection
                .reply_error(&asked.header(), CANCELED, &())?;
        }
        self.cancelled = Some(path.clone());
        call(&self.connection, &path, "CancelPairing")
    }

    /// Answers BlueZ, or keeps the call until the user does.
    fn agent(&mut self, message: zbus::Message) -> zbus::Result<()> {
        let header = message.header();
        // Only BlueZ may ask.
        let owner: String = self
            .connection
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "GetNameOwner",
                &(SERVICE,),
            )?
            .body()
            .deserialize()?;
        if header.sender().map(|sender| sender.as_str()) != Some(owner.as_str()) {
            return self.connection.reply_error(&header, REJECTED, &());
        }
        let member = header.member().map(|member| member.as_str());
        let body = message.body();
        let (device, ask, answer_later) = match member {
            Some("RequestConfirmation") => {
                let (device, key): (OwnedObjectPath, u32) = body.deserialize()?;
                (device, Ask::Confirm(format!("{key:06}")), true)
            }
            Some("RequestPinCode") => {
                let device: OwnedObjectPath = body.deserialize()?;
                (device, Ask::Pin { digits: false }, true)
            }
            Some("RequestPasskey") => {
                let device: OwnedObjectPath = body.deserialize()?;
                (device, Ask::Pin { digits: true }, true)
            }
            Some("DisplayPasskey") => {
                let (device, key, _): (OwnedObjectPath, u32, u16) = body.deserialize()?;
                (device, Ask::Show(format!("{key:06}")), false)
            }
            Some("DisplayPinCode") => {
                let (device, pin): (OwnedObjectPath, String) = body.deserialize()?;
                (device, Ask::Show(pin), false)
            }
            // Pairing that needs no code, which the click already allowed.
            Some("RequestAuthorization") => {
                let device: OwnedObjectPath = body.deserialize()?;
                return if self.pairing() == Some(device.as_str()) {
                    self.connection.reply(&header, &())
                } else {
                    self.connection.reply_error(&header, REJECTED, &())
                };
            }
            Some("AuthorizeService") => {
                let (device, _): (OwnedObjectPath, String) = body.deserialize()?;
                return if self.is_busy(device.as_str()) {
                    self.connection.reply(&header, &())
                } else {
                    self.connection.reply_error(&header, REJECTED, &())
                };
            }
            Some("Cancel") => {
                self.prompt = None;
                self.call = None;
                return self.connection.reply(&header, &());
            }
            _ => return self.connection.reply(&header, &()),
        };
        if self.pairing() != Some(device.as_str()) {
            return self.connection.reply_error(&header, REJECTED, &());
        }
        self.prompt = Some(Prompt {
            device: device.as_str().into(),
            ask,
        });
        if answer_later {
            drop(header);
            self.call = Some(message);
            Ok(())
        } else {
            self.connection.reply(&header, &())
        }
    }

    /// The adapter's path, and what there is to show.
    fn read(&self) -> zbus::Result<(Option<String>, Status)> {
        let objects: Objects = self
            .connection
            .call_method(
                Some(SERVICE),
                "/",
                Some("org.freedesktop.DBus.ObjectManager"),
                "GetManagedObjects",
                &(),
            )?
            .body()
            .deserialize()?;
        let mut status = Status::default();
        // The first adapter, on the rare machine with several.
        let adapter = objects
            .iter()
            .filter_map(|(path, interfaces)| Some((path.as_str(), interfaces.get(ADAPTER)?)))
            .min_by_key(|(path, _)| *path);
        let Some((adapter, properties)) = adapter else {
            return Ok((None, status));
        };
        status.adapter = Some(Adapter {
            powered: property(properties, "Powered").unwrap_or(false),
            blocked: property::<String>(properties, "PowerState")
                .is_some_and(|state| state == "off-blocked"),
        });
        let under = format!("{adapter}/");
        status.devices = objects
            .iter()
            .filter(|(path, _)| path.as_str().starts_with(&under))
            .filter_map(|(path, interfaces)| {
                let device = interfaces.get(DEVICE)?;
                let flag = |name| property::<bool>(device, name).unwrap_or(false);
                let paired = flag("Paired");
                let connected = flag("Connected");
                let busy = self.is_busy(path.as_str());
                // Those nearby are listed only while searching, and only
                // once they have said their name.
                let nearby = self.listing && device.contains_key("Name");
                if flag("Blocked") || !(paired || connected || busy || nearby) {
                    return None;
                }
                let battery = interfaces
                    .get(BATTERY)
                    .and_then(|battery| property::<u8>(battery, "Percentage"));
                Some(Device {
                    path: path.as_str().into(),
                    name: property(device, "Alias").unwrap_or_default(),
                    kind: kind(&property::<String>(device, "Icon").unwrap_or_default()),
                    paired,
                    connected,
                    battery: battery.filter(|_| connected),
                })
            })
            .collect();
        status.devices.sort_by_cached_key(|device| {
            (
                !device.connected,
                !device.paired,
                device.name.to_lowercase(),
                device.path.clone(),
            )
        });
        Ok((Some(adapter.into()), status))
    }

    /// Searches while the list is open, and pauses while connecting, which a
    /// search can disturb.
    fn search(&mut self, path: Option<&str>, adapter: Option<Adapter>) {
        let powered = adapter.is_some_and(|adapter| adapter.powered);
        // Turning off ends a search by itself.
        self.discovering &= powered;
        let slow = |busy: &(String, Doing)| busy.1 != Doing::Disconnecting;
        let wanted = self.listing && powered && !self.busy.iter().any(slow);
        let Some(path) = path.filter(|_| wanted != self.discovering) else {
            return;
        };
        let method = if wanted {
            "StartDiscovery"
        } else {
            "StopDiscovery"
        };
        let done = self
            .connection
            .call_method(Some(SERVICE), path, Some(ADAPTER), method, &());
        // A start that fails is tried again at the next change.
        self.discovering = wanted && done.is_ok();
        if let Err(error) = done {
            eprintln!("coral: bluetooth: {error}");
        }
    }
}

type Properties = HashMap<String, OwnedValue>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

fn property<T: TryFrom<OwnedValue>>(properties: &Properties, name: &str) -> Option<T> {
    properties.get(name)?.try_clone().ok()?.try_into().ok()
}

/// BlueZ names a device's icon after its class.
fn kind(icon: &str) -> Kind {
    match icon {
        "audio-headset" | "audio-headphones" => Kind::Headphones,
        "audio-card" => Kind::Speaker,
        "input-keyboard" => Kind::Keyboard,
        "input-mouse" | "input-tablet" => Kind::Mouse,
        "input-gaming" => Kind::Controller,
        "phone" => Kind::Phone,
        "computer" => Kind::Computer,
        _ => Kind::Other,
    }
}

fn set(
    connection: &Connection,
    path: &str,
    interface: &str,
    name: &str,
    value: bool,
) -> zbus::Result<()> {
    connection.call_method(
        Some(SERVICE),
        path,
        Some("org.freedesktop.DBus.Properties"),
        "Set",
        &(interface, name, Value::from(value)),
    )?;
    Ok(())
}

/// Calls a method of a device that takes and returns nothing.
fn call(connection: &Connection, path: &str, method: &str) -> zbus::Result<()> {
    connection.call_method(Some(SERVICE), path, Some(DEVICE), method, &())?;
    Ok(())
}

/// The name of what went wrong.
fn failure(done: zbus::Result<()>) -> Option<String> {
    match done {
        Ok(()) => None,
        Err(zbus::Error::MethodError(name, ..)) => Some(name.as_str().into()),
        Err(error) => Some(error.to_string()),
    }
}

/// Makes Coral the agent for the pairing it is about to start.
fn register(connection: &Connection) -> zbus::Result<()> {
    let path = ObjectPath::try_from(AGENT_PATH)?;
    let done = connection.call_method(
        Some(SERVICE),
        "/org/bluez",
        Some("org.bluez.AgentManager1"),
        "RegisterAgent",
        &(path, "KeyboardDisplay"),
    );
    match done {
        Err(zbus::Error::MethodError(name, ..)) if name.as_str() == EXISTS => Ok(()),
        done => done.map(|_| ()),
    }
}

/// Pairs, trusts so that it can reconnect by itself, and connects.
fn pair(connection: &Connection, path: String, sender: &Sender<Message>) {
    let paired = register(connection).and_then(|()| call(connection, &path, "Pair"));
    if let Some(error) = failure(paired).filter(|error| error != EXISTS) {
        let _ = sender.send(Message::Done(path, Doing::Pairing, Some(error)));
        return;
    }
    if let Err(error) = set(connection, &path, DEVICE, "Trusted", true) {
        eprintln!("coral: bluetooth: {error}");
    }
    let _ = sender.send(Message::Paired(path.clone()));
    let error = failure(call(connection, &path, "Connect"));
    let _ = sender.send(Message::Done(path, Doing::Connecting, error));
}
