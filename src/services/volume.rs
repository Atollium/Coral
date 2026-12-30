//! The default output's volume, from PulseAudio or PipeWire.
//!
//! One thread waits for the server's events and another sends changes, so the
//! event loop never blocks on the server and nothing polls.

use std::{ffi::CString, io::BufReader, os::unix::net::UnixStream, sync::mpsc, thread};

use pulseaudio::protocol::{self, Command};
use smithay_client_toolkit::reexports::calloop::channel;

#[derive(Clone, Copy, PartialEq)]
pub struct Output {
    channels: protocol::ChannelVolume,
    pub muted: bool,
}

impl Output {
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

/// Sends changes to the server.
pub struct Control(mpsc::Sender<Command>);

impl Control {
    pub fn set_volume(&self, output: Output) {
        let params = protocol::SetDeviceVolumeParams {
            device_index: None,
            device_name: Some(protocol::DEFAULT_SINK.to_owned()),
            volume: output.channels,
        };
        // It fails only once the server is gone.
        let _ = self.0.send(Command::SetSinkVolume(params));
    }

    pub fn set_muted(&self, mute: bool) {
        let params = protocol::SetDeviceMuteParams {
            device_index: None,
            device_name: Some(protocol::DEFAULT_SINK.to_owned()),
            mute,
        };
        let _ = self.0.send(Command::SetSinkMute(params));
    }
}

/// Reports the output now and after every change, or None when there is none.
// shortcut: no reconnecting, so after the sound server restarts the widget
// stays hidden until Coral restarts.
pub fn start(updates: channel::Sender<Option<Output>>) -> Control {
    let (sender, commands) = mpsc::channel();
    thread::spawn(move || {
        if let Err(error) = listen(&updates) {
            eprintln!("coral: volume is off: {error}");
        }
        let _ = updates.send(None);
    });
    thread::spawn(move || {
        if let Err(error) = write(commands) {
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

    fn output(&mut self) -> Result<Option<Output>, Failure> {
        self.send(&Command::GetSinkInfo(protocol::GetSinkInfo {
            index: None,
            name: Some(protocol::DEFAULT_SINK.to_owned()),
        }))?;
        match protocol::read_reply_message::<protocol::SinkInfo>(&mut self.socket, self.version) {
            Ok((_, sink)) => Ok(Some(Output {
                channels: sink.cvolume,
                muted: sink.muted,
            })),
            // There is no output device.
            Err(protocol::ProtocolError::ServerError(_)) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
}

fn listen(updates: &channel::Sender<Option<Output>>) -> Result<(), Failure> {
    // Events and replies get a connection each, so they never mix.
    let mut events = Connection::open()?;
    let mut queries = Connection::open()?;
    let mask = protocol::SubscriptionMask::SINK | protocol::SubscriptionMask::SERVER;
    events.send(&Command::Subscribe(mask))?;
    protocol::read_ack_message(&mut events.socket)?;
    loop {
        if updates.send(queries.output()?).is_err() {
            return Ok(());
        }
        protocol::read_command_message(&mut events.socket, events.version)?;
    }
}

fn write(commands: mpsc::Receiver<Command>) -> Result<(), Failure> {
    let mut server = None;
    for command in commands {
        // Connect on the first change, not before.
        let server = match &mut server {
            Some(server) => server,
            None => server.insert(Connection::open()?),
        };
        server.send(&command)?;
        match protocol::read_ack_message(&mut server.socket) {
            // A refused change leaves the server as it was.
            Ok(_) | Err(protocol::ProtocolError::ServerError(_)) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}
