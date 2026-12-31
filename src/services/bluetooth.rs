//! Bluetooth through BlueZ, with Coral as the pairing agent.

use std::{
    collections::HashMap,
    iter,
    path::PathBuf,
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

use super::obex;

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
    /// The names of all adapters, and which one is shown.
    pub adapters: Vec<String>,
    pub chosen: usize,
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
    /// The file being sent or received, or how the last one ended.
    pub transfer: Option<Transfer>,
    /// The device to pick a file for, where the system has no file chooser.
    pub browse: Option<String>,
}

#[derive(Clone, PartialEq)]
pub struct Transfer {
    pub device: String,
    pub sending: bool,
    pub stage: Stage,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Stage {
    Choosing,
    /// Percent moved.
    Moving(u8),
    Done,
    Failed,
}

impl Transfer {
    pub fn running(&self) -> bool {
        matches!(self.stage, Stage::Choosing | Stage::Moving(_))
    }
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
    pub address: String,
    /// It may connect without being asked about.
    pub trusted: bool,
    /// Signal strength in dBm, known only while it is being found.
    pub signal: Option<i16>,
    pub services: Vec<&'static str>,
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
    Forget,
}

#[derive(Clone, PartialEq)]
pub struct Prompt {
    pub device: String,
    pub ask: Ask,
}

#[derive(Clone, PartialEq)]
pub enum Ask {
    /// Whether another device may pair, where there is no code.
    Allow,
    /// Whether to take the file of this name.
    Receive(String),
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
    Rename(String, String),
    Trust(String, bool),
    NextAdapter,
    Send(String, Option<PathBuf>),
    StopTransfer,
    File(obex::Event),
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

    pub fn rename(&self, path: String, name: String) {
        self.send(Message::Rename(path, name));
    }

    pub fn trust(&self, path: String, trusted: bool) {
        self.send(Message::Trust(path, trusted));
    }

    pub fn next_adapter(&self) {
        self.send(Message::NextAdapter);
    }

    /// Without a file, the system is asked for one.
    pub fn send_file(&self, path: String, file: Option<PathBuf>) {
        self.send(Message::Send(path, file));
    }

    pub fn stop_transfer(&self) {
        self.send(Message::StopTransfer);
    }

