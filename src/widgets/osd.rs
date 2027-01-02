use std::time::{Duration, Instant};

use resvg::tiny_skia::PixmapMut;
use smithay_client_toolkit::{
    reexports::{
        calloop::{
            timer::{TimeoutAction, Timer},
            RegistrationToken,
        },
        client::{
            protocol::{wl_shm, wl_surface},
            QueueHandle,
        },
    },
    shell::{
        wlr_layer::{Anchor, Layer, LayerSurface},
        WaylandSurface,
    },
};

use crate::{
    app::Coral,
    popup::{Kind, Tool},
    services::volume::{Device, Level, Sound, FULL_PERCENT},
    ui::{
        border, fill_rounded,
        icon::Icon,
        layout::{label, Element, Style},
        motion::{self, Tween},
        popup::{fade_and_slide, SLIDE},
        state::Rect,
        theme::{self, Theme},
        Assets,
    },
};

const SHOWN: Duration = Duration::from_millis(1500);
const WIDTH: u32 = 240;
const HEIGHT: u32 = theme::CONTROL_L;
const PADDING: u32 = theme::SPACE_S + theme::SPACE_XS;
const GAP: u32 = theme::SPACE_S;
const TRACK_WIDTH: u32 = 120;
const TRACK_HEIGHT: u32 = 4;
const NAME: u32 = WIDTH - 2 * PADDING - theme::ICON_S - GAP;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    percent: u32,
    muted: bool,
}

impl Reading {
    fn of(level: Level) -> Self {
        Self {
            percent: level.percent(),
            muted: level.muted,
        }
    }

    fn fraction(self) -> f32 {
        self.percent.min(FULL_PERCENT) as f32 / FULL_PERCENT as f32
    }

