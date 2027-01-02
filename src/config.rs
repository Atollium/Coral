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
    pub show_seconds: bool,
    pub launcher_tab: LauncherTab,
    // A table, so it has to stay last for the file to be written.
    pub widgets: Widgets,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Widget {
    Launcher,
    Notifications,
    Clipboard,
    Volume,
    Network,
    Bluetooth,
    Battery,
    Clock,
    Desktop,
}

impl Widget {
    pub fn hideable(self) -> bool {
        !matches!(self, Self::Launcher | Self::Clock)
    }
}

const COUNT: usize = 9;
// The default order. The first `DEFAULT_LEFT` start on the left.
pub const WIDGETS: [Widget; COUNT] = [
    Widget::Launcher,
    Widget::Notifications,
    Widget::Clipboard,
    Widget::Volume,
    Widget::Network,
    Widget::Bluetooth,
    Widget::Battery,
    Widget::Clock,
    Widget::Desktop,
];
const DEFAULT_LEFT: usize = 3;

/// Every widget once: those on the left of the apps, then those on the right.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(from = "Sides", into = "Sides")]
pub struct Widgets {
    order: [Widget; COUNT],
    split: usize,
    /// One bit for each widget kept off the bar.
    hidden: u16,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
struct Sides {
    left: Vec<Widget>,
    right: Vec<Widget>,
    hidden: Vec<Widget>,
}

impl Default for Widgets {
    fn default() -> Self {
        Self {
            order: WIDGETS,
            split: DEFAULT_LEFT,
            hidden: 0,
        }
    }
}

// A widget named twice counts once; one left out goes to its usual side.
impl From<Sides> for Widgets {
    fn from(sides: Sides) -> Self {
        let named: Vec<Widget> = sides.left.iter().chain(&sides.right).copied().collect();
        let (mut left, mut right) = (Vec::new(), Vec::new());
        for (widgets, side) in [(sides.left, &mut left), (sides.right, &mut right)] {
            for widget in widgets {
                if !side.contains(&widget) {
                    side.push(widget);
                }
            }
        }
        right.retain(|widget| !left.contains(widget));
        for (index, widget) in WIDGETS.into_iter().enumerate() {
            if !named.contains(&widget) {
                let side = if index < DEFAULT_LEFT {
                    &mut left
                } else {
                    &mut right
                };
                side.push(widget);
            }
        }
        let split = left.len();
        left.append(&mut right);
        Self {
            order: std::array::from_fn(|index| left[index]),
            split,
            hidden: sides.hidden.iter().fold(0, |bits, &w| bits | 1 << w as u16),
        }
    }
}

impl From<Widgets> for Sides {
    fn from(widgets: Widgets) -> Self {
        Self {
            left: widgets.left().to_vec(),
            right: widgets.right().to_vec(),
            hidden: WIDGETS.into_iter().filter(|&w| !widgets.shows(w)).collect(),
        }
    }
}

impl Widgets {
    pub fn left(&self) -> &[Widget] {
        &self.order[..self.split]
    }

    pub fn right(&self) -> &[Widget] {
        &self.order[self.split..]
    }

    pub fn on_right(&self, widget: Widget) -> bool {
        self.right().contains(&widget)
    }

    pub fn shows(&self, widget: Widget) -> bool {
        !widget.hideable() || self.hidden & (1 << widget as u16) == 0
    }

    pub fn toggle(&mut self, widget: Widget) {
        self.hidden ^= 1 << widget as u16;
    }

    /// Puts a widget on a side, `at` places from that side's start.
    pub fn insert(&mut self, widget: Widget, right: bool, at: usize) {
        let keep = |side: &[Widget]| -> Vec<Widget> {
            side.iter()
                .copied()
                .filter(|&other| other != widget)
                .collect()
        };
        let mut sides = Sides {
            left: keep(self.left()),
            right: keep(self.right()),
            hidden: Vec::new(),
        };
        let side = if right {
            &mut sides.right
        } else {
            &mut sides.left
        };
        side.insert(at.min(side.len()), widget);
        let hidden = self.hidden;
        *self = sides.into();
        self.hidden = hidden;
    }

    pub fn insert_among(&mut self, widget: Widget, right: bool, at: usize, absent: &[Widget]) {
        let side = if right { self.right() } else { self.left() };
        let place = side
            .iter()
            .filter(|&&other| other != widget)
            .enumerate()
            .filter(|(_, other)| !absent.contains(other))
            .nth(at)
            .map_or(side.len(), |(place, _)| place);
        self.insert(widget, right, place);
    }

    fn offered(&self, absent: &[Widget]) -> [Vec<Widget>; 2] {
        [self.left(), self.right()].map(|side| {
            side.iter()
                .copied()
                .filter(|widget| !absent.contains(widget))
                .collect()
        })
    }

    pub fn step_among(&mut self, widget: Widget, absent: &[Widget]) {
        let before = self.offered(absent);
        for _ in 0..COUNT {
            self.step(widget);
            if self.offered(absent) != before {
                return;
            }
        }
    }

    /// Moves a widget one place down the list: past the end of the left side it
    /// joins the right, and from the very end it returns to the top.
    pub fn step(&mut self, widget: Widget) {
        let right = self.on_right(widget);
        let side = if right { self.right() } else { self.left() };
        let Some(at) = side.iter().position(|&other| other == widget) else {
            return;
        };
        if at + 1 < side.len() {
            self.insert(widget, right, at + 1);
        } else {
            self.insert(widget, !right, 0);
        }
    }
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
#[serde(rename_all = "lowercase")]
pub enum LauncherTab {
    #[default]
    All,
    Pinned,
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

    /// The config file, created first if there is none. An existing one is left as it is.
    pub fn ensure_file() -> Result<PathBuf, String> {
        let path = file().ok_or("No home folder")?;
        if !path.exists() {
            Self::default().write(&path)?;
        }
        Ok(path)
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
        clock::show_seconds(self.show_seconds);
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
        if config.widgets != self.config.widgets {
            for bar in &mut self.bars {
                bar.rearrange(self.config.widgets);
            }
        }
        self.config = config;
        self.restyle(qh, config.theme(), config.edge());
        self.move_toast(qh);
        self.tick_clock(qh);
        self.start_clock();
        self.refresh_settings(qh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widgets_move_and_survive_the_file() {
        let mut config = Config::default();
        config.widgets.insert(Widget::Launcher, true, 1);
        config.widgets.insert(Widget::Clock, false, 0);
        assert_eq!(
            config.widgets.left(),
            [Widget::Clock, Widget::Notifications, Widget::Clipboard]
        );
        assert_eq!(
            config.widgets.right()[..2],
            [Widget::Volume, Widget::Launcher]
        );
        config.widgets.step(Widget::Clipboard);
        assert_eq!(config.widgets.right()[0], Widget::Clipboard);
        let text = toml::to_string(&config).unwrap();
        assert_eq!(toml::from_str::<Config>(&text).unwrap(), config);

        let partial: Config =
            toml::from_str("[widgets]\nright = [\"launcher\", \"launcher\"]").unwrap();
        assert_eq!(partial.widgets.right()[0], Widget::Launcher);
        assert_eq!(partial.widgets.left().len(), 2);
    }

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
