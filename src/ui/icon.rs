use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use resvg::{
    tiny_skia::{FilterQuality, Pixmap, PixmapPaint, PixmapRef, Transform},
    usvg,
};

use super::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Launcher,
    App,
    Close,
    More,
    Desktop,
    Search,
    Pin,
    Globe,
    Music,
    Game,
    Code,
    Gear,
    Wrench,
    Power,
    User,
    Moon,
    Restart,
    SignOut,
    VolumeHigh,
    VolumeLow,
    VolumeNone,
    VolumeMuted,
    Microphone,
    MicrophoneMuted,
    WifiHigh,
    WifiMedium,
    WifiLow,
    WifiNone,
    WifiOff,
    Wired,
    Bluetooth,
    BluetoothConnected,
    BluetoothOff,
    Headphones,
    Keyboard,
    Mouse,
    Phone,
    Lock,
    Back,
    Down,
    Next,
    Connect,
    Disconnect,
    Forget,
    Send,
    File,
    Folder,
    Rename,
    Check,
    Bell,
    BellOff,
    Dot,
    Clipboard,
    Play,
    Pause,
    Plus,
    Minus,
    Hourglass,
    Stopwatch,
    BatteryLow,
    BatteryMedium,
    BatteryHigh,
    BatteryCharging,
    Brightness,
    Grip,
    Panel,
    EyeOff,
    Eye,
    Clock,
    Up,
    Unpin,
    GitHub,
    External,
}

impl Icon {
    pub fn badge_side(self) -> u32 {
        match self {
            Icon::Back | Icon::Down | Icon::Next => theme::ICON_S,
            _ => theme::ICON_XS,
        }
    }

