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

#[derive(Clone, Default, PartialEq)]
pub struct Status {
    pub connection: Network,
    pub wifi: Option<Wifi>,
    pub link: Option<Link>,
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
    Connect(Vec<u8>),
    Wifi(bool),
    Disconnect,
}

pub struct Control(Sender<Message>);

impl Control {
    pub fn list(&self, open: bool) {
        let _ = self.0.send(Message::List(open));
    }

    pub fn connect(&self, ssid: Vec<u8>) {
        let _ = self.0.send(Message::Connect(ssid));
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
            if message.message_type() == Type::Signal && sender.send(Message::Changed).is_err() {
                return;
            }
        }
        let _ = sender.send(Message::Lost);
    });
    Ok(())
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
                    }
                    Ok(())
                }
                Message::Connect(ssid) => connect(&connection, &ssid),
                Message::Wifi(enabled) => set_wifi(&connection, enabled),
                Message::Disconnect => disconnect(&connection),
            };
            if let Err(error) = done {
                eprintln!("coral: network: {error}");
            }
        }
        let mut status = read(&connection, listing).unwrap_or_default();
        if let (false, Some(wifi), Some(old)) = (listing, &mut status.wifi, &shown.wifi) {
            wifi.stations.clone_from(&old.stations);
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
    let enabled = property::<bool>(&manager, "WirelessEnabled").unwrap_or(false)
        && property::<bool>(&manager, "WirelessHardwareEnabled").unwrap_or(false);
    let wifi = wifi_device(connection, &manager).map(|device| Wifi {
        enabled,
        stations: if listing && enabled {
            stations(connection, &device).unwrap_or_default()
        } else {
            Vec::new()
        },
    });
    Ok(Status {
        connection: current(connection, &manager)?,
        wifi,
        link: link(connection, &manager),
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

fn link(connection: &Connection, manager: &Properties) -> Option<Link> {
    let primary = object(manager, "PrimaryConnection")?;
    let active = properties(connection, primary.as_str(), ".Connection.Active").ok()?;
    let device = property::<Vec<OwnedObjectPath>>(&active, "Devices")?
        .into_iter()
        .next()?;
    let device = properties(connection, device.as_str(), ".Device").ok()?;
    let config = object(&active, "Ip4Config")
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
                    Some("org.freedesktop.NetworkManager.Settings.Connection"),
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

fn connect(connection: &Connection, ssid: &[u8]) -> zbus::Result<()> {
    let device = device(connection)?;
    let saved = saved(connection)?;
    let point = access_points(connection, &device, &saved)?
        .into_iter()
        .filter(|point| point.station.ssid == ssid)
        .max_by_key(|point| point.station.signal)
        .ok_or_else(|| zbus::Error::Failure("the network is out of range".into()))?;
    let device: &ObjectPath = &device;
    let target: &ObjectPath = &point.path;
    match saved.get(ssid) {
        Some(profile) => {
            let profile: &ObjectPath = profile;
            connection.call_method(
                Some(SERVICE),
                ROOT,
                Some(SERVICE),
                "ActivateConnection",
                &(profile, device, target),
            )?
        }
        None => {
            let settings: HashMap<&str, HashMap<&str, Value>> = HashMap::new();
            connection.call_method(
                Some(SERVICE),
                ROOT,
                Some(SERVICE),
                "AddAndActivateConnection",
                &(settings, device, target),
            )?
        }
    };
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
