use std::{collections::HashMap, thread};

use smithay_client_toolkit::reexports::calloop::channel;
use zbus::{
    blocking::{fdo::DBusProxy, Connection, MessageIterator},
    message::Type,
    zvariant::{OwnedObjectPath, OwnedValue},
    MatchRule,
};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const WIRELESS: &str = "802-11-wireless";
const PORTAL: u32 = 2;
const LIMITED: u32 = 3;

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

pub fn start(updates: channel::Sender<Network>) {
    thread::spawn(move || {
        if let Err(error) = listen(&updates) {
            eprintln!("coral: network is off: {error}");
        }
        let _ = updates.send(Network::Unavailable);
    });
}

fn listen(updates: &channel::Sender<Network>) -> zbus::Result<()> {
    let events = Connection::system()?;
    let queries = Connection::system()?;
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

    let mut shown = Network::Unavailable;
    let mut refresh = || {
        let network = read(&queries).unwrap_or_default();
        if network == shown {
            return true;
        }
        shown = network.clone();
        updates.send(network).is_ok()
    };
    if !refresh() {
        return Ok(());
    }
    for message in messages {
        if message?.message_type() == Type::Signal && !refresh() {
            break;
        }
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

fn read(connection: &Connection) -> zbus::Result<Network> {
    let manager = properties(connection, ROOT, "")?;
    let Some(primary) = object(&manager, "PrimaryConnection") else {
        let connecting = object(&manager, "ActivatingConnection").is_some();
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
    let internet = match property::<u32>(&manager, "Connectivity") {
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
