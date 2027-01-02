use std::{
    env, fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    thread,
};

use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
use serde::{Deserialize, Serialize};
use smithay_client_toolkit::{
    reexports::{calloop::channel::Sender, client::QueueHandle},
    shell::wlr_layer::Anchor,
};

use crate::{
    app::Coral,
    ui::{
        motion,
        theme::{Accent, Theme},
    },
    widgets::clock,
};

const EVENT_SPACE: usize = 4096;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub accent: Accent,
    pub theme: Appearance,
    pub bar: Position,
    pub clock: Hours,
    pub reduced_motion: bool,
    pub hide_date: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    #[default]
    Bottom,
    Top,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub enum Hours {
    #[default]
    #[serde(rename = "24-hour")]
    TwentyFour,
    #[serde(rename = "12-hour")]
    Twelve,
}

fn file() -> Option<PathBuf> {
    let directory = env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(directory.join("coral/config.toml"))
}

impl Config {
    pub fn load(arguments: &[String]) -> Self {
        Self::read(file().as_deref())
            .unwrap_or_default()
            .overridden_by(arguments)
    }

    fn read(path: Option<&Path>) -> Option<Self> {
        let Some(path) = path else {
            return Some(Self::default());
        };
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Some(Self::default()),
            Err(error) => {
                eprintln!("coral: could not read {}: {error}", path.display());
                return None;
            }
        };
        toml::from_str(&text)
            .inspect_err(|error| eprintln!("coral: ignoring {}: {error}", path.display()))
            .ok()
    }

    pub fn save(change: impl FnOnce(&mut Self)) -> Result<(), String> {
        let path = file().ok_or("No home folder")?;
        let mut config = Self::read(Some(&path)).ok_or("Fix config.toml before saving")?;
        change(&mut config);
        config.write(&path)
    }

    pub fn reset() -> Result<(), String> {
        let path = file().ok_or("No home folder")?;
        Self::default().write(&path)
    }

    fn write(&self, path: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|error| error.to_string())?;
        path.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(path, text))
            .map_err(|error| {
                eprintln!("coral: could not save {}: {error}", path.display());
                "Could not save config.toml".into()
            })
    }

    fn overridden_by(mut self, arguments: &[String]) -> Self {
        let has_flag = |flag: &str| arguments.iter().any(|argument| argument == flag);
        if has_flag("--light") {
            self.theme = Appearance::Light;
        }
        if has_flag("--top") {
            self.bar = Position::Top;
        }
        self.reduced_motion |= has_flag("--reduced-motion");
        self
    }

    pub fn theme(&self) -> Theme {
        match self.theme {
            Appearance::Dark => Theme::dark(self.accent),
            Appearance::Light => Theme::light(self.accent),
        }
    }

    pub fn edge(&self) -> Anchor {
        match self.bar {
            Position::Bottom => Anchor::BOTTOM,
            Position::Top => Anchor::TOP,
        }
    }

    pub fn apply_globals(&self) {
        motion::set_reduced(self.reduced_motion);
        clock::use_twelve_hours(self.clock == Hours::Twelve);
        clock::hide_date(self.hide_date);
    }
}

pub fn watch(arguments: Vec<String>, current: Config, updates: Sender<Config>) {
    let Some(path) = file() else {
        return;
    };
    thread::spawn(move || {
        if let Err(error) = follow(&path, &arguments, current, &updates) {
            eprintln!("coral: the config file is no longer reloaded: {error}");
        }
    });
}

fn follow(
    path: &Path,
    arguments: &[String],
    mut current: Config,
    updates: &Sender<Config>,
) -> io::Result<()> {
    loop {
        let events = inotify::init(CreateFlags::CLOEXEC)?;
        add_watches(&events, path)?;
        let changed = Config::read(Some(path))
            .map(|config| config.overridden_by(arguments))
            .filter(|config| *config != current);
        if let Some(config) = changed {
            current = config;
            let _ = updates.send(config);
        }
        rustix::io::read(&events, &mut [0u8; EVENT_SPACE])?;
    }
}

fn add_watches(events: &rustix::fd::OwnedFd, path: &Path) -> io::Result<()> {
    let Some(directory) = path.parent() else {
        return Err(ErrorKind::NotFound.into());
    };
    let entries =
        WatchFlags::CLOSE_WRITE | WatchFlags::CREATE | WatchFlags::DELETE | WatchFlags::MOVE;
    if inotify::add_watch(events, directory, entries).is_err() {
        let above = directory.parent().ok_or(ErrorKind::NotFound)?;
        inotify::add_watch(events, above, entries)?;
    }
    let _ = inotify::add_watch(events, path, WatchFlags::CLOSE_WRITE);
    Ok(())
}

impl Coral {
    pub fn apply_config(&mut self, qh: &QueueHandle<Self>, config: Config) {
        self.close_launcher(qh);
        self.closing_overlay = None;
        self.take_popup(qh);
        self.closing_popup = None;
        config.apply_globals();
        self.config = config;
        self.restyle(qh, config.theme(), config.edge());
        self.tick_clock(qh);
        self.refresh_settings(qh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_keys_keep_their_defaults() {
        let config: Config = toml::from_str("accent = \"pink\"\nclock = \"12-hour\"").unwrap();
        let expected = Config {
            accent: Accent::Pink,
            clock: Hours::Twelve,
            ..Config::default()
        };
        assert_eq!(config, expected);
        assert!(toml::from_str::<Config>("acent = \"pink\"").is_err());
    }
}