    fn words(self) -> Element {
        if self.muted {
            Element::Rolling("Muted".into())
        } else {
            Element::Rolling(format!("{}%", self.percent))
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Notice {
    Level {
        symbol: Icon,
        before: Reading,
        now: Reading,
    },
    Device {
        symbol: Icon,
        name: String,
    },
    Copied,
    TimerFinished,
}

pub struct Osd {
    layer: LayerSurface,
    notice: Notice,
    appear: Tween,
    filled: Tween,
    rolled: Tween,
    expiry: Option<RegistrationToken>,
    scale: i32,
    configured: bool,
    frame_pending: bool,
    leaving: bool,
}

pub fn sound_notice(old: &Sound, new: &Sound, speaker: impl Fn(Level) -> Icon) -> Option<Notice> {
    let microphone = |level: Level| {
        if level.muted {
            Icon::MicrophoneMuted
        } else {
            Icon::Microphone
        }
    };
    device_notice(Icon::VolumeHigh, &old.outputs, &new.outputs)
        .or_else(|| device_notice(Icon::Microphone, &old.inputs, &new.inputs))
        .or_else(|| level_notice(old.output, new.output, speaker))
        .or_else(|| level_notice(old.input, new.input, microphone))
}

fn device_notice(symbol: Icon, old: &[Device], new: &[Device]) -> Option<Notice> {
    let before = old.iter().find(|device| device.current)?;
    let now = new.iter().find(|device| device.current)?;
    (before.name != now.name).then(|| Notice::Device {
        symbol,
        name: now.label.clone(),
    })
}

fn level_notice(
    old: Option<Level>,
    new: Option<Level>,
    symbol: impl Fn(Level) -> Icon,
) -> Option<Notice> {
    let (old, new) = (old?, new?);
    let (before, now) = (Reading::of(old), Reading::of(new));
    (before != now).then(|| Notice::Level {
        symbol: symbol(new),
        before,
        now,
    })
}

fn centered(width: u32) -> Rect {
    let width = width.min(WIDTH);
    Rect {
        x: (WIDTH - width) / 2,
        y: 0,
        width,
        height: HEIGHT,
    }
}

fn place(canvas: &mut PixmapMut, assets: &mut Assets, style: &Style, part: &Element, x: u32) {
    let height = part.size(&mut assets.text).1;
    part.paint(canvas, assets, style, x, HEIGHT.saturating_sub(height) / 2);
}

fn paint_panel(canvas: &mut PixmapMut, theme: &Theme, area: Rect, scale: u32) {
    fill_rounded(canvas, area, theme::RADIUS_PANEL, theme.surface, scale);
    border(canvas, area, theme::RADIUS_PANEL, theme.border, scale);
}

fn paint_line(
    canvas: &mut PixmapMut,
    theme: &Theme,
    assets: &mut Assets,
    style: &Style,
    (symbol, words): (Icon, &str),
) {
    let words = label(&assets.text.truncate(words, NAME));
    let taken = theme::ICON_S + GAP + words.size(&mut assets.text).0;
    let area = centered(taken + 2 * PADDING);
    paint_panel(canvas, theme, area, style.scale);
    let left = area.x + PADDING;
    place(canvas, assets, style, &Element::SmallIcon(symbol), left);
    place(canvas, assets, style, &words, left + theme::ICON_S + GAP);
}

fn paint_track(
    canvas: &mut PixmapMut,
    theme: &Theme,
    x: u32,
    (filled, muted): (f32, bool),
    scale: u32,
) {
    let track = Rect {
        x: x * scale,
        y: (HEIGHT - TRACK_HEIGHT) / 2 * scale,
        width: TRACK_WIDTH * scale,
        height: TRACK_HEIGHT * scale,
    };
    let radius = TRACK_HEIGHT / 2 * scale;
    fill_rounded(canvas, track, radius, theme.selected, 1);
    let width = (track.width as f32 * filled).round() as u32;
    let color = if muted { theme.faint } else { theme.accent };
    if width > 0 {
        fill_rounded(canvas, Rect { width, ..track }, radius, color, 1);
    }
}

fn paint_level(
    canvas: &mut PixmapMut,
    theme: &Theme,
    assets: &mut Assets,
    style: &Style,
    (symbol, before, now): (Icon, Reading, Reading),
    (filled, rolled): (f32, f32),
) {
    let widest = ["100%", "Muted"]
        .map(|words| label(words).size(&mut assets.text).0)
        .into_iter()
        .fold(0, u32::max);
    let area = centered(2 * PADDING + theme::ICON_S + TRACK_WIDTH + widest + 2 * GAP);
    paint_panel(canvas, theme, area, style.scale);
    let left = area.x + PADDING;
    place(canvas, assets, style, &Element::SmallIcon(symbol), left);
    let start = left + theme::ICON_S + GAP;
    paint_track(canvas, theme, start, (filled, now.muted), style.scale);

    let right = area.x + area.width - PADDING;
    let shown = if rolled < 1.0 { before } else { now };
    let (old, new) = (shown.words(), now.words());
    let (old_width, _) = old.size(&mut assets.text);
    let (width, height) = new.size(&mut assets.text);
    let y = HEIGHT.saturating_sub(height) / 2;
    let (from, to) = ((right - old_width, y), (right - width, y));
    new.paint_change(&old, canvas, assets, style, rolled, from, to);
}

fn paint_notice(
    canvas: &mut PixmapMut,
    theme: &Theme,
    assets: &mut Assets,
    notice: &Notice,
    motion: (f32, f32),
    scale: u32,
) {
    let mut style = Style {
        color: theme.text,
        symbol: theme.muted,
        muted: theme.muted,
        line: theme.divider,
        shade: theme.hover,
        danger: theme.danger,
        fill: 0.0,
        scale,
        zoom: 1.0,
        opacity: 1.0,
    };
    match notice {
        Notice::Level {
            symbol,
            before,
            now,
        } => {
            if now.muted {
                style.symbol = theme.danger;
                style.color = theme.danger;
            }
            let level = (*symbol, *before, *now);
            paint_level(canvas, theme, assets, &style, level, motion);
        }
        Notice::Device { symbol, name } => {
            paint_line(canvas, theme, assets, &style, (*symbol, name.as_str()));
        }
        Notice::Copied => {
            paint_line(canvas, theme, assets, &style, (Icon::Check, "Copied"));
        }
        Notice::TimerFinished => {
            style.symbol = theme.danger;
            style.color = theme.danger;
            let line = (Icon::Hourglass, "Timer finished");
            paint_line(canvas, theme, assets, &style, line);
        }
    }
}

impl Osd {
    fn announce(&mut self, notice: Notice, now: Instant) {
        if let Notice::Level {
            before,
            now: reading,
            ..
        } = &notice
        {
            self.move_level(*before, *reading, now);
        }
        self.notice = notice;
    }

    fn move_level(&mut self, before: Reading, reading: Reading, now: Instant) {
        let continuing = matches!(&self.notice, Notice::Level { now, .. } if *now == before);
        if !continuing {
            self.filled = Tween::new(before.fraction());
        }
        self.filled.go(reading.fraction(), motion::ROLL, now);
        self.rolled = Tween::new(0.0);
        self.rolled.go(1.0, motion::ROLL, now);
    }

    fn animating(&self, now: Instant) -> bool {
        [self.appear, self.filled, self.rolled]
            .iter()
            .any(|tween| tween.animating(now))
    }
}

impl Coral {
    pub fn showing_volume(&self) -> bool {
        self.popup
            .as_ref()
            .is_some_and(|open| matches!(open.kind, Kind::Mixer | Kind::Tooltip(Tool::Volume)))
    }

    pub fn show_osd(&mut self, qh: &QueueHandle<Self>, notice: Notice) {
        let now = Instant::now();
        let mut osd = match self.osd.take() {
            Some(osd) => osd,
            None => self.new_osd(qh, now),
        };
        if let Some(expiry) = osd.expiry.take() {
            self.handle.remove(expiry);
        }
        osd.announce(notice, now);
        osd.leaving = false;
        osd.appear.go(1.0, motion::SLOW, now);
        osd.expiry = self.expire_osd(qh);
        self.osd = Some(osd);
        self.draw_osd(qh);
    }

    fn new_osd(&self, qh: &QueueHandle<Self>, now: Instant) -> Osd {
        let surface = self.compositor.create_surface(qh);
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Overlay,
            Some("coral-osd"),
            None,
        );
        layer.set_anchor(self.edge);
        layer.set_size(WIDTH, HEIGHT);
        let gap = theme::SCREEN_GAP as i32;
        layer.set_margin(gap, gap, gap, gap);
        self.ignore_pointer(layer.wl_surface());
        layer.commit();
        Osd {
            layer,
            notice: Notice::Copied,
            appear: Tween::appear(now),
            filled: Tween::new(0.0),
            rolled: Tween::new(1.0),
            expiry: None,
            scale: 1,
            configured: false,
            frame_pending: false,
            leaving: false,
        }
    }

    fn expire_osd(&self, qh: &QueueHandle<Self>) -> Option<RegistrationToken> {
        let qh = qh.clone();
        let timer = Timer::from_duration(SHOWN);
        let added = self.handle.insert_source(timer, move |_, _, coral| {
            coral.retire_osd(&qh);
            TimeoutAction::Drop
        });
        added.ok()
    }

    fn retire_osd(&mut self, qh: &QueueHandle<Self>) {
        let Some(osd) = &mut self.osd else {
            return;
        };
        osd.expiry = None;
        if motion::reduced() || !osd.configured {
            self.osd = None;
            return;
        }
        osd.leaving = true;
        osd.appear.vanish(Instant::now());
        self.draw_osd(qh);
    }

    fn draw_osd(&mut self, qh: &QueueHandle<Self>) {
        let toward = if self.edge == Anchor::TOP { -1.0 } else { 1.0 };
        let Some(osd) = &mut self.osd else {
            return;
        };
        if !osd.configured {
            return;
        }
        let (width, height) = (WIDTH as i32 * osd.scale, HEIGHT as i32 * osd.scale);
        let Ok((buffer, canvas)) =
            self.pool
                .create_buffer(width, height, width * 4, wl_shm::Format::Argb8888)
        else {
            return;
        };
        canvas.fill(0);
        let now = Instant::now();
        if let Some(mut pixmap) = PixmapMut::from_bytes(canvas, width as u32, height as u32) {
            let scale = osd.scale as u32;
            let motion = (osd.filled.value(now), osd.rolled.value(now));
            let assets = &mut self.assets;
            paint_notice(&mut pixmap, &self.theme, assets, &osd.notice, motion, scale);
            let appear = osd.appear.value(now);
            if appear < 1.0 {
                let offset = toward * SLIDE * (1.0 - appear) * scale as f32;
                fade_and_slide(&mut pixmap, appear, offset);
            }
        }
        let surface = osd.layer.wl_surface();
        if !osd.frame_pending && osd.animating(now) {
            surface.frame(qh, surface.clone());
            osd.frame_pending = true;
        }
        surface.set_buffer_scale(osd.scale);
        surface.damage_buffer(0, 0, width, height);
        if buffer.attach_to(surface).is_ok() {
            surface.commit();
        }
    }

    pub fn configure_osd(&mut self, qh: &QueueHandle<Self>, layer: &LayerSurface) -> bool {
        let Some(osd) = self.osd.as_mut().filter(|osd| &osd.layer == layer) else {
            return false;
        };
        osd.configured = true;
        self.draw_osd(qh);
        true
    }

    pub fn forget_osd(&mut self, layer: &LayerSurface) {
        let Some(osd) = self.osd.take_if(|osd| &osd.layer == layer) else {
            return;
        };
        if let Some(expiry) = osd.expiry {
            self.handle.remove(expiry);
        }
    }

    pub fn osd_scale(
        &mut self,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        scale: i32,
    ) -> bool {
        let Some(osd) = self
            .osd
            .as_mut()
            .filter(|osd| osd.layer.wl_surface() == surface)
        else {
            return false;
        };
        osd.scale = scale;
        self.draw_osd(qh);
        true
    }

    pub fn osd_frame(&mut self, qh: &QueueHandle<Self>, surface: &wl_surface::WlSurface) -> bool {
        let Some(osd) = self
            .osd
            .as_mut()
            .filter(|osd| osd.layer.wl_surface() == surface)
        else {
            return false;
        };
        osd.frame_pending = false;
        if osd.leaving && !osd.appear.animating(Instant::now()) {
            self.osd = None;
        } else {
            self.draw_osd(qh);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &std::ffi::CStr, current: bool) -> Device {
        Device {
            name: name.into(),
            label: name.to_string_lossy().into_owned(),
            current,
        }
    }

    #[test]
    fn only_a_change_of_default_device_is_announced() {
        let speakers = [device(c"speakers", true), device(c"headset", false)];
        let headset = [device(c"speakers", false), device(c"headset", true)];
        let announced = device_notice(Icon::VolumeHigh, &speakers, &headset);
        assert!(matches!(announced, Some(Notice::Device { name, .. }) if name == "headset"));
        assert_eq!(device_notice(Icon::VolumeHigh, &speakers, &speakers), None);
        assert_eq!(device_notice(Icon::VolumeHigh, &[], &headset), None);
    }
}
