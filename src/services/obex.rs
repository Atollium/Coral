//! Files over Bluetooth through BlueZ's OBEX service, and choosing what to
//! send.

use std::{
    collections::HashMap,
    ffi::OsString,
    fs,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
    sync::mpsc::{self, Sender},
    thread,
};

use zbus::{
    blocking::{fdo::DBusProxy, Connection, MessageIterator},
    message::{Header, Type},
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
    MatchRule,
};

const SERVICE: &str = "org.bluez.obex";
const ROOT: &str = "/org/bluez/obex";
const TRANSFER: &str = "org.bluez.obex.Transfer1";
const AGENT: &str = "org.bluez.obex.Agent1";
const AGENT_PATH: &str = "/com/atollium/coral/obex";
const REJECTED: &str = "org.bluez.obex.Error.Rejected";
const PORTAL: &str = "org.freedesktop.portal.Desktop";

pub enum Event {
    /// There is no system file chooser to ask.
    NoChooser,
    /// The file chooser was closed without picking.
    Dropped,
    Started(Stop),
    /// Percent moved.
    Progress(u8),
    /// Whether all of it arrived.
    Ended(bool),
    /// A device wants to send a file. Dropping `answer` turns it down.
    Offer {
        address: String,
        name: String,
        answer: Sender<bool>,
    },
    /// Receiving stopped, so it starts again when next needed.
    Deaf,
}

/// A running transfer that can be stopped.
pub struct Stop {
    connection: Connection,
    transfer: OwnedObjectPath,
}

impl Stop {
    pub fn stop(&self) {
        let done = self.connection.call_method(
            Some(SERVICE),
            self.transfer.as_str(),
            Some(TRANSFER),
            "Cancel",
            &(),
        );
        if let Err(error) = done {
            eprintln!("coral: bluetooth: {error}");
        }
    }
}

/// Sends `file`, asking for one first where there is none.
pub fn send(
    source: String,
    address: String,
    file: Option<PathBuf>,
    report: impl Fn(Event) + Send + 'static,
) {
    thread::spawn(move || {
        let file = match file.map_or_else(choose, |file| Ok(Some(file))) {
            Ok(Some(file)) => file,
            Ok(None) => return report(Event::Dropped),
            Err(error) => {
                eprintln!("coral: file chooser: {error}");
                return report(Event::NoChooser);
            }
        };
        if let Err(error) = push(&source, &address, &file, &report) {
            eprintln!("coral: bluetooth: {error}");
            report(Event::Ended(false));
        }
    });
}

/// Asks the desktop portal for a file. An error means there is no chooser.
fn choose() -> zbus::Result<Option<PathBuf>> {
    let connection = Connection::session()?;
    let messages = MessageIterator::from(&connection);
    let responses = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.portal.Request")?
        .member("Response")?
        .build();
    DBusProxy::new(&connection)?.add_match_rule(responses)?;
    let options: HashMap<&str, Value> = HashMap::new();
    let request: OwnedObjectPath = connection
        .call_method(
            Some(PORTAL),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.FileChooser"),
            "OpenFile",
            &("", "Send file", options),
        )?
        .body()
        .deserialize()?;
    for message in messages {
        let message = message?;
        if message.header().path().map(|path| path.as_str()) != Some(request.as_str()) {
            continue;
        }
        let body = message.body();
        let (code, results): (u32, HashMap<String, OwnedValue>) = body.deserialize()?;
        return match code {
            0 => {
                let uris = property::<Vec<String>>(&results, "uris").unwrap_or_default();
                Ok(uris.first().and_then(|uri| local(uri)))
            }
            // Closed by the user.
            1 => Ok(None),
            _ => Err(zbus::Error::Failure("the file chooser failed".into())),
        };
    }
    Err(zbus::Error::Failure("the file chooser went away".into()))
}

/// The path of a `file://` address.
fn local(uri: &str) -> Option<PathBuf> {
    let mut bytes = uri.strip_prefix("file://")?.bytes();
    let mut path = Vec::new();
    while let Some(byte) = bytes.next() {
        if byte != b'%' {
            path.push(byte);
            continue;
        }
        let hex = [bytes.next()?, bytes.next()?];
        path.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
    }
    Some(OsString::from_vec(path).into())
}

