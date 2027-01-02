use std::{
    fs::{self, File},
    io,
    os::unix::fs::FileExt,
    path::{Path, PathBuf},
    str, thread,
};

use rustix::event::{poll, PollFd, PollFlags};
use smithay_client_toolkit::reexports::calloop::channel::Sender;

const DEVICES: &str = "/sys/class/backlight";
const NUMBER_LENGTH: usize = 16;
const FULL_PERCENT: u64 = 100;

#[derive(Clone, Copy)]
pub struct Change {
    pub before: u8,
    pub now: u8,
}

pub fn start(updates: Sender<Change>) {
    let Some(device) = first_device() else {
        return;
    };
    thread::spawn(move || {
        if let Err(error) = watch(&device, &updates) {
            eprintln!("coral: brightness pop-up is off: {error}");
        }
    });
}

fn first_device() -> Option<PathBuf> {
    let devices = fs::read_dir(DEVICES).ok()?;
    devices.flatten().map(|device| device.path()).min()
}

fn watch(device: &Path, updates: &Sender<Change>) -> io::Result<()> {
    let most = number(&File::open(device.join("max_brightness"))?)?;
    let current = File::open(device.join("actual_brightness"))?;
    let mut before = percent(number(&current)?, most);
    loop {
        poll(&mut [PollFd::new(&current, PollFlags::PRI)], None)?;
        let now = percent(number(&current)?, most);
        if now != before {
            let _ = updates.send(Change { before, now });
            before = now;
        }
    }
}

fn number(file: &File) -> io::Result<u64> {
    let mut text = [0; NUMBER_LENGTH];
    let length = file.read_at(&mut text, 0)?;
    str::from_utf8(&text[..length])
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .ok_or_else(|| io::ErrorKind::InvalidData.into())
}

fn percent(raw: u64, most: u64) -> u8 {
    let most = most.max(1);
    ((raw * FULL_PERCENT + most / 2) / most).min(FULL_PERCENT) as u8
}
