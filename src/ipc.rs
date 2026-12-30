//! `coral ...` commands, sent to the running shell over a socket. Bind
//! them to keys in the compositor.

use std::{
    env,
    io::{self, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    time::Duration,
};

use smithay_client_toolkit::reexports::calloop::{
    generic::Generic, Interest, LoopHandle, Mode, PostAction,
};

use crate::app::Coral;

#[derive(Debug, PartialEq)]
pub enum Command {
    /// Give the taskbar the keyboard.
    Focus,
    /// Act as a click on the button at this place, counting from 1.
    Activate(usize),
    Launcher,
}

pub fn parse(line: &str) -> Option<Command> {
    let words: Vec<_> = line.split_whitespace().collect();
    match words[..] {
        ["launcher"] => Some(Command::Launcher),
        ["taskbar", "focus"] => Some(Command::Focus),
        ["taskbar", "activate", number] => number
            .parse()
            .ok()
            .filter(|&n| n > 0)
            .map(Command::Activate),
        _ => None,
    }
}

/// One socket for each Wayland session.
fn socket() -> Option<PathBuf> {
    let runtime = env::var_os("XDG_RUNTIME_DIR")?;
    let display = env::var_os("WAYLAND_DISPLAY")?;
    let display = Path::new(&display).file_name()?.to_str()?;
    Some(PathBuf::from(runtime).join(format!("coral-{display}.sock")))
}

pub fn send(line: &str) -> io::Result<()> {
    let path = socket().ok_or_else(|| io::Error::other("no Wayland session"))?;
    UnixStream::connect(path)?.write_all(line.as_bytes())
}

pub fn listen(handle: &LoopHandle<'static, Coral>) -> io::Result<()> {
    let path = socket().ok_or_else(|| io::Error::other("no Wayland session"))?;
    if UnixStream::connect(&path).is_ok() {
        return Err(io::Error::other("another Coral already takes them"));
    }
    // Left behind by a Coral that was killed.
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(path)?;
    listener.set_nonblocking(true)?;
    let source = Generic::new(listener, Interest::READ, Mode::Level);
    handle
        .insert_source(source, |_, listener, coral: &mut Coral| {
            while let Ok((stream, _)) = listener.accept() {
                let mut line = String::new();
                // A slow or endless sender must not stall the shell.
                let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
                let _ = stream.take(64).read_to_string(&mut line);
                if let Some(command) = parse(&line) {
                    coral.command(command);
                }
            }
            Ok(PostAction::Continue)
        })
        .map_err(|error| io::Error::other(error.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_commands() {
        assert_eq!(parse("launcher"), Some(Command::Launcher));
        assert_eq!(parse("taskbar focus"), Some(Command::Focus));
        assert_eq!(parse("taskbar activate 3"), Some(Command::Activate(3)));
        assert_eq!(parse("taskbar activate 0"), None);
        assert_eq!(parse("taskbar focus now"), None);
    }
}