/// Sends one file and follows it to the end.
fn push(source: &str, address: &str, file: &Path, report: &impl Fn(Event)) -> zbus::Result<()> {
    let connection = Connection::session()?;
    let messages = changes(&connection)?;
    let options: HashMap<&str, Value> = HashMap::from([
        ("Target", Value::from("opp")),
        ("Source", Value::from(source)),
    ]);
    let session: OwnedObjectPath = connection
        .call_method(
            Some(SERVICE),
            ROOT,
            Some("org.bluez.obex.Client1"),
            "CreateSession",
            &(address, options),
        )?
        .body()
        .deserialize()?;
    let file = file
        .to_str()
        .ok_or_else(|| zbus::Error::Failure("the file's name is not UTF-8".into()))?;
    let (transfer, properties): (OwnedObjectPath, HashMap<String, OwnedValue>) = connection
        .call_method(
            Some(SERVICE),
            session.as_str(),
            Some("org.bluez.obex.ObjectPush1"),
            "SendFile",
            &(file,),
        )?
        .body()
        .deserialize()?;
    report(Event::Started(Stop {
        connection: connection.clone(),
        transfer: transfer.clone(),
    }));
    let size = property(&properties, "Size").unwrap_or(0);
    follow(messages, transfer.as_str(), size, report);
    connection.call_method(
        Some(SERVICE),
        ROOT,
        Some("org.bluez.obex.Client1"),
        "RemoveSession",
        &(session,),
    )?;
    Ok(())
}

/// Property changes of the OBEX service, from now on.
fn changes(connection: &Connection) -> zbus::Result<MessageIterator> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SERVICE)?
        .member("PropertiesChanged")?
        .build();
    let messages = MessageIterator::from(connection);
    DBusProxy::new(connection)?.add_match_rule(rule)?;
    Ok(messages)
}

/// Reports a transfer's progress until it ends.
fn follow(messages: MessageIterator, transfer: &str, size: u64, report: &impl Fn(Event)) {
    let mut shown = 0;
    for message in messages {
        let Ok(message) = message else {
            break;
        };
        if message.header().path().map(|path| path.as_str()) != Some(transfer) {
            continue;
        }
        let body = message.body();
        let Ok((_, changed, _)) =
            body.deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>()
        else {
            continue;
        };
        match property::<String>(&changed, "Status").as_deref() {
            Some("complete") => return report(Event::Ended(true)),
            Some("error") => break,
            _ => {}
        }
        let Some(done) = property::<u64>(&changed, "Transferred") else {
            continue;
        };
        let percent = (done.saturating_mul(100) / size.max(1)).min(100) as u8;
        if percent != shown {
            shown = percent;
            report(Event::Progress(percent));
        }
    }
    report(Event::Ended(false));
}

/// Waits for devices that want to send a file.
pub fn receive(report: impl Fn(Event) + Clone + Send + 'static) {
    thread::spawn(move || {
        if let Err(error) = serve(&report) {
            eprintln!("coral: bluetooth: cannot receive files: {error}");
        }
        report(Event::Deaf);
    });
}

fn serve(report: &(impl Fn(Event) + Clone + Send + 'static)) -> zbus::Result<()> {
    let connection = Connection::session()?;
    let messages = MessageIterator::from(&connection);
    connection.call_method(
        Some(SERVICE),
        ROOT,
        Some("org.bluez.obex.AgentManager1"),
        "RegisterAgent",
        &(ObjectPath::try_from(AGENT_PATH)?,),
    )?;
    let restarts = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg(0, SERVICE)?
        .build();
    DBusProxy::new(&connection)?.add_match_rule(restarts)?;
    for message in messages {
        let message = message?;
        let header = message.header();
        let member = header.member().map(|member| member.as_str());
        if member == Some("NameOwnerChanged") {
            break;
        }
        let interface = header.interface().map(|name| name.as_str());
        if message.message_type() != Type::MethodCall || interface != Some(AGENT) {
            continue;
        }
        // Only the OBEX service may ask.
        let owner: String = connection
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
            connection.reply_error(&header, REJECTED, &())?;
        } else if member == Some("AuthorizePush") {
            let transfer: OwnedObjectPath = message.body().deserialize()?;
            if let Err(error) = offer(&connection, &header, transfer, report) {
                eprintln!("coral: bluetooth: {error}");
                connection.reply_error(&header, REJECTED, &())?;
            }
        } else {
            connection.reply(&header, &())?;
        }
    }
    Ok(())
}