    fn svg(self, filled: bool) -> &'static str {
        match (self, filled) {
            (Icon::Grip, false) => include_str!("../../assets/icons/grip.svg"),
            (Icon::Grip, true) => include_str!("../../assets/icons/grip-fill.svg"),
            (Icon::Clock, _) => include_str!("../../assets/icons/clock.svg"),
            (Icon::Up, _) => include_str!("../../assets/icons/caret-up.svg"),
            (Icon::Unpin, _) => include_str!("../../assets/icons/push-pin-slash.svg"),
            (Icon::GitHub, _) => include_str!("../../assets/icons/github.svg"),
            (Icon::External, _) => include_str!("../../assets/icons/external-link.svg"),
            (Icon::Eye, _) => include_str!("../../assets/icons/eye.svg"),
            (Icon::EyeOff, _) => include_str!("../../assets/icons/eye-off.svg"),
            (Icon::Panel, _) => include_str!("../../assets/icons/panel.svg"),
            (Icon::BatteryLow, false) => include_str!("../../assets/icons/battery-low.svg"),
            (Icon::BatteryLow, true) => include_str!("../../assets/icons/battery-low-fill.svg"),
            (Icon::BatteryMedium, false) => include_str!("../../assets/icons/battery-medium.svg"),
            (Icon::BatteryMedium, true) => {
                include_str!("../../assets/icons/battery-medium-fill.svg")
            }
            (Icon::BatteryHigh, false) => include_str!("../../assets/icons/battery-high.svg"),
            (Icon::BatteryHigh, true) => include_str!("../../assets/icons/battery-high-fill.svg"),
            (Icon::BatteryCharging, false) => {
                include_str!("../../assets/icons/battery-charging.svg")
            }
            (Icon::BatteryCharging, true) => {
                include_str!("../../assets/icons/battery-charging-fill.svg")
            }
            (Icon::Brightness, false) => include_str!("../../assets/icons/brightness.svg"),
            (Icon::Brightness, true) => include_str!("../../assets/icons/brightness-fill.svg"),
            (Icon::Play, false) => include_str!("../../assets/icons/play.svg"),
            (Icon::Play, true) => include_str!("../../assets/icons/play-fill.svg"),
            (Icon::Pause, false) => include_str!("../../assets/icons/pause.svg"),
            (Icon::Pause, true) => include_str!("../../assets/icons/pause-fill.svg"),
            (Icon::Plus, false) => include_str!("../../assets/icons/plus.svg"),
            (Icon::Plus, true) => include_str!("../../assets/icons/plus-fill.svg"),
            (Icon::Minus, false) => include_str!("../../assets/icons/minus.svg"),
            (Icon::Minus, true) => include_str!("../../assets/icons/minus-fill.svg"),
            (Icon::Hourglass, false) => include_str!("../../assets/icons/hourglass.svg"),
            (Icon::Hourglass, true) => include_str!("../../assets/icons/hourglass-fill.svg"),
            (Icon::Stopwatch, false) => include_str!("../../assets/icons/stopwatch.svg"),
            (Icon::Stopwatch, true) => include_str!("../../assets/icons/stopwatch-fill.svg"),
            (Icon::Bell, false) => include_str!("../../assets/icons/bell.svg"),
            (Icon::Bell, true) => include_str!("../../assets/icons/bell-fill.svg"),
            (Icon::BellOff, false) => include_str!("../../assets/icons/bell-slash.svg"),
            (Icon::BellOff, true) => include_str!("../../assets/icons/bell-slash-fill.svg"),
            (Icon::Clipboard, false) => include_str!("../../assets/icons/clipboard.svg"),
            (Icon::Clipboard, true) => include_str!("../../assets/icons/clipboard-fill.svg"),
            (Icon::Dot, false) => include_str!("../../assets/icons/dot-outline.svg"),
            (Icon::Dot, true) => include_str!("../../assets/icons/dot-outline-fill.svg"),
            (Icon::Launcher, false) => include_str!("../../assets/icons/squares-four.svg"),
            (Icon::Launcher, true) => include_str!("../../assets/icons/squares-four-fill.svg"),
            (Icon::App, false) => include_str!("../../assets/icons/app-window.svg"),
            (Icon::App, true) => include_str!("../../assets/icons/app-window-fill.svg"),
            (Icon::Close, false) => include_str!("../../assets/icons/x.svg"),
            (Icon::Close, true) => include_str!("../../assets/icons/x-fill.svg"),
            (Icon::More, false) => include_str!("../../assets/icons/dots-three.svg"),
            (Icon::More, true) => include_str!("../../assets/icons/dots-three-fill.svg"),
            (Icon::Desktop, false) => include_str!("../../assets/icons/desktop.svg"),
            (Icon::Desktop, true) => include_str!("../../assets/icons/desktop-fill.svg"),
            (Icon::Pin, false) => include_str!("../../assets/icons/push-pin.svg"),
            (Icon::Pin, true) => include_str!("../../assets/icons/push-pin-fill.svg"),
            (Icon::Globe, false) => include_str!("../../assets/icons/globe.svg"),
            (Icon::Globe, true) => include_str!("../../assets/icons/globe-fill.svg"),
            (Icon::Music, false) => include_str!("../../assets/icons/music-notes.svg"),
            (Icon::Music, true) => include_str!("../../assets/icons/music-notes-fill.svg"),
            (Icon::Game, false) => include_str!("../../assets/icons/game-controller.svg"),
            (Icon::Game, true) => include_str!("../../assets/icons/game-controller-fill.svg"),
            (Icon::Code, false) => include_str!("../../assets/icons/code.svg"),
            (Icon::Code, true) => include_str!("../../assets/icons/code-fill.svg"),
            (Icon::Gear, false) => include_str!("../../assets/icons/gear-six.svg"),
            (Icon::Gear, true) => include_str!("../../assets/icons/gear-six-fill.svg"),
            (Icon::Wrench, false) => include_str!("../../assets/icons/wrench.svg"),
            (Icon::Wrench, true) => include_str!("../../assets/icons/wrench-fill.svg"),
            (Icon::Power, false) => include_str!("../../assets/icons/power.svg"),
            (Icon::Power, true) => include_str!("../../assets/icons/power-fill.svg"),
            (Icon::User, false) => include_str!("../../assets/icons/user-circle.svg"),
            (Icon::User, true) => include_str!("../../assets/icons/user-circle-fill.svg"),
            (Icon::Moon, false) => include_str!("../../assets/icons/moon.svg"),
            (Icon::Moon, true) => include_str!("../../assets/icons/moon-fill.svg"),
            (Icon::Restart, false) => include_str!("../../assets/icons/arrows-clockwise.svg"),
            (Icon::Restart, true) => include_str!("../../assets/icons/arrows-clockwise-fill.svg"),
            (Icon::SignOut, false) => include_str!("../../assets/icons/sign-out.svg"),
            (Icon::SignOut, true) => include_str!("../../assets/icons/sign-out-fill.svg"),
            (Icon::VolumeHigh, false) => include_str!("../../assets/icons/speaker-high.svg"),
            (Icon::VolumeHigh, true) => include_str!("../../assets/icons/speaker-high-fill.svg"),
            (Icon::VolumeLow, false) => include_str!("../../assets/icons/speaker-low.svg"),
            (Icon::VolumeLow, true) => include_str!("../../assets/icons/speaker-low-fill.svg"),
            (Icon::VolumeNone, false) => include_str!("../../assets/icons/speaker-none.svg"),
            (Icon::VolumeNone, true) => include_str!("../../assets/icons/speaker-none-fill.svg"),
            (Icon::VolumeMuted, false) => include_str!("../../assets/icons/speaker-x.svg"),
            (Icon::VolumeMuted, true) => include_str!("../../assets/icons/speaker-x-fill.svg"),
            (Icon::Microphone, false) => include_str!("../../assets/icons/microphone.svg"),
            (Icon::Microphone, true) => include_str!("../../assets/icons/microphone-fill.svg"),
            (Icon::MicrophoneMuted, false) => {
                include_str!("../../assets/icons/microphone-slash.svg")
            }
            (Icon::MicrophoneMuted, true) => {
                include_str!("../../assets/icons/microphone-slash-fill.svg")
            }
            (Icon::WifiHigh, false) => include_str!("../../assets/icons/wifi-high.svg"),
            (Icon::WifiHigh, true) => include_str!("../../assets/icons/wifi-high-fill.svg"),
            (Icon::WifiMedium, false) => include_str!("../../assets/icons/wifi-medium.svg"),
            (Icon::WifiMedium, true) => include_str!("../../assets/icons/wifi-medium-fill.svg"),
            (Icon::WifiLow, false) => include_str!("../../assets/icons/wifi-low.svg"),
            (Icon::WifiLow, true) => include_str!("../../assets/icons/wifi-low-fill.svg"),
            (Icon::WifiNone, false) => include_str!("../../assets/icons/wifi-none.svg"),
            (Icon::WifiNone, true) => include_str!("../../assets/icons/wifi-none-fill.svg"),
            (Icon::WifiOff, false) => include_str!("../../assets/icons/wifi-slash.svg"),
            (Icon::WifiOff, true) => include_str!("../../assets/icons/wifi-slash-fill.svg"),
            (Icon::Wired, false) => include_str!("../../assets/icons/network.svg"),
            (Icon::Wired, true) => include_str!("../../assets/icons/network-fill.svg"),
            (Icon::Bluetooth, false) => include_str!("../../assets/icons/bluetooth.svg"),
            (Icon::Bluetooth, true) => include_str!("../../assets/icons/bluetooth-fill.svg"),
            (Icon::BluetoothConnected, false) => {
                include_str!("../../assets/icons/bluetooth-connected.svg")
            }
            (Icon::BluetoothConnected, true) => {
                include_str!("../../assets/icons/bluetooth-connected-fill.svg")
            }
            (Icon::BluetoothOff, false) => include_str!("../../assets/icons/bluetooth-slash.svg"),
            (Icon::BluetoothOff, true) => {
                include_str!("../../assets/icons/bluetooth-slash-fill.svg")
            }
            (Icon::Headphones, false) => include_str!("../../assets/icons/headphones.svg"),
            (Icon::Headphones, true) => include_str!("../../assets/icons/headphones-fill.svg"),
            (Icon::Keyboard, false) => include_str!("../../assets/icons/keyboard.svg"),
            (Icon::Keyboard, true) => include_str!("../../assets/icons/keyboard-fill.svg"),
            (Icon::Mouse, false) => include_str!("../../assets/icons/mouse.svg"),
            (Icon::Mouse, true) => include_str!("../../assets/icons/mouse-fill.svg"),
            (Icon::Phone, false) => include_str!("../../assets/icons/device-mobile.svg"),
            (Icon::Phone, true) => include_str!("../../assets/icons/device-mobile-fill.svg"),
            (Icon::Lock, false) => include_str!("../../assets/icons/lock.svg"),
            (Icon::Lock, true) => include_str!("../../assets/icons/lock-fill.svg"),
            (Icon::Back, _) => include_str!("../../assets/icons/caret-left.svg"),
            (Icon::Down, _) => include_str!("../../assets/icons/caret-down.svg"),
            (Icon::Next, _) => include_str!("../../assets/icons/caret-right.svg"),
            (Icon::Connect, false) => include_str!("../../assets/icons/link.svg"),
            (Icon::Connect, true) => include_str!("../../assets/icons/link-fill.svg"),
            (Icon::Disconnect, false) => include_str!("../../assets/icons/link-break.svg"),
            (Icon::Disconnect, true) => include_str!("../../assets/icons/link-break-fill.svg"),
            (Icon::Forget, false) => include_str!("../../assets/icons/trash.svg"),
            (Icon::Forget, true) => include_str!("../../assets/icons/trash-fill.svg"),
            (Icon::Send, false) => include_str!("../../assets/icons/file-arrow-up.svg"),
            (Icon::Send, true) => include_str!("../../assets/icons/file-arrow-up-fill.svg"),
            (Icon::File, false) => include_str!("../../assets/icons/file.svg"),
            (Icon::File, true) => include_str!("../../assets/icons/file-fill.svg"),
            (Icon::Folder, false) => include_str!("../../assets/icons/folder.svg"),
            (Icon::Folder, true) => include_str!("../../assets/icons/folder-fill.svg"),
            (Icon::Rename, false) => include_str!("../../assets/icons/pencil-simple.svg"),
            (Icon::Rename, true) => include_str!("../../assets/icons/pencil-simple-fill.svg"),
            (Icon::Check, false) => include_str!("../../assets/icons/check.svg"),
            (Icon::Check, true) => include_str!("../../assets/icons/check-fill.svg"),
            (Icon::Search, false) => include_str!("../../assets/icons/magnifying-glass.svg"),
            (Icon::Search, true) => include_str!("../../assets/icons/magnifying-glass-fill.svg"),
        }
    }
}

