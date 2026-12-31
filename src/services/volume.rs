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

/// An output or input device.
#[derive(Clone, PartialEq)]
pub struct Device {
    pub name: CString,
    pub label: String,
    /// The default one.
    pub current: bool,
}

#[derive(Clone, Default, PartialEq)]
pub struct Sound {
    /// None without a sound server or an output.
    pub output: Option<Level>,
    /// None without a microphone.
    pub input: Option<Level>,
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
    pub apps: Vec<App>,
}

/// What a volume or mute change applies to.
#[derive(Clone, Copy, PartialEq)]
pub enum Target {
    Output,
    Input,
    /// An app's stream.
    App(u32),
}

enum Change {
    Volume(Target, protocol::ChannelVolume),
    Mute(Target, bool),
    /// The new default output or input.
    Default(Target, CString),
}

impl Change {
    /// Whether this makes `older` pointless.
    fn replaces(&self, older: &Change) -> bool {
        match (self, older) {
            (Change::Volume(a, _), Change::Volume(b, _))
            | (Change::Mute(a, _), Change::Mute(b, _))
            | (Change::Default(a, _), Change::Default(b, _)) => a == b,
            _ => false,
        }
    }

    fn command(self) -> Command {
        let output = || Some(protocol::DEFAULT_SINK.to_owned());
        let input = || Some(protocol::DEFAULT_SOURCE.to_owned());
        let volume_of = |device_name, volume| protocol::SetDeviceVolumeParams {
            device_index: None,
            device_name,
            volume,
        };
        let mute_of = |device_name, mute| protocol::SetDeviceMuteParams {
            device_index: None,
            device_name,
            mute,
        };
        match self {
            Change::Volume(Target::Output, volume) => {
                Command::SetSinkVolume(volume_of(output(), volume))
            }
            Change::Volume(Target::Input, volume) => {
                Command::SetSourceVolume(volume_of(input(), volume))
            }
            Change::Volume(Target::App(index), volume) => {
                Command::SetSinkInputVolume(protocol::SetStreamVolumeParams { index, volume })
            }
            Change::Mute(Target::Output, mute) => Command::SetSinkMute(mute_of(output(), mute)),
            Change::Mute(Target::Input, mute) => Command::SetSourceMute(mute_of(input(), mute)),
            Change::Mute(Target::App(index), mute) => {
                Command::SetSinkInputMute(protocol::SetStreamMuteParams { index, mute })
            }
            Change::Default(Target::Input, name) => Command::SetDefaultSource(name),
            Change::Default(_, name) => Command::SetDefaultSink(name),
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

    pub fn set_default(&self, target: Target, name: CString) {
        let _ = self.0.send(Change::Default(target, name));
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

    /// None when the server has no such thing, such as no default device.
    fn request<T: protocol::CommandReply>(
        &mut self,
        command: Command,
    ) -> Result<Option<T>, Failure> {
        self.send(&command)?;
        match protocol::read_reply_message::<T>(&mut self.socket, self.version) {
            Ok((_, reply)) => Ok(Some(reply)),
            Err(protocol::ProtocolError::ServerError(_)) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn sound(&mut self) -> Result<Sound, Failure> {
        let mut sound = Sound::default();
        let sink: Option<protocol::SinkInfo> =
            self.request(Command::GetSinkInfo(protocol::GetSinkInfo {
                index: None,
                name: Some(protocol::DEFAULT_SINK.to_owned()),
            }))?;
        let sinks: Vec<protocol::SinkInfo> =
            self.request(Command::GetSinkInfoList)?.unwrap_or_default();
        if let Some(sink) = sink {
            sound.output = Some(Level {
                channels: sink.cvolume,
                muted: sink.muted,
            });
            sound.outputs = sinks
                .into_iter()
                .map(|s| device(s.name, s.description, &sink.name))
                .collect();
        }
        let source: Option<protocol::SourceInfo> =
            self.request(Command::GetSourceInfo(protocol::GetSourceInfo {
                index: None,
                name: Some(protocol::DEFAULT_SOURCE.to_owned()),
            }))?;
        let sources: Vec<protocol::SourceInfo> = self
            .request(Command::GetSourceInfoList)?
            .unwrap_or_default();
        // A monitor only records what an output plays, so it is no microphone.
        if let Some(source) = source.filter(|s| s.monitor_of_sink_index.is_none()) {
            sound.input = Some(Level {
                channels: source.cvolume,
                muted: source.muted,
            });
            sound.inputs = sources
                .into_iter()
                .filter(|s| s.monitor_of_sink_index.is_none())
                .map(|s| device(s.name, s.description, &source.name))
                .collect();
        }
        sound.apps = self.apps()?;
        Ok(sound)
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
            // Loopbacks and filter chains route audio and are not apps.
            .filter(|s| s.props.get_bytes(c"node.link-group").is_none())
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

fn device(name: CString, description: Option<CString>, current: &CString) -> Device {
    Device {
        label: description
            .as_ref()
            .unwrap_or(&name)
            .to_string_lossy()
            .into_owned(),
        current: &name == current,
        name,
    }
}

fn listen(updates: &channel::Sender<Sound>) -> Result<(), Failure> {
    // Events and replies get a connection each, so they never mix.
    let mut events = Connection::open()?;
    let mut queries = Connection::open()?;
    let mask = protocol::SubscriptionMask::SINK
        | protocol::SubscriptionMask::SINK_INPUT
        | protocol::SubscriptionMask::SOURCE
        | protocol::SubscriptionMask::SERVER;
    events.send(&Command::Subscribe(mask))?;
    protocol::read_ack_message(&mut events.socket)?;
    loop {
        let sound = queries.sound()?;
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
