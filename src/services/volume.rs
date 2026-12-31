use std::{
    ffi::CString,
    io::BufReader,
    os::unix::net::UnixStream,
    sync::{mpsc, Arc, Mutex, PoisonError},
    thread,
    time::Duration,
};

use pulseaudio::protocol::{self, Command};
use smithay_client_toolkit::reexports::calloop::channel;

const RAMP_GAP: Duration = Duration::from_millis(10);
const RAMP_STEPS: u32 = 6;
pub const FULL_PERCENT: u32 = 100;

#[derive(Clone, Copy, PartialEq)]
pub struct Level {
    channels: protocol::ChannelVolume,
    pub muted: bool,
}

impl Level {
    pub fn percent(&self) -> u32 {
        let loudest = self
            .channels
            .channels()
            .iter()
            .map(|volume| volume.as_u32())
            .max();
        let full = u64::from(protocol::Volume::NORM.as_u32());
        ((u64::from(loudest.unwrap_or(0)) * u64::from(FULL_PERCENT) + full / 2) / full) as u32
    }

    pub fn at(&self, percent: u32) -> Self {
        let full = u64::from(protocol::Volume::NORM.as_u32());
        let target = u64::from(percent) * full / u64::from(FULL_PERCENT);
        let old = self.channels.channels();
        let loudest = old
            .iter()
            .map(|volume| u64::from(volume.as_u32()))
            .max()
            .unwrap_or(0);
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

#[derive(Clone, PartialEq)]
pub struct App {
    pub stream: u32,
    pub name: String,
    pub ids: Vec<String>,
    pub level: Level,
}

#[derive(Clone, PartialEq)]
pub struct Device {
    pub name: CString,
    pub label: String,
    pub current: bool,
}

#[derive(Clone, Default, PartialEq)]
pub struct Sound {
    pub output: Option<Level>,
    pub input: Option<Level>,
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
    pub apps: Vec<App>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Target {
    Output,
    Input,
    App(u32),
}

enum Change {
    Volume(Target, protocol::ChannelVolume),
    Mute(Target, bool, protocol::ChannelVolume),
    Default(Target, CString),
}

impl Change {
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
            Change::Mute(Target::Output, mute, _) => Command::SetSinkMute(mute_of(output(), mute)),
            Change::Mute(Target::Input, mute, _) => Command::SetSourceMute(mute_of(input(), mute)),
            Change::Mute(Target::App(index), mute, _) => {
                Command::SetSinkInputMute(protocol::SetStreamMuteParams { index, mute })
            }
            Change::Default(Target::Input, name) => Command::SetDefaultSource(name),
            Change::Default(_, name) => Command::SetDefaultSink(name),
        }
    }
}

pub struct Control(mpsc::Sender<Change>);

impl Control {
    pub fn set_volume(&self, target: Target, to: Level) {
        let change = Change::Volume(target, to.channels);
        let _ = self.0.send(change);
    }

    pub fn set_muted(&self, target: Target, mute: bool, level: Level) {
        let _ = self.0.send(Change::Mute(target, mute, level.channels));
    }