/// Asks about one incoming file, and saves it to Downloads if wanted.
fn offer(
    connection: &Connection,
    header: &Header<'_>,
    transfer: OwnedObjectPath,
    report: &(impl Fn(Event) + Clone + Send + 'static),
) -> zbus::Result<()> {
    let properties = all(connection, transfer.as_str())?;
    let name: String = property(&properties, "Name").unwrap_or_default();
    let session: OwnedObjectPath = property(&properties, "Session")
        .ok_or_else(|| zbus::Error::Failure("a transfer without a session".into()))?;
    let destination: OwnedValue = connection
        .call_method(
            Some(SERVICE),
            session.as_str(),
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &("org.bluez.obex.Session1", "Destination"),
        )?
        .body()
        .deserialize()?;
    let (answer, answered) = mpsc::channel();
    report(Event::Offer {
        address: String::try_from(destination)?,
        name: name.clone(),
        answer,
    });
    if answered.recv() != Ok(true) {
        return connection.reply_error(header, REJECTED, &());
    }
    // The sender may have given up while the question was open.
    let Ok(properties) = all(connection, transfer.as_str()) else {
        report(Event::Ended(false));
        return Ok(());
    };
    let size = property(&properties, "Size").unwrap_or(0);
    let watcher = Connection::session()?;
    let messages = changes(&watcher)?;
    let path = unused(&home().join("Downloads"), &name);
    connection.reply(header, &path.to_string_lossy().as_ref())?;
    report(Event::Started(Stop {
        connection: connection.clone(),
        transfer: transfer.clone(),
    }));
    let report = report.clone();
    thread::spawn(move || follow(messages, transfer.as_str(), size, &report));
    Ok(())
}

fn all(connection: &Connection, transfer: &str) -> zbus::Result<HashMap<String, OwnedValue>> {
    connection
        .call_method(
            Some(SERVICE),
            transfer,
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &(TRANSFER,),
        )?
        .body()
        .deserialize()
}

fn property<T: TryFrom<OwnedValue>>(
    properties: &HashMap<String, OwnedValue>,
    name: &str,
) -> Option<T> {
    properties.get(name)?.try_clone().ok()?.try_into().ok()
}

/// A path in `folder` that overwrites nothing. The name comes from the other
/// device, so only its last part is used.
fn unused(folder: &Path, name: &str) -> PathBuf {
    let name = Path::new(Path::new(name).file_name().unwrap_or("file".as_ref()));
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let end = name
        .extension()
        .map(|end| format!(".{}", end.to_string_lossy()))
        .unwrap_or_default();
    let mut path = folder.join(name);
    let mut copy = 1;
    while path.exists() {
        path = folder.join(format!("{stem} ({copy}){end}"));
        copy += 1;
    }
    path
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| "/".into(), PathBuf::from)
}

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub folder: bool,
}

/// What Coral's own chooser lists: folders first, hidden files left out.
pub fn entries(folder: &Path) -> Vec<Entry> {
    let Ok(read) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = read
        .filter_map(Result::ok)
        .map(|entry| Entry {
            name: entry.file_name().to_string_lossy().into_owned(),
            path: entry.path(),
            folder: entry.path().is_dir(),
        })
        .filter(|entry| !entry.name.starts_with('.'))
        .collect();
    entries.sort_by_cached_key(|entry| (!entry.folder, entry.name.to_lowercase()));
    entries
}
