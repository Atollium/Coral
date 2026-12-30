//! The default output's volume, from PulseAudio or PipeWire.
//!
//! One thread waits for the server's events and another sends changes, so the
//! event loop never blocks on the server and nothing polls.

use std::{ffi::CString, io::BufReader, os::unix::net::UnixStream, sync::mpsc, thread};

use pulseaudio::protocol::{self, Command};
use smithay_client_toolkit::reexports::calloop::channel;

/// The volume of an output or of one app.
#[derive(Clone, Copy, PartialEq)]
pub struct Level {
    channels: protocol::ChannelVolume,
    pub muted: bool,
}

impl Level {
    /// The loudest channel, where 100 is full volume without amplification.
    pub fn percent(&self) -> u32 {
        let loudest = self.channels.channels().iter().map(|v| v.as_u32()).max();
        let full = u64::from(protocol::Volume::NORM.as_u32());
        ((u64::from(loudest.unwrap_or(0)) * 100 + full / 2) / full) as u32
    }

    /// The same output with its loudest channel at `percent`, keeping the
    /// balance between channels.
    pub fn at(&self, percent: u32) -> Self {
        let full = u64::from(protocol::Volume::NORM.as_u32());
        let target = u64::from(percent) * full / 100;
        let old = self.channels.channels();
        let loudest = old.iter().map(|v| u64::from(v.as_u32())).max().unwrap_or(0);
        let mut channels = protocol::ChannelVolume::empty();
        for volume in old {
            let raw = (u64::from(volume.as_u32()) * target)
                .checked_div(loudest)
                .unwrap_or(target);
            channels.push(protocol::Volume::from_u32_clamped(raw as u32));
        }
        Self { channels, ..*self }
    }
}

/// An app that is playing, or ready to.
#[derive(Clone, PartialEq)]
pub struct App {
    /// The server's number for its stream.
    pub stream: u32,
    pub name: String,
    /// Names its icon may be found under, best first.
    pub ids: Vec<String>,
    pub level: Level,
}

#[derive(Clone, Default, PartialEq)]
pub struct Sound {
    /// None without a sound server or an output.
    pub output: Option<Level>,
    pub apps: Vec<App>,
}

/// What a change applies to: an app's stream, or None for the output.
pub type Target = Option<u32>;

#[derive(Clone, Copy)]
enum Change {
    Volume(Target, protocol::ChannelVolume),
    Mute(Target, bool),
}

impl Change {
    /// Whether this makes `older` pointless.
    fn replaces(&self, older: &Change) -> bool {
        match (self, older) {
            (Change::Volume(a, _), Change::Volume(b, _)) => a == b,
            (Change::Mute(a, _), Change::Mute(b, _)) => a == b,
            _ => false,
        }
    }

    fn command(self) -> Command {
        let output = || Some(protocol::DEFAULT_SINK.to_owned());
        match self {
            Change::Volume(None, volume) => {
                Command::SetSinkVolume(protocol::SetDeviceVolumeParams {
                    device_index: None,
                    device_name: output(),
                    volume,
                })
            }
            Change::Volume(Some(index), volume) => {
                Command::SetSinkInputVolume(protocol::SetStreamVolumeParams { index, volume })
            }
            Change::Mute(None, mute) => Command::SetSinkMute(protocol::SetDeviceMuteParams {
                device_index: None,
                device_name: output(),
                mute,
            }),
            Change::Mute(Some(index), mute) => {
                Command::SetSinkInputMute(protocol::SetStreamMuteParams { index, mute })
            }
        }
    }
}

/// Sends changes to the server.
pub struct Control(mpsc::Sender<Change>);

impl Control {
    // Sending fails only once the server is gone.
    pub fn set_volume(&self, target: Target, level: Level) {
        let _ = self.0.send(Change::Volume(target, level.channels));
    }

    pub fn set_muted(&self, target: Target, mute: bool) {
        let _ = self.0.send(Change::Mute(target, mute));
    }
}

/// Reports the sound state now and after every change.
// shortcut: no reconnecting, so after the sound server restarts the widget
// stays hidden until Coral restarts.
pub fn start(updates: channel::Sender<Sound>) -> Control {
    let (sender, changes) = mpsc::channel();
    thread::spawn(move || {
        if let Err(error) = listen(&updates) {
            eprintln!("coral: volume is off: {error}");
        }
        let _ = updates.send(Sound::default());
    });
    thread::spawn(move || {
        if let Err(error) = write(changes) {
            eprintln!("coral: cannot change the volume: {error}");
        }
    });
    Control(sender)
}

type Failure = Box<dyn std::error::Error>;

struct Connection {
    socket: BufReader<UnixStream>,
    version: u16,
    sequence: u32,
}