#[derive(Default)]
pub struct Icons {
    cache: HashMap<(Icon, bool, u32, u32), Pixmap>,
    files: HashMap<(PathBuf, u32), Option<Pixmap>>,
}

impl Icons {
    pub fn file(&mut self, path: &Path, size: u32) -> Option<PixmapRef<'_>> {
        self.files
            .entry((path.to_path_buf(), size))
            .or_insert_with(|| load(path, size))
            .as_ref()
            .map(Pixmap::as_ref)
    }

    pub fn forget_tinted(&mut self) {
        self.cache.clear();
    }

    pub fn get(&mut self, icon: Icon, filled: bool, size: u32, color: u32) -> PixmapRef<'_> {
        self.cache
            .entry((icon, filled, size, color))
            .or_insert_with(|| rasterize(icon.svg(filled), size, color))
            .as_ref()
    }
}

fn load(path: &Path, size: u32) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(size, size)?;
    let fit = |width: f32, height: f32| {
        let scale = size as f32 / width.max(height);
        let x = (size as f32 - width * scale) / 2.0;
        let y = (size as f32 - height * scale) / 2.0;
        Transform::from_row(scale, 0.0, 0.0, scale, x, y)
    };
    if path.extension().is_some_and(|e| e == "png") {
        let mut source = Pixmap::load_png(path).ok()?;
        while source.width().max(source.height()) >= 2 * size {
            source = halve(&source)?;
        }
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        };
        let transform = fit(source.width() as f32, source.height() as f32);
        pixmap.draw_pixmap(0, 0, source.as_ref(), &paint, transform, None);
    } else {
        let data = std::fs::read(path).ok()?;
        let tree = usvg::Tree::from_data(
            &data,
            &usvg::Options::default(),
            &usvg::Resolvers::default(),
        )
        .ok()?;
        let transform = fit(tree.size().width(), tree.size().height());
        resvg::render(&tree, transform, &mut pixmap.as_mut());
    }
    for pixel in pixmap.data_mut().as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Some(pixmap)
}