    /// The shown code matches, or the device may pair.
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
    /// The adapter we asked to search, which lasts until we ask it to stop.
    discovering: Option<String>,
    /// The adapter we made discoverable.
    visible: Option<String>,
    /// The adapter picked in the list.
    chosen: Option<String>,
    /// The device that started pairing from its side.
    incoming: Option<String>,
    transfer: Option<Transfer>,
    stop: Option<obex::Stop>,
    /// The answer that an offered file waits for.
    offer: Option<Sender<bool>>,
    /// Whether files can be received.
    hearing: bool,
    browse: Option<String>,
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
        discovering: None,
        visible: None,
        chosen: None,
        incoming: None,
        transfer: None,
        stop: None,
        offer: None,
        hearing: false,
        browse: None,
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
        service.trust_incoming(&status.devices);
        if status.adapter.is_some() {
            status.prompt.clone_from(&service.prompt);
            status.busy.clone_from(&service.busy);
            status.failed.clone_from(&service.failed);
            status.refused = service.refused;
            status.transfer.clone_from(&service.transfer);
            status.browse.clone_from(&service.browse);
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
                self.discovering = None;
                self.visible = None;
                self.incoming = None;
                self.prompt = None;
                self.call = None;
            }
            Message::List(open) => {
                self.listing = open;
                if open && !self.hearing {
                    self.hearing = true;
                    obex::receive(self.report());
                }
                if !open {
                    self.browse = None;
                    self.transfer.take_if(|transfer| !transfer.running());
                    self.failed = None;
                    self.refused = false;
                    // A code can no longer be seen or answered.
                    self.cancel()?;
                    self.incoming = None;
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
                    let done = self.connection.call_method(
                        Some(SERVICE),
                        adapter.as_str(),
                        Some(ADAPTER),
                        "RemoveDevice",
                        &(device,),
                    );
                    if let Err(error) = done {
                        self.failed = Some((path, Failure::Forget));
                        return Err(error);
                    }
                }
            }
            Message::Rename(path, name) => {
                set(&self.connection, &path, DEVICE, "Alias", name.as_str())?;
            }
            Message::Trust(path, trusted) => {
                set(&self.connection, &path, DEVICE, "Trusted", trusted)?;
            }
            Message::NextAdapter => {
                let paths = adapters(&self.objects()?);
                let current = self.read()?.0;
                let at = paths.iter().position(|path| Some(path) == current.as_ref());
                if let Some(at) = at {
                    self.cancel()?;
                    self.failed = None;
                    self.refused = false;
                    self.chosen = paths.get((at + 1) % paths.len()).cloned();
                }
            }
            Message::Send(path, file) => self.send_file(path, file)?,
            Message::StopTransfer => {
                if let Some(stop) = self.stop.take() {
                    stop.stop();
                }
                self.transfer = None;
            }
            Message::File(event) => self.file(event)?,
            Message::Confirm => {
                if let Some(answer) = self.offer.take() {
                    if let Some(prompt) = self.prompt.take() {
                        self.transfer = Some(Transfer {
                            device: prompt.device,
                            sending: false,
                            stage: Stage::Moving(0),
                        });
                        let _ = answer.send(true);
                    }
                } else if matches!(
                    self.prompt,
                    Some(Prompt {
                        ask: Ask::Confirm(_) | Ask::Allow,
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
            // Turns down what another device asked for.
            if self.prompt.take().is_some() {
                self.incoming = None;
            }
            // Dropping the answer turns an offered file down.
            self.offer = None;
            if let Some(asked) = self.call.take() {
                self.connection
                    .reply_error(&asked.header(), REJECTED, &())?;
            }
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
            // Pairing that needs no code, which a click here already allowed.
            Some("RequestAuthorization") => {
                let device: OwnedObjectPath = body.deserialize()?;
                if self.pairing() == Some(device.as_str()) {
                    return self.connection.reply(&header, &());
                }
                (device, Ask::Allow, true)
            }
            Some("AuthorizeService") => {
                let (device, _): (OwnedObjectPath, String) = body.deserialize()?;
                let expected = self.incoming.as_deref() == Some(device.as_str());
                return if expected || self.is_busy(device.as_str()) {
                    self.connection.reply(&header, &())
                } else {
                    self.connection.reply_error(&header, REJECTED, &())
                };
            }
            Some("Cancel") => {
                self.prompt = None;
                self.call = None;
                self.incoming = None;
                return self.connection.reply(&header, &());
            }
            _ => return self.connection.reply(&header, &()),
        };
        if self.pairing() != Some(device.as_str()) {
            // Another device may ask only while the list is open to answer it.
            let free = self.pairing().is_none()
                && self
                    .prompt
                    .as_ref()
                    .is_none_or(|prompt| prompt.device == device.as_str());
            if !self.listing || !free {
                return self.connection.reply_error(&header, REJECTED, &());
            }
            self.incoming = Some(device.as_str().into());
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

    fn report(&self) -> impl Fn(obex::Event) + Clone + Send + 'static {
        let sender = self.sender.clone();
        move |event| {
            let _ = sender.send(Message::File(event));
        }
    }

    fn send_file(&mut self, path: String, file: Option<PathBuf>) -> zbus::Result<()> {
        if self.transfer.as_ref().is_some_and(Transfer::running) {
            return Ok(());
        }
        let (Some(adapter), status) = self.read()? else {
            return Ok(());
        };
        let Some(device) = status.devices.iter().find(|device| device.path == path) else {
            return Ok(());
        };
        let source = self
            .objects()?
            .iter()
            .find(|(at, _)| at.as_str() == adapter)
            .and_then(|(_, interfaces)| property(interfaces.get(ADAPTER)?, "Address"))
            .unwrap_or_default();
        self.browse = None;
        self.transfer = Some(Transfer {
            device: path,
            sending: true,
            stage: Stage::Choosing,
        });
        obex::send(source, device.address.clone(), file, self.report());
        Ok(())
    }

    fn file(&mut self, event: obex::Event) -> zbus::Result<()> {
        let running = self.transfer.as_mut().filter(|transfer| transfer.running());
        match (event, running) {
            (obex::Event::Started(stop), Some(transfer)) => {
                transfer.stage = Stage::Moving(0);
                self.stop = Some(stop);
            }
            (obex::Event::Progress(percent), Some(transfer)) => {
                transfer.stage = Stage::Moving(percent);
            }
            (obex::Event::Ended(whole), Some(transfer)) => {
                transfer.stage = if whole { Stage::Done } else { Stage::Failed };
                self.stop = None;
            }
            (obex::Event::Dropped, Some(_)) => self.transfer = None,
            (obex::Event::NoChooser, Some(transfer)) => {
                if self.listing {
                    self.browse = Some(transfer.device.clone());
                    self.transfer = None;
                } else {
                    transfer.stage = Stage::Failed;
                }
            }
            (
                obex::Event::Offer {
                    address,
                    name,
                    answer,
                },
                None,
            ) => {
                // Only paired devices, one question at a time, and only while
                // the list is open to answer it.
                if !self.listing || self.prompt.is_some() || self.pairing().is_some() {
                    return Ok(());
                }
                let devices = self.read()?.1.devices;
                let from = devices
                    .into_iter()
                    .find(|device| device.paired && device.address == address);
                if let Some(device) = from {
                    self.prompt = Some(Prompt {
                        device: device.path,
                        ask: Ask::Receive(name),
                    });
                    self.offer = Some(answer);
                }
            }
            (obex::Event::Deaf, _) => self.hearing = false,
            _ => {}
        }
        Ok(())
    }

    /// Trusts a device that paired from its side, so that it can reconnect.
    fn trust_incoming(&mut self, devices: &[Device]) {
        // Its question is still open.
        if self.call.is_some() {
            return;
        }
        let paired = |path: &mut String| devices.iter().any(|d| d.paired && d.path == *path);
        let Some(path) = self.incoming.take_if(paired) else {
            return;
        };
        self.prompt = None;
        if let Err(error) = set(&self.connection, &path, DEVICE, "Trusted", true) {
            eprintln!("coral: bluetooth: {error}");
        }
    }

    fn objects(&self) -> zbus::Result<Objects> {
        self.connection
            .call_method(
                Some(SERVICE),
                "/",
                Some("org.freedesktop.DBus.ObjectManager"),
                "GetManagedObjects",
                &(),
            )?
            .body()
            .deserialize()
    }

    /// The shown adapter's path, and what there is to show.
    fn read(&self) -> zbus::Result<(Option<String>, Status)> {
        let objects = self.objects()?;
        let mut status = Status::default();
        let paths = adapters(&objects);
        status.chosen = paths
            .iter()
            .position(|path| Some(path) == self.chosen.as_ref())
            .unwrap_or(0);
        let found = |path: &String| {
            let (path, interfaces) = objects.iter().find(|(at, _)| at.as_str() == path)?;
            Some((path.as_str(), interfaces.get(ADAPTER)?))
        };
        status.adapters = paths
            .iter()
            .filter_map(found)
            .map(|(_, properties)| property(properties, "Alias").unwrap_or_default())
            .collect();
        let Some((adapter, properties)) = paths.get(status.chosen).and_then(found) else {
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
                    address: property(device, "Address").unwrap_or_default(),
                    trusted: flag("Trusted"),
                    signal: property(device, "RSSI"),
                    services: services(
                        &property::<Vec<String>>(device, "UUIDs").unwrap_or_default(),
                    ),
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

    /// Searches and can be found while the list is open. Searching pauses
    /// while connecting, which it can disturb.
    fn search(&mut self, path: Option<&str>, adapter: Option<Adapter>) {
        let powered = adapter.is_some_and(|adapter| adapter.powered);
        // Turning off ends a search by itself.
        if !powered && self.discovering.as_deref() == path {
            self.discovering = None;
        }
        let open = path.filter(|_| self.listing && powered);
        self.show(open);
        let slow = |busy: &(String, Doing)| busy.1 != Doing::Disconnecting;
        let moving = self.transfer.as_ref().is_some_and(Transfer::running);
        let wanted = open.filter(|_| !moving && !self.busy.iter().any(slow));
        if self.discovering.as_deref() == wanted {
            return;
        }
        if let Some(old) = self.discovering.take() {
            self.discover(&old, "StopDiscovery");
        }
        // A start that fails is tried again at the next change.
        if let Some(new) = wanted.filter(|new| self.discover(new, "StartDiscovery")) {
            self.discovering = Some(new.into());
        }
    }

    /// Returns whether it worked.
    fn discover(&self, path: &str, method: &str) -> bool {
        let done = self
            .connection
            .call_method(Some(SERVICE), path, Some(ADAPTER), method, &());
        if let Err(error) = &done {
            eprintln!("coral: bluetooth: {error}");
        }
        done.is_ok()
    }

    /// Lets other devices find and pair with the `wanted` adapter.
    fn show(&mut self, wanted: Option<&str>) {
        if self.visible.as_deref() == wanted {
            return;
        }
        if let Some(old) = self.visible.take() {
            if let Err(error) = set(&self.connection, &old, ADAPTER, "Discoverable", false) {
                eprintln!("coral: bluetooth: {error}");
            }
        }
        let Some(path) = wanted else {
            return;
        };
        let done = register(&self.connection)
            .and_then(|()| set(&self.connection, path, ADAPTER, "Discoverable", true));
        match done {
            Ok(()) => self.visible = Some(path.into()),
            Err(error) => eprintln!("coral: bluetooth: {error}"),
        }
    }
}

type Properties = HashMap<String, OwnedValue>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

fn property<T: TryFrom<OwnedValue>>(properties: &Properties, name: &str) -> Option<T> {
    properties.get(name)?.try_clone().ok()?.try_into().ok()
}

/// The paths of all adapters, in order.
fn adapters(objects: &Objects) -> Vec<String> {
    let mut paths: Vec<String> = objects
        .iter()
        .filter(|(_, interfaces)| interfaces.contains_key(ADAPTER))
        .map(|(path, _)| path.as_str().into())
        .collect();
    paths.sort();
    paths
}

/// What a device offers, from the start of its service numbers.
fn services(uuids: &[String]) -> Vec<&'static str> {
    const KNOWN: [(&str, &[&str]); 5] = [
        ("Audio", &["0000110a", "0000110b"]),
        ("Calls", &["00001108", "0000111e"]),
        ("Input", &["00001124", "00001812"]),
        ("Files", &["00001105", "00001106"]),
        ("Network", &["00001115", "00001116"]),
    ];
    let offers = |starts: &[&str]| {
        uuids
            .iter()
            .any(|uuid| starts.iter().any(|start| uuid.starts_with(start)))
    };
    KNOWN
        .iter()
        .filter(|(_, starts)| offers(starts))
        .map(|(name, _)| *name)
        .collect()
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

fn set<'a>(
    connection: &Connection,
    path: &str,
    interface: &str,
    name: &str,
    value: impl Into<Value<'a>>,
) -> zbus::Result<()> {
    connection.call_method(
        Some(SERVICE),
        path,
        Some("org.freedesktop.DBus.Properties"),
        "Set",
        &(interface, name, value.into()),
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

/// Makes Coral the agent that pairing asks.
fn register(connection: &Connection) -> zbus::Result<()> {
    let path = ObjectPath::try_from(AGENT_PATH)?;
    let done = connection.call_method(
        Some(SERVICE),
        "/org/bluez",
        Some("org.bluez.AgentManager1"),
        "RegisterAgent",
        &(path, "KeyboardDisplay"),
    );
    let registered = match done {
        Err(zbus::Error::MethodError(name, ..)) if name.as_str() == EXISTS => Ok(()),
        done => done.map(|_| ()),
    };
    registered?;
    // So that it is asked when another device starts pairing.
    connection.call_method(
        Some(SERVICE),
        "/org/bluez",
        Some("org.bluez.AgentManager1"),
        "RequestDefaultAgent",
        &(ObjectPath::try_from(AGENT_PATH)?,),
    )?;
    Ok(())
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
