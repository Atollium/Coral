use std::{collections::HashMap, thread};

use smithay_client_toolkit::reexports::calloop::channel::Sender;
use zbus::{
    blocking::{Connection, MessageIterator},
    fdo::RequestNameFlags,
    message::Type,
    zvariant::OwnedValue,
};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const UNKNOWN: &str = "org.freedesktop.DBus.Error.UnknownMethod";
const INVALID: &str = "org.freedesktop.DBus.Error.InvalidArgs";
const CRITICAL: u8 = 2;

#[derive(Clone, Copy)]
pub enum Reason {
    Expired = 1,
    Dismissed = 2,
    Withdrawn = 3,
}

pub struct Note {
    pub id: u32,
    pub app: String,
    pub image: String,
    pub entry: Option<String>,
    pub summary: String,
    pub body: String,
    pub actions: Vec<(String, String)>,
    pub critical: bool,
    pub stays: bool,
    pub transient: bool,
}

pub enum Event {
    Ready(Control),
    Posted(Note),
    Withdrawn(u32),
    Lost,
}

pub struct Control(Connection);

impl Control {
    pub fn activation(&self, id: u32, token: &str) {
        let body = (id, token);
        let sent = self
            .0
            .emit_signal(None::<&str>, PATH, NAME, "ActivationToken", &body);
        report(sent);
    }

    pub fn invoke(&self, id: u32, action: &str) {
        let body = (id, action);
        let sent = self
            .0
            .emit_signal(None::<&str>, PATH, NAME, "ActionInvoked", &body);
        report(sent);
    }

    pub fn closed(&self, id: u32, reason: Reason) {
        let body = (id, reason as u32);
        let sent = self
            .0
            .emit_signal(None::<&str>, PATH, NAME, "NotificationClosed", &body);
        report(sent);
    }
}

fn report(sent: zbus::Result<()>) {
    if let Err(error) = sent {
        eprintln!("coral: notifications: {error}");
    }
}

pub fn start(events: Sender<Event>) {
    thread::spawn(move || {
        if let Err(error) = serve(&events) {
            eprintln!("coral: notifications are off: {error}");
        }
        let _ = events.send(Event::Lost);
    });
}

fn serve(events: &Sender<Event>) -> zbus::Result<()> {
    let connection = Connection::session()?;
    let messages = MessageIterator::from(&connection);
    connection.request_name_with_flags(NAME, RequestNameFlags::DoNotQueue.into())?;
    let _ = events.send(Event::Ready(Control(connection.clone())));
    let mut last = 0;
    for message in messages {
        let message = message?;
        if message.message_type() != Type::MethodCall {
            continue;
        }
        let header = message.header();
        match header.member().map(|member| member.as_str()) {
            Some("Notify") => match read(&message, &mut last) {
                Some(note) => {
                    connection.reply(&header, &note.id)?;
                    let _ = events.send(Event::Posted(note));
                }
                None => connection.reply_error(&header, INVALID, &())?,
            },
            Some("CloseNotification") => {
                if let Ok(id) = message.body().deserialize::<u32>() {
                    let _ = events.send(Event::Withdrawn(id));
                }
                connection.reply(&header, &())?;
            }
            Some("GetCapabilities") => {
                connection.reply(&header, &vec!["actions", "body", "persistence"])?;
            }
            Some("GetServerInformation") => {
                let about = ("Coral", "Atollium", env!("CARGO_PKG_VERSION"), "1.2");
                connection.reply(&header, &about)?;
            }
            _ => connection.reply_error(&header, UNKNOWN, &())?,
        }
    }
    Ok(())
}

type Call = (
    String,
    u32,
    String,
    String,
    String,
    Vec<String>,
    HashMap<String, OwnedValue>,
    i32,
);

fn read(message: &zbus::Message, last: &mut u32) -> Option<Note> {
    let call: Call = message.body().deserialize().ok()?;
    let (app, replaces, icon, summary, body, actions, hints, timeout) = call;
    let id = if replaces == 0 {
        *last = last.wrapping_add(1).max(1);
        *last
    } else {
        replaces
    };
    let critical = hint::<u8>(&hints, "urgency") == Some(CRITICAL);
    Some(Note {
        id,
        app,
        image: hint(&hints, "image-path").unwrap_or(icon),
        entry: hint(&hints, "desktop-entry"),
        summary: plain(&summary),
        body: plain(&body),
        actions: actions
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[key, label]| (key.clone(), label.clone()))
            .collect(),
        critical,
        stays: critical || timeout == 0,
        transient: hint(&hints, "transient").unwrap_or(false),
    })
}

fn hint<T: TryFrom<OwnedValue>>(hints: &HashMap<String, OwnedValue>, name: &str) -> Option<T> {
    hints.get(name)?.try_clone().ok()?.try_into().ok()
}

fn markup(tag: &str) -> bool {
    let name = tag.trim_start_matches('/').split([' ', '/']).next();
    matches!(name, Some("a" | "b" | "i" | "u" | "br" | "img"))
}

fn plain(text: &str) -> String {
    let mut parts = text.split('<');
    let mut kept = parts.next().unwrap_or_default().to_string();
    for part in parts {
        match part.split_once('>') {
            Some((tag, rest)) if markup(tag) => {
                if tag.starts_with("br") {
                    kept.push(' ');
                }
                kept.push_str(rest);
            }
            _ => {
                kept.push('<');
                kept.push_str(part);
            }
        }
    }
    kept.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_markup_and_keeps_other_angle_brackets() {
        let marked = "<b>2 &lt; 3</b> <a href=\"x\">link</a><br/>a < b";
        assert_eq!(plain(marked), "2 < 3 link a < b");
    }
}
