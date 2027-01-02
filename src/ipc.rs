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
    Focus,
    Activate(usize),
    Launcher,
    Notifications,
    Calendar,
    Clipboard,
    Settings,
    Timer(Duration),
    ToggleTimer,
    ResetTimer,
    ToggleStopwatch,
    ResetStopwatch,
}

const UNITS: [(char, u64); 3] = [('h', 60 * 60), ('m', 60), ('s', 1)];
const BARE_SECONDS: u64 = 60;

fn length(text: &str) -> Option<Duration> {
    if let Ok(minutes) = text.parse::<u64>() {
        return positive(minutes.checked_mul(BARE_SECONDS)?);
    }
    let mut rest = text;
    let mut total: u64 = 0;
    for (unit, seconds) in UNITS {
        let Some((number, after)) = rest.split_once(unit) else {
            continue;
        };
        let part = number.parse::<u64>().ok()?.checked_mul(seconds)?;
        total = total.checked_add(part)?;
        rest = after;
    }
    positive(total).filter(|_| rest.is_empty())
}

fn positive(seconds: u64) -> Option<Duration> {
    (seconds > 0).then(|| Duration::from_secs(seconds))
}

pub fn parse(line: &str) -> Option<Command> {
    let words: Vec<_> = line.split_whitespace().collect();
    match words[..] {
        ["launcher"] => Some(Command::Launcher),
        ["notifications"] => Some(Command::Notifications),
        ["calendar"] => Some(Command::Calendar),
        ["clipboard"] => Some(Command::Clipboard),
        ["settings"] => Some(Command::Settings),
        ["timer", "toggle"] => Some(Command::ToggleTimer),
        ["timer", "reset"] => Some(Command::ResetTimer),
        ["timer", text] => length(text).map(Command::Timer),
        ["stopwatch", "toggle"] => Some(Command::ToggleStopwatch),
        ["stopwatch", "reset"] => Some(Command::ResetStopwatch),
        ["taskbar", "focus"] => Some(Command::Focus),
        ["taskbar", "activate", number] => number
            .parse()
            .ok()
            .filter(|&n| n > 0)
            .map(Command::Activate),
        _ => None,
    }
}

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
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(path)?;
    listener.set_nonblocking(true)?;
    let source = Generic::new(listener, Interest::READ, Mode::Level);
    handle
        .insert_source(source, |_, listener, coral: &mut Coral| {
            while let Ok((stream, _)) = listener.accept() {
                let mut line = String::new();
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
        assert_eq!(parse("calendar"), Some(Command::Calendar));
        assert_eq!(parse("taskbar focus"), Some(Command::Focus));
        assert_eq!(parse("taskbar activate 3"), Some(Command::Activate(3)));
        assert_eq!(parse("taskbar activate 0"), None);
        assert_eq!(parse("taskbar focus now"), None);
    }

    #[test]
    fn parses_timer_lengths() {
        let timer = |seconds| Some(Command::Timer(Duration::from_secs(seconds)));
        assert_eq!(parse("timer 10"), timer(600));
        assert_eq!(parse("timer 90s"), timer(90));
        assert_eq!(parse("timer 1h30m"), timer(5400));
        assert_eq!(parse("timer 30m1h"), None);
        assert_eq!(parse("timer 0"), None);
        assert_eq!(parse("timer soon"), None);
    }
}