    pub fn set_default(&self, target: Target, name: CString) {
        let _ = self.0.send(Change::Default(target, name));
    }
}

pub fn start(updates: channel::Sender<Sound>) -> Control {
    let (sender, changes) = mpsc::channel();
    let changing = Arc::new(Mutex::new(()));
    let reading = changing.clone();
    thread::spawn(move || {
        if let Err(error) = listen(&updates, &reading) {
            eprintln!("coral: volume is off: {error}");
        }
        let _ = updates.send(Sound::default());
    });
    thread::spawn(move || {
        if let Err(error) = write(changes, &changing) {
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
        let mut properties = protocol::Props::new();
        properties.set(protocol::Prop::ApplicationName, CString::from(c"Coral"));
        this.send(&Command::SetClientName(properties))?;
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

    fn change(&mut self, change: Change) -> Result<(), Failure> {
        self.send(&change.command())?;
        match protocol::read_ack_message(&mut self.socket) {
            Ok(_) | Err(protocol::ProtocolError::ServerError(_)) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    fn ramp(
        &mut self,
        target: Target,
        from: protocol::ChannelVolume,
        to: protocol::ChannelVolume,
    ) -> Result<(), Failure> {
        for (number, step) in ramp(from, to).into_iter().enumerate() {
            if number > 0 {
                thread::sleep(RAMP_GAP);
            }
            self.change(Change::Volume(target, step))?;
        }
        Ok(())
    }

    fn apply(&mut self, change: Change) -> Result<(), Failure> {
        match change {
            Change::Mute(target, true, level) => self.mute(target, level),
            Change::Mute(target, false, level) => self.unmute(target, level),
            Change::Volume(..) | Change::Default(..) => self.change(change),
        }
    }

    fn mute(&mut self, target: Target, level: protocol::ChannelVolume) -> Result<(), Failure> {
        self.ramp(target, level, silent(level))?;
        self.change(Change::Mute(target, true, level))?;
        self.change(Change::Volume(target, level))
    }

    fn unmute(&mut self, target: Target, level: protocol::ChannelVolume) -> Result<(), Failure> {
        let silence = silent(level);
        self.change(Change::Volume(target, silence))?;
        self.change(Change::Mute(target, false, level))?;
        self.ramp(target, silence, level)
    }

    fn wait_for_event(&mut self) -> Result<(), Failure> {
        loop {
            protocol::read_command_message(&mut self.socket, self.version)?;
            if self.socket.buffer().is_empty() {
                return Ok(());
            }
        }
    }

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
                .map(|other| device(other.name, other.description, &sink.name))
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
        if let Some(source) = source.filter(|found| found.monitor_of_sink_index.is_none()) {
            sound.input = Some(Level {
                channels: source.cvolume,
                muted: source.muted,
            });
            sound.inputs = sources
                .into_iter()
                .filter(|other| other.monitor_of_sink_index.is_none())
                .map(|other| device(other.name, other.description, &source.name))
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
            .filter(|stream| stream.has_volume && stream.volume_writable)
            .filter(|stream| stream.props.get_bytes(c"node.link-group").is_none())
            .map(app)
            .collect();
        apps.sort_by_key(|app| app.stream);
        Ok(apps)
    }
}

fn property(stream: &protocol::SinkInputInfo, key: protocol::Prop) -> Option<String> {
    let bytes = stream.props.get(key)?;
    let bytes = bytes.strip_suffix(&[0]).unwrap_or(bytes);
    Some(String::from_utf8_lossy(bytes).into_owned()).filter(|value| !value.is_empty())
}

fn app(stream: protocol::SinkInputInfo) -> App {
    let name = property(&stream, protocol::Prop::ApplicationName)
        .unwrap_or_else(|| stream.name.to_string_lossy().into_owned());
    let ids = [
        property(&stream, protocol::Prop::ApplicationId),
        property(&stream, protocol::Prop::ApplicationIconName),
        property(&stream, protocol::Prop::ApplicationProcessBinary),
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

fn listen(updates: &channel::Sender<Sound>, changing: &Mutex<()>) -> Result<(), Failure> {
    let mut events = Connection::open()?;
    let mut queries = Connection::open()?;
    let mask = protocol::SubscriptionMask::SINK
        | protocol::SubscriptionMask::SINK_INPUT
        | protocol::SubscriptionMask::SOURCE
        | protocol::SubscriptionMask::SERVER;
    events.send(&Command::Subscribe(mask))?;
    protocol::read_ack_message(&mut events.socket)?;
    while report(&mut queries, updates, changing)? {
        events.wait_for_event()?;
    }
    Ok(())
}

fn report(
    queries: &mut Connection,
    updates: &channel::Sender<Sound>,
    changing: &Mutex<()>,
) -> Result<bool, Failure> {
    let _held = changing.lock().unwrap_or_else(PoisonError::into_inner);
    let sound = queries.sound()?;
    Ok(updates.send(sound).is_ok())
}

fn write(changes: mpsc::Receiver<Change>, changing: &Mutex<()>) -> Result<(), Failure> {
    let mut server = None;
    while let Ok(first) = changes.recv() {
        let batch = merged(first, changes.try_iter());
        let server = match &mut server {
            Some(server) => server,
            None => server.insert(Connection::open()?),
        };
        let _held = changing.lock().unwrap_or_else(PoisonError::into_inner);
        for change in batch {
            server.apply(change)?;
        }
    }
    Ok(())
}

fn merged(first: Change, rest: impl Iterator<Item = Change>) -> Vec<Change> {
    let mut batch = vec![first];
    for change in rest {
        match (batch.last_mut(), &change) {
            (Some(Change::Volume(last, end)), Change::Volume(target, to)) if last == target => {
                *end = *to
            }
            _ => batch.push(change),
        }
    }
    batch
}

fn silent(volume: protocol::ChannelVolume) -> protocol::ChannelVolume {
    let mut silent = protocol::ChannelVolume::empty();
    for _ in volume.channels() {
        silent.push(protocol::Volume::MUTED);
    }
    silent
}

fn ramp(
    from: protocol::ChannelVolume,
    to: protocol::ChannelVolume,
) -> Vec<protocol::ChannelVolume> {
    let (old, new) = (from.channels(), to.channels());
    if old.len() != new.len() {
        return vec![to];
    }
    let pairs = || {
        old.iter()
            .zip(new)
            .map(|(start, end)| (start.as_u32(), end.as_u32()))
    };
    let count = if from == to { 1 } else { RAMP_STEPS };
    (1..=count)
        .map(|number| {
            let mut step = protocol::ChannelVolume::empty();
            for (start, end) in pairs() {
                let (start, end) = (i64::from(start), i64::from(end));
                let raw = start + (end - start) * i64::from(number) / i64::from(count);
                step.push(protocol::Volume::from_u32_clamped(raw as u32));
            }
            step
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fade_ends_on_the_target() {
        let volume = |raw| {
            let mut volume = protocol::ChannelVolume::empty();
            volume.push(protocol::Volume::from_u32_clamped(raw));
            volume
        };
        let full = protocol::Volume::NORM.as_u32();
        let jump = ramp(volume(0), volume(full));
        assert_eq!(jump.len(), RAMP_STEPS as usize);
        assert!(jump.last() == Some(&volume(full)));
        let scroll = ramp(volume(full), volume(full - full / 20));
        assert_eq!(scroll.len(), RAMP_STEPS as usize);
        assert_eq!(ramp(volume(full), volume(full)).len(), 1);
    }
}