pub fn halve(source: &Pixmap) -> Option<Pixmap> {
    let (width, height) = (source.width(), source.height());
    let mut half = Pixmap::new(width.div_ceil(2), height.div_ceil(2))?;
    let row = half.width() as usize;
    for (i, out) in half
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (2 * (i % row) as u32, 2 * (i / row) as u32);
        let right = (x + 1).min(width - 1);
        let below = (y + 1).min(height - 1);
        let four = [(x, y), (right, y), (x, below), (right, below)];
        let mut sum = [0u16; 4];
        for (x, y) in four {
            let at = 4 * (y * width + x) as usize;
            for (total, &channel) in sum.iter_mut().zip(&source.data()[at..at + 4]) {
                *total += u16::from(channel);
            }
        }
        *out = sum.map(|total| ((total + 2) / 4) as u8);
    }
    Some(half)
}

fn rasterize(svg: &str, size: u32, color: u32) -> Pixmap {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default())
        .expect("bundled icon is valid");
    let mut pixmap = Pixmap::new(size, size).expect("icon size is not zero");
    let scale = size as f32 / tree.size().width();
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let tint = super::skia(color).to_color_u8();
    let channels = [tint.red(), tint.green(), tint.blue()];
    for pixel in pixmap.data_mut().as_chunks_mut::<4>().0 {
        let alpha = pixel[3] as u16;
        for (out, channel) in pixel.iter_mut().zip(channels) {
            *out = (channel as u16 * alpha / 255) as u8;
        }
    }
    pixmap
}
