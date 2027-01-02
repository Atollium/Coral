use std::{collections::HashMap, thread, time::Duration};

use smithay_client_toolkit::reexports::calloop::channel::Sender;
use zbus::{
    blocking::{fdo::DBusProxy, Connection, MessageIterator},
    message::Type,
    zvariant::OwnedValue,
    MatchRule,
};

const SERVICE: &str = "org.freedesktop.UPower";
const PATH: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const DEVICE: &str = "org.freedesktop.UPower.Device";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const CHANGED: &str = "PropertiesChanged";
const BATTERY: u32 = 2;
const CHARGING: u32 = 1;
const DISCHARGING: u32 = 2;
const FULL: u32 = 4;
const FULL_PERCENT: f64 = 100.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Charge {
    Charging(Option<Duration>),
    Discharging(Option<Duration>),
    Full,
    Idle,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Reading {
    pub percent: u8,
    pub charge: Charge,
}

type Properties = HashMap<String, OwnedValue>;

pub fn start(updates: Sender<Option<Reading>>) {
    thread::spawn(move || {
        if let Err(error) = watch(&updates) {
            eprintln!("coral: battery is off: {error}");
        }
        let _ = updates.send(None);
    });
}

fn watch(updates: &Sender<Option<Reading>>) -> zbus::Result<()> {
    let events = Connection::system()?;
    let changes = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SERVICE)?
        .path(PATH)?
        .member(CHANGED)?
        .build();
    let messages = MessageIterator::from(&events);
    DBusProxy::new(&events)?.add_match_rule(changes)?;
    let calls = Connection::system()?;
    let _ = updates.send(read(&calls)?);
    for message in messages {
        let header_member = message?.header().member().map(|member| member.to_string());
        if header_member.as_deref() == Some(CHANGED) {
            let _ = updates.send(read(&calls)?);
        }
    }
    Ok(())
}

fn read(connection: &Connection) -> zbus::Result<Option<Reading>> {
    let reply = connection.call_method(
        Some(SERVICE),
        PATH,
        Some(PROPERTIES),
        "GetAll",
        &(DEVICE,),
    )?;
    let properties: Properties = reply.body().deserialize()?;
    Ok(reading(&properties))
}

fn property<T: TryFrom<OwnedValue>>(properties: &Properties, name: &str) -> Option<T> {
    properties.get(name)?.try_clone().ok()?.try_into().ok()
}

fn span(properties: &Properties, name: &str) -> Option<Duration> {
    let seconds = u64::try_from(property::<i64>(properties, name)?).ok()?;
    (seconds > 0).then(|| Duration::from_secs(seconds))
}

fn reading(properties: &Properties) -> Option<Reading> {
    let present = property::<bool>(properties, "IsPresent")?;
    if !present || property::<u32>(properties, "Type")? != BATTERY {
        return None;
    }
    let charge = match property::<u32>(properties, "State")? {
        CHARGING => Charge::Charging(span(properties, "TimeToFull")),
        DISCHARGING => Charge::Discharging(span(properties, "TimeToEmpty")),
        FULL => Charge::Full,
        _ => Charge::Idle,
    };
    let percent = property::<f64>(properties, "Percentage")?;
    Some(Reading {
        percent: percent.round().clamp(0.0, FULL_PERCENT) as u8,
        charge,
    })
}
