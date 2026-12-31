use std::{
    cmp::Reverse,
    collections::HashMap,
    fs, iter,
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

const SERVICE: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
const WIRELESS: &str = "802-11-wireless";
const WIFI_DEVICE: u32 = 2;
const PRIVACY: u32 = 1;
const ENTERPRISE: u32 = 0x200;
const SAE: u32 = 0x400;
const PORTAL: u32 = 2;
const LIMITED: u32 = 3;
const SIGNAL_BAND: u8 = 34;
const UNAVAILABLE: u32 = 20;
const ACTIVATED: u32 = 100;
const FAILED: u32 = 120;
const NO_SECRETS: u32 = 7;
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";

#[derive(Clone, Default, PartialEq)]
pub struct Status {
    pub connection: Network,
    pub wifi: Option<Wifi>,
    pub link: Option<Link>,
    /// The network being connected to.
    pub joining: Option<Vec<u8>>,
    /// The last one that could not be, until the list is closed.
    pub failed: Option<(Vec<u8>, Failure)>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Failure {
    Password,
    Other,
}

#[derive(Clone, PartialEq)]
pub struct Link {
    pub interface: String,
    pub address: Option<String>,
    pub router: Option<String>,
}

#[derive(Clone, PartialEq)]
pub struct Wifi {
    pub enabled: bool,
    /// Held off by a hardware switch.
    pub blocked: bool,
    /// Of the Wi-Fi device, which may not be the primary one.
    pub link: Option<Link>,
    pub stations: Vec<Station>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Security {
    Open,
    Wep,
    Wpa,
    Wpa2,
    Wpa3,
    Enterprise,
}

#[derive(Clone, PartialEq)]
pub struct Station {
    pub ssid: Vec<u8>,
    pub signal: u8,
    pub security: Security,
    pub saved: bool,
    pub current: bool,
}

#[derive(Clone, Default, PartialEq)]
pub enum Network {
    #[default]
    Unavailable,
    Offline,
    Connecting,
    Connected {
        name: String,
        signal: Option<u8>,
        internet: Internet,
    },
}

#[derive(Clone, Copy, PartialEq)]
pub enum Internet {
    Reachable,
    SignInNeeded,
    Unreachable,
}

type Properties = HashMap<String, OwnedValue>;
type Saved = HashMap<Vec<u8>, OwnedObjectPath>;

struct AccessPoint {
    path: OwnedObjectPath,
    station: Station,
}

enum Message {
    Changed,
    Lost,
    List(bool),
    Connect(Vec<u8>, Option<String>),
    Wifi(bool),
    Disconnect,
    Forget(Vec<u8>),
    /// A device's new state, and why.
    Device(OwnedObjectPath, u32, u32),
}

/// A connection that was asked for and has not finished.
struct Joining {
    ssid: Vec<u8>,
    device: OwnedObjectPath,
    /// The profile made for it, removed again if it does not work.
    added: Option<OwnedObjectPath>,
}

pub struct Control(Sender<Message>);

impl Control {
    pub fn list(&self, open: bool) {
        let _ = self.0.send(Message::List(open));
    }

    pub fn connect(&self, ssid: Vec<u8>, password: Option<String>) {
        let _ = self.0.send(Message::Connect(ssid, password));
    }

    pub fn forget(&self, ssid: Vec<u8>) {
        let _ = self.0.send(Message::Forget(ssid));
    }

    pub fn disconnect(&self) {
        let _ = self.0.send(Message::Disconnect);
    }

    pub fn set_wifi(&self, enabled: bool) {
        let _ = self.0.send(Message::Wifi(enabled));
    }
}

pub fn start(updates: channel::Sender<Status>) -> Control {
    let (sender, messages) = mpsc::channel();
    let events = sender.clone();
    thread::spawn(move || {
        if let Err(error) = serve(&updates, events, messages) {
            eprintln!("coral: network is off: {error}");
        }
        let _ = updates.send(Status::default());
    });
    Control(sender)
}

fn watch(sender: Sender<Message>) -> zbus::Result<()> {
    let events = Connection::system()?;
    let changes = MatchRule::builder()
        .msg_type(Type::Signal)
        .path_namespace(ROOT)?
        .build();
    let restarts = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg(0, SERVICE)?
        .build();
    let messages = MessageIterator::from(&events);
    let bus = DBusProxy::new(&events)?;
    bus.add_match_rule(changes)?;
    bus.add_match_rule(restarts)?;
    thread::spawn(move || {
        for message in messages {
            let Ok(message) = message else {
                break;
            };
            if message.message_type() != Type::Signal {
                continue;
            }
            let change = device_state(&message).unwrap_or(Message::Changed);
            if sender.send(change).is_err() {
                return;
            }
        }
        let _ = sender.send(Message::Lost);
    });
    Ok(())
}

fn device_state(message: &zbus::Message) -> Option<Message> {
    let header = message.header();
    if header.interface()?.as_str() != DEVICE || header.member()?.as_str() != "StateChanged" {
        return None;
    }
    let (state, _, reason): (u32, u32, u32) = message.body().deserialize().ok()?;
    Some(Message::Device(
        header.path()?.clone().into(),
        state,
        reason,
    ))
}

/// Gives up on a connection, with any profile made for it.
fn abandon(connection: &Connection, joining: &mut Option<Joining>) {
    if let Some(profile) = joining.take().and_then(|joining| joining.added) {
        if let Err(error) = delete(connection, &profile) {
            eprintln!("coral: network: {error}");
        }
    }
}

fn serve(
    updates: &channel::Sender<Status>,
    events: Sender<Message>,
    messages: Receiver<Message>,
) -> zbus::Result<()> {
    watch(events)?;
    let connection = Connection::system()?;
    let mut shown = Status::default();
    let mut listing = false;
    let mut joining: Option<Joining> = None;
    let mut failed = None;
    let mut next = Some(Message::Changed);
    while let Some(first) = next {
        for message in iter::once(first).chain(messages.try_iter()) {
            let done = match message {
                Message::Changed => Ok(()),
                Message::Lost => return Ok(()),
                Message::List(open) => {
                    listing = open;
                    if open {
                        let _ = scan(&connection);
                    } else {
                        failed = None;
                    }
                    Ok(())
                }
                Message::Connect(ssid, password) => {
                    abandon(&connection, &mut joining);
                    failed = None;
                    match connect(&connection, &ssid, password.as_deref()) {
                        Ok(started) => {
                            joining = Some(started);
                            Ok(())
                        }
                        Err(error) => {
                            failed = Some((ssid, Failure::Other));
                            Err(error)
                        }
                    }
                }
                Message::Wifi(enabled) => {
                    if !enabled {
                        abandon(&connection, &mut joining);
                    }
                    set_wifi(&connection, enabled)
                }
                Message::Disconnect => {
                    abandon(&connection, &mut joining);
                    disconnect(&connection)
                }
                Message::Forget(ssid) => {
                    if joining.as_ref().is_some_and(|joining| joining.ssid == ssid) {
                        joining = None;
                    }
                    failed = None;
                    forget(&connection, &ssid)
                }
                Message::Device(device, state, reason) => {
                    let ours = joining.as_ref().filter(|joining| joining.device == device);
                    if let Some(ssid) = ours.map(|joining| joining.ssid.clone()) {
                        match state {
                            ACTIVATED => joining = None,
                            UNAVAILABLE => abandon(&connection, &mut joining),
                            FAILED => {
                                let why = if reason == NO_SECRETS {
                                    Failure::Password
                                } else {
                                    Failure::Other
                                };
                                failed = Some((ssid, why));
                                abandon(&connection, &mut joining);
                            }
                            _ => {}
                        }
                    }
                    Ok(())
                }
            };
            if let Err(error) = done {
                eprintln!("coral: network: {error}");
            }
        }
        let mut status = read(&connection, listing).unwrap_or_default();
        if let (false, Some(wifi), Some(old)) = (listing, &mut status.wifi, &shown.wifi) {
            wifi.stations.clone_from(&old.stations);
        }
        status.joining = joining.as_ref().map(|joining| joining.ssid.clone());
        status.failed.clone_from(&failed);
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

fn properties(connection: &Connection, path: &str, interface: &str) -> zbus::Result<Properties> {
    connection
        .call_method(
            Some(SERVICE),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &(format!("{SERVICE}{interface}"),),
        )?
        .body()
        .deserialize()
}

fn property<T: TryFrom<OwnedValue>>(properties: &Properties, name: &str) -> Option<T> {
    properties.get(name)?.try_clone().ok()?.try_into().ok()
}

fn object(properties: &Properties, name: &str) -> Option<OwnedObjectPath> {
    property::<OwnedObjectPath>(properties, name).filter(|path| path.as_str() != "/")
}

fn current(connection: &Connection, manager: &Properties) -> zbus::Result<Network> {
    let Some(primary) = object(manager, "PrimaryConnection") else {
        let connecting = object(manager, "ActivatingConnection").is_some();
        return Ok(if connecting {
            Network::Connecting
        } else {
            Network::Offline
        });
    };
    let active = properties(connection, primary.as_str(), ".Connection.Active")?;
    let wireless = property::<String>(&active, "Type").is_some_and(|kind| kind == WIRELESS);
    let signal = object(&active, "SpecificObject")
        .filter(|_| wireless)
        .and_then(|path| properties(connection, path.as_str(), ".AccessPoint").ok())
        .and_then(|access_point| property::<u8>(&access_point, "Strength"));
    let internet = match property::<u32>(manager, "Connectivity") {
        Some(PORTAL) => Internet::SignInNeeded,
        Some(LIMITED) => Internet::Unreachable,
        _ => Internet::Reachable,
    };
    Ok(Network::Connected {
        name: property(&active, "Id").unwrap_or_default(),
        signal,
        internet,
    })
}

fn read(connection: &Connection, listing: bool) -> zbus::Result<Status> {
    let manager = properties(connection, ROOT, "")?;
    let hardware = property::<bool>(&manager, "WirelessHardwareEnabled").unwrap_or(false);
    let enabled = hardware && property::<bool>(&manager, "WirelessEnabled").unwrap_or(false);
    let wifi = wifi_device(connection, &manager).map(|device| Wifi {
        enabled,
        blocked: !hardware,
        link: link(connection, &device),
        stations: if listing && enabled {
            stations(connection, &device).unwrap_or_default()
        } else {
            Vec::new()
        },
    });
    Ok(Status {
        connection: current(connection, &manager)?,
        wifi,
        link: primary_device(connection, &manager).and_then(|device| link(connection, &device)),
        ..Status::default()
    })
}

fn wifi_device(connection: &Connection, manager: &Properties) -> Option<OwnedObjectPath> {
    property::<Vec<OwnedObjectPath>>(manager, "Devices")?
        .into_iter()
        .find(|path| {
            properties(connection, path.as_str(), ".Device")
                .is_ok_and(|device| property::<u32>(&device, "DeviceType") == Some(WIFI_DEVICE))
        })
}

fn access_points(
    connection: &Connection,
    device: &OwnedObjectPath,
    saved: &Saved,
) -> zbus::Result<Vec<AccessPoint>> {
    let wireless = properties(connection, device.as_str(), ".Device.Wireless")?;
    let active = object(&wireless, "ActiveAccessPoint");
    let paths = property::<Vec<OwnedObjectPath>>(&wireless, "AccessPoints").unwrap_or_default();
    Ok(paths
        .into_iter()
        .filter_map(|path| {
            let point = properties(connection, path.as_str(), ".AccessPoint").ok()?;
            let ssid = property::<Vec<u8>>(&point, "Ssid").filter(|ssid| !ssid.is_empty())?;
            let flags = |name| property::<u32>(&point, name).unwrap_or(0);
            let station = Station {
                signal: property(&point, "Strength").unwrap_or(0),
                security: security(flags("Flags"), flags("WpaFlags"), flags("RsnFlags")),
                saved: saved.contains_key(&ssid),
                current: active.as_ref() == Some(&path),
                ssid,
            };
            Some(AccessPoint { path, station })
        })
        .collect())
}

fn security(flags: u32, wpa: u32, rsn: u32) -> Security {
    if (wpa | rsn) & ENTERPRISE != 0 {
        Security::Enterprise
    } else if rsn & SAE != 0 {
        Security::Wpa3
    } else if rsn != 0 {
        Security::Wpa2
    } else if wpa != 0 {
        Security::Wpa
    } else if flags & PRIVACY != 0 {
        Security::Wep
    } else {
        Security::Open
    }
}

fn primary_device(connection: &Connection, manager: &Properties) -> Option<OwnedObjectPath> {
    let primary = object(manager, "PrimaryConnection")?;
    let active = properties(connection, primary.as_str(), ".Connection.Active").ok()?;
    property::<Vec<OwnedObjectPath>>(&active, "Devices")?
        .into_iter()
        .next()
}

fn link(connection: &Connection, device: &OwnedObjectPath) -> Option<Link> {
    let device = properties(connection, device.as_str(), ".Device").ok()?;
    let config = object(&device, "Ip4Config")
        .and_then(|path| properties(connection, path.as_str(), ".IP4Config").ok())
        .unwrap_or_default();
    Some(Link {
        interface: property(&device, "Interface")?,
        address: address(&config),
        router: property::<String>(&config, "Gateway").filter(|router| !router.is_empty()),
    })
}

fn address(config: &Properties) -> Option<String> {
    property::<Vec<HashMap<String, OwnedValue>>>(config, "AddressData")?
        .iter()
        .find_map(|entry| property(entry, "address"))
}

pub fn traffic(interface: &str) -> Option<(u64, u64)> {
    let count = |name: &str| {
        let path = format!("/sys/class/net/{interface}/statistics/{name}");
        fs::read_to_string(path).ok()?.trim().parse::<u64>().ok()
    };
    Some((count("rx_bytes")?, count("tx_bytes")?))
}

fn stations(connection: &Connection, device: &OwnedObjectPath) -> zbus::Result<Vec<Station>> {
    let saved = saved(connection)?;
    let mut points = access_points(connection, device, &saved)?;
    points.sort_by_key(|point| {
        let station = &point.station;
        (!station.current, Reverse(station.signal))
    });
    let mut stations: Vec<Station> = Vec::new();
    for point in points {
        if stations.iter().all(|kept| kept.ssid != point.station.ssid) {
            stations.push(point.station);
        }
    }
    stations.sort_by(|first, second| {
        let order = |station: &Station| {
            (
                !station.current,
                !station.saved,
                Reverse(station.signal / SIGNAL_BAND),
            )
        };
        order(first)
            .cmp(&order(second))
            .then_with(|| first.ssid.cmp(&second.ssid))
    });
    Ok(stations)
}

fn saved(connection: &Connection) -> zbus::Result<Saved> {
    let paths: Vec<OwnedObjectPath> = connection
        .call_method(
            Some(SERVICE),
            SETTINGS,
            Some("org.freedesktop.NetworkManager.Settings"),
            "ListConnections",
            &(),
        )?
        .body()
        .deserialize()?;
    Ok(paths
        .into_iter()
        .filter_map(|path| {
            let reply = connection
                .call_method(
                    Some(SERVICE),
                    path.as_str(),
                    Some(PROFILE),
                    "GetSettings",
                    &(),
                )
                .ok()?;
            let settings: HashMap<String, Properties> = reply.body().deserialize().ok()?;
            let ssid = property::<Vec<u8>>(settings.get(WIRELESS)?, "ssid")?;
            Some((ssid, path))
        })
        .collect())
}

fn device(connection: &Connection) -> zbus::Result<OwnedObjectPath> {
    let manager = properties(connection, ROOT, "")?;
    wifi_device(connection, &manager)
        .ok_or_else(|| zbus::Error::Failure("there is no Wi-Fi device".into()))
}

fn scan(connection: &Connection) -> zbus::Result<()> {
    let options: HashMap<&str, Value> = HashMap::new();
    connection.call_method(
        Some(SERVICE),
        device(connection)?.as_str(),
        Some("org.freedesktop.NetworkManager.Device.Wireless"),
        "RequestScan",
        &(options,),
    )?;
    Ok(())
}

/// A password makes a new profile, and NetworkManager fills in the rest.
fn connect(connection: &Connection, ssid: &[u8], password: Option<&str>) -> zbus::Result<Joining> {
    let device = device(connection)?;
    let saved = saved(connection)?;
    let point = access_points(connection, &device, &saved)?
        .into_iter()
        .filter(|point| point.station.ssid == ssid)
        .max_by_key(|point| point.station.signal)
        .ok_or_else(|| zbus::Error::Failure("the network is out of range".into()))?;
    let from: &ObjectPath = &device;
    let target: &ObjectPath = &point.path;
    let added = match saved.get(ssid).filter(|_| password.is_none()) {
        Some(profile) => {
            let profile: &ObjectPath = profile;
            connection.call_method(
                Some(SERVICE),
                ROOT,
                Some(SERVICE),
                "ActivateConnection",
                &(profile, from, target),
            )?;
            None
        }
        None => {
            let mut settings: HashMap<&str, HashMap<&str, Value>> = HashMap::new();
            if let Some(password) = password {
                let key = if point.station.security == Security::Wep {
                    "wep-key0"
                } else {
                    "psk"
                };
                let secret = HashMap::from([(key, Value::from(password))]);
                settings.insert("802-11-wireless-security", secret);
            }
            let reply = connection.call_method(
                Some(SERVICE),
                ROOT,
                Some(SERVICE),
                "AddAndActivateConnection",
                &(settings, from, target),
            )?;
            let (profile, _): (OwnedObjectPath, OwnedObjectPath) = reply.body().deserialize()?;
            Some(profile)
        }
    };
    Ok(Joining {
        ssid: ssid.to_vec(),
        device,
        added,
    })
}

fn delete(connection: &Connection, profile: &OwnedObjectPath) -> zbus::Result<()> {
    connection.call_method(
        Some(SERVICE),
        profile.as_str(),
        Some(PROFILE),
        "Delete",
        &(),
    )?;
    Ok(())
}

/// Removes every profile of a network.
fn forget(connection: &Connection, ssid: &[u8]) -> zbus::Result<()> {
    while let Some(profile) = saved(connection)?.remove(ssid) {
        delete(connection, &profile)?;
    }
    Ok(())
}

fn set_wifi(connection: &Connection, enabled: bool) -> zbus::Result<()> {
    connection.call_method(
        Some(SERVICE),
        ROOT,
        Some("org.freedesktop.DBus.Properties"),
        "Set",
        &(SERVICE, "WirelessEnabled", Value::from(enabled)),
    )?;
    Ok(())
}

fn disconnect(connection: &Connection) -> zbus::Result<()> {
    connection.call_method(
        Some(SERVICE),
        device(connection)?.as_str(),
        Some("org.freedesktop.NetworkManager.Device"),
        "Disconnect",
        &(),
    )?;
    Ok(())
}
