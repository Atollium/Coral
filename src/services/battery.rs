use std::{
    collections::HashMap,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use smithay_client_toolkit::reexports::calloop::channel::Sender;
use zbus::{
    blocking::{fdo::DBusProxy, Connection, MessageIterator},
    message::Type,
    zvariant::{OwnedObjectPath, OwnedValue},
    MatchRule,
};

use crate::ui::graph::SAMPLES;

const SERVICE: &str = "org.freedesktop.UPower";
const ROOT: &str = "/org/freedesktop/UPower";
const PATH: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const DEVICE: &str = "org.freedesktop.UPower.Device";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const CHANGED: &str = "PropertiesChanged";
const BATTERY: u32 = 2;
const CHARGING: u32 = 1;
const DISCHARGING: u32 = 2;
const FULL: u32 = 4;
const FULL_PERCENT: f64 = 100.0;
const UNKNOWN_STATE: u32 = 0;
pub const HISTORY_HOURS: u64 = 12;
const HISTORY_SECONDS: u64 = HISTORY_HOURS * 60 * 60;
const HISTORY_RESOLUTION: u32 = 240;
pub const TENTHS_PER_WATT: f64 = 10.0;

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

#[derive(Clone, PartialEq)]
pub struct Details {
    pub watts: Option<f64>,
    pub energy: Option<(f64, f64)>,
    pub health: Option<u8>,
    pub cycles: Option<u32>,
    pub charge_history: Vec<u64>,
    pub power_history: Vec<u64>,
}

#[derive(Clone, PartialEq)]
pub struct Battery {
    pub reading: Reading,
    pub details: Details,
}

type Properties = HashMap<String, OwnedValue>;
type Point = (u32, f64, u32);

pub fn start(updates: Sender<Option<Battery>>) {
    thread::spawn(move || {
        if let Err(error) = watch(&updates) {
            eprintln!("coral: battery is off: {error}");
        }
        let _ = updates.send(None);
    });
}

fn watch(updates: &Sender<Option<Battery>>) -> zbus::Result<()> {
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

fn properties(connection: &Connection, path: &str) -> zbus::Result<Properties> {
    let reply =
        connection.call_method(Some(SERVICE), path, Some(PROPERTIES), "GetAll", &(DEVICE,))?;
    let properties = reply.body().deserialize()?;
    Ok(properties)
}

fn read(connection: &Connection) -> zbus::Result<Option<Battery>> {
    let display = properties(connection, PATH)?;
    Ok(reading(&display).map(|reading| Battery {
        reading,
        details: details(connection, &display),
    }))
}

fn physical(connection: &Connection) -> zbus::Result<Option<(OwnedObjectPath, Properties)>> {
    let reply =
        connection.call_method(Some(SERVICE), ROOT, Some(SERVICE), "EnumerateDevices", &())?;
    let paths: Vec<OwnedObjectPath> = reply.body().deserialize()?;
    for path in paths {
        let device = properties(connection, path.as_str())?;
        let supplies = property::<bool>(&device, "PowerSupply") == Some(true);
        if supplies && property::<u32>(&device, "Type") == Some(BATTERY) {
            return Ok(Some((path, device)));
        }
    }
    Ok(None)
}

fn history(connection: &Connection, path: &str, kind: &str) -> zbus::Result<Vec<Point>> {
    let reply = connection.call_method(
        Some(SERVICE),
        path,
        Some(DEVICE),
        "GetHistory",
        &(kind, HISTORY_SECONDS as u32, HISTORY_RESOLUTION),
    )?;
    let points = reply.body().deserialize()?;
    Ok(points)
}

fn evenly(mut points: Vec<Point>, now: u64, scale: f64) -> Vec<u64> {
    points.retain(|&(_, _, state)| state != UNKNOWN_STATE);
    points.sort_by_key(|&(time, _, _)| time);
    let from = now.saturating_sub(HISTORY_SECONDS);
    let mut waiting = points.into_iter().peekable();
    let mut latest = None;
    let samples = (1..=SAMPLES as u64).filter_map(|sample| {
        let until = from + sample * HISTORY_SECONDS / SAMPLES as u64;
        while let Some((_, value, _)) = waiting.next_if(|&(time, _, _)| u64::from(time) <= until) {
            latest = Some((value * scale).round() as u64);
        }
        latest
    });
    samples.collect()
}

fn details(connection: &Connection, display: &Properties) -> Details {
    let positive = |name: &str| property::<f64>(display, name).filter(|&value| value > 0.0);
    let device = physical(connection).ok().flatten();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let past = |kind: &str, scale: f64| {
        let points = device
            .as_ref()
            .and_then(|(path, _)| history(connection, path.as_str(), kind).ok());
        evenly(points.unwrap_or_default(), now, scale)
    };
    let health = device
        .as_ref()
        .and_then(|(_, device)| property::<f64>(device, "Capacity"))
        .filter(|&capacity| capacity > 0.0);
    let cycles = device
        .as_ref()
        .and_then(|(_, device)| property::<i32>(device, "ChargeCycles"))
        .and_then(|cycles| u32::try_from(cycles).ok())
        .filter(|&cycles| cycles > 0);
    Details {
        watts: positive("EnergyRate"),
        energy: positive("Energy").zip(positive("EnergyFull")),
        health: health.map(|capacity| capacity.round().min(FULL_PERCENT) as u8),
        cycles,
        charge_history: past("charge", 1.0),
        power_history: past("rate", TENTHS_PER_WATT),
    }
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