impl Connection {
    fn open() -> Result<Self, Failure> {
        let path = pulseaudio::socket_path_from_env().ok_or("no sound server")?;
        let cookie = pulseaudio::cookie_path_from_env()
            .and_then(|path| std::fs::read(path).ok())
            .unwrap_or_default();
        let mut this = Self {
            socket: BufReader::new(UnixStream::connect(path)?),
            version: protocol::MAX_VERSION,
            sequence: 0,
        };
        this.send(&Command::Auth(protocol::AuthParams {
            version: protocol::MAX_VERSION,
            supports_shm: false,
            supports_memfd: false,
            cookie,
        }))?;
        let (_, reply) =
            protocol::read_reply_message::<protocol::AuthReply>(&mut this.socket, this.version)?;
        this.version = this.version.min(reply.version);
        let mut props = protocol::Props::new();
        props.set(protocol::Prop::ApplicationName, CString::from(c"Coral"));
        this.send(&Command::SetClientName(props))?;
        protocol::read_reply_message::<protocol::SetClientNameReply>(
            &mut this.socket,
            this.version,
        )?;
        Ok(this)
    }

    fn send(&mut self, command: &Command) -> Result<(), Failure> {
        protocol::write_command_message(
            self.socket.get_mut(),
            self.sequence,
            command,
            self.version,
        )?;
        self.sequence = self.sequence.wrapping_add(1);
        Ok(())
    }

    fn output(&mut self) -> Result<Option<Level>, Failure> {
        self.send(&Command::GetSinkInfo(protocol::GetSinkInfo {
            index: None,
            name: Some(protocol::DEFAULT_SINK.to_owned()),
        }))?;
        match protocol::read_reply_message::<protocol::SinkInfo>(&mut self.socket, self.version) {
            Ok((_, sink)) => Ok(Some(Level {
                channels: sink.cvolume,
                muted: sink.muted,
            })),
            // There is no output device.
            Err(protocol::ProtocolError::ServerError(_)) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn apps(&mut self) -> Result<Vec<App>, Failure> {
        self.send(&Command::GetSinkInputInfoList)?;
        let (_, streams) = protocol::read_reply_message::<Vec<protocol::SinkInputInfo>>(
            &mut self.socket,
            self.version,
        )?;
        let mut apps: Vec<App> = streams
            .into_iter()
            .filter(|s| s.has_volume && s.volume_writable)
            .map(|stream| {
                let text = |prop| {
                    let bytes = stream.props.get(prop)?;
                    let bytes = bytes.strip_suffix(&[0]).unwrap_or(bytes);
                    Some(String::from_utf8_lossy(bytes).into_owned()).filter(|t| !t.is_empty())
                };
                let name = text(protocol::Prop::ApplicationName)
                    .unwrap_or_else(|| stream.name.to_string_lossy().into_owned());
                let ids = [
                    text(protocol::Prop::ApplicationId),
                    text(protocol::Prop::ApplicationIconName),
                    text(protocol::Prop::ApplicationProcessBinary),
                    Some(name.to_lowercase()),
                ]
                .into_iter()
                .flatten()
                .collect();
                App {
                    stream: stream.index,
                    name,
                    ids,
                    level: Level {
                        channels: stream.cvolume,
                        muted: stream.muted,
                    },
                }
            })
            .collect();
        apps.sort_by_key(|app| app.stream);
        Ok(apps)
    }
}

fn listen(updates: &channel::Sender<Sound>) -> Result<(), Failure> {
    // Events and replies get a connection each, so they never mix.
    let mut events = Connection::open()?;
    let mut queries = Connection::open()?;
    let mask = protocol::SubscriptionMask::SINK
        | protocol::SubscriptionMask::SINK_INPUT
        | protocol::SubscriptionMask::SERVER;
    events.send(&Command::Subscribe(mask))?;
    protocol::read_ack_message(&mut events.socket)?;
    loop {
        let sound = Sound {
            output: queries.output()?,
            apps: queries.apps()?,
        };
        if updates.send(sound).is_err() {
            return Ok(());
        }
        // One query answers all the events that are already here.
        loop {
            protocol::read_command_message(&mut events.socket, events.version)?;
            if events.socket.buffer().is_empty() {
                break;
            }
        }
    }
}

fn write(changes: mpsc::Receiver<Change>) -> Result<(), Failure> {
    let mut server = None;
    while let Ok(first) = changes.recv() {
        // Dragging sends faster than the server answers, so keep the newest.
        let mut batch = vec![first];
        for change in changes.try_iter() {
            batch.retain(|older| !change.replaces(older));
            batch.push(change);
        }
        // Connect on the first change, not before.
        let server = match &mut server {
            Some(server) => server,
            None => server.insert(Connection::open()?),
        };
        for change in batch {
            server.send(&change.command())?;
            match protocol::read_ack_message(&mut server.socket) {
                // A refused change leaves the server as it was.
                Ok(_) | Err(protocol::ProtocolError::ServerError(_)) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
    Ok(())
}
