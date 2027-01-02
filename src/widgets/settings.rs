use std::time::Instant;

use jiff::ZonedDateTime;
use resvg::tiny_skia::{PixmapMut, PixmapPaint, Transform};
use smithay_client_toolkit::{
    delegate_xdg_window,
    reexports::{
        client::{
            delegate_dispatch,
            protocol::{wl_shm, wl_surface},
            Connection, QueueHandle,
        },
        protocols::xdg::decoration::zv1::client::zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1,
    },
    seat::pointer::{BTN_MIDDLE, BTN_RIGHT},
    shell::{
        xdg::{
            window::{Window, WindowConfigure, WindowData, WindowDecorations, WindowHandler},
            XdgShell,
        },
        WaylandSurface,
    },
};

use crate::{
    app::Coral,
    config::{Appearance, Config, Hours, Position},
    ui::{
        border,
        button::Button,
        dialog::{Dialog, Picked},
        fill_rounded,
        icon::Icon,
        layout::{label, Element},
        popup::Key,
        state::{Fade, Input, Rect},
        theme::{self, Accent, Theme},
        Assets,
    },
};

const SIZE: (u32, u32) = (560, 500);
const TABS: [(Icon, &str); 3] = [
    (Icon::Brightness, "Appearance"),
    (Icon::Desktop, "Bar"),
    (Icon::Gear, "About"),
];
const APPEARANCE: usize = 0;
const BAR: usize = 1;
const INSET: u32 = theme::SPACE_S;
const PREVIEW: u32 = 48;
const SAMPLE: u32 = theme::CONTROL_S;
const SWATCH: u32 = theme::CONTROL;
const DOT: u32 = 24;
const ACCENTS: [(&str, Accent); 7] = [
    ("Red", Accent::Red),
    ("Orange", Accent::Orange),
    ("Yellow", Accent::Yellow),
    ("Green", Accent::Green),
    ("Blue", Accent::Blue),
    ("Purple", Accent::Purple),
    ("Pink", Accent::Pink),
];
const ABOUT: [&str; 7] = [
    "A minimal, fast Wayland desktop shell",
    "By Atollium, MIT license",
    "github.com/Atollium/Coral",
    "Icons by MingCute",
    "Hanken Grotesk and Geist Mono fonts",
    "Text rendering by Clearstem",
    "Settings: ~/.config/coral/config.toml",
];

#[derive(Clone, Copy)]
enum Choice {
    Theme(Appearance),
    Accent(Accent),
    ReducedMotion,
    Bar(Position),
    Clock(Hours),
    ShowDate,
    AskReset,
    KeepSettings,
    Reset,
}

impl Choice {
    fn apply(self, config: &mut Config) {
        match self {
            Self::Theme(theme) => config.theme = theme,
            Self::Accent(accent) => config.accent = accent,
            Self::ReducedMotion => config.reduced_motion = !config.reduced_motion,
            Self::Bar(bar) => config.bar = bar,
            Self::Clock(clock) => config.clock = clock,
            Self::ShowDate => config.hide_date = !config.hide_date,
            Self::AskReset | Self::KeepSettings | Self::Reset => {}
        }
    }

    fn current(self, config: &Config) -> bool {
        match self {
            Self::Theme(theme) => config.theme == theme,
            Self::Accent(accent) => config.accent == accent,
            Self::ReducedMotion => config.reduced_motion,
            Self::Bar(bar) => config.bar == bar,
            Self::Clock(clock) => config.clock == clock,
            Self::ShowDate => !config.hide_date,
            Self::AskReset | Self::KeepSettings | Self::Reset => false,
        }
    }
}

#[derive(Clone, Copy)]
enum Art {
    Card(Rect),
    Theme(Rect, Appearance),
    Screen(Rect, Position),
    Sample(Rect),
    Swatch(Rect, Accent, bool),
}

fn inside(area: Rect, x: u32, y: u32, width: u32, height: u32) -> Rect {
    Rect {
        x: area.x + x,
        y: area.y + y,
        width,
        height,
    }
}

impl Art {
    fn under(self, canvas: &mut PixmapMut, theme: &Theme, config: &Config, scale: u32) {
        match self {
            Self::Card(area) => border(canvas, area, theme::RADIUS, theme.divider, scale),
            Self::Theme(area, appearance) => {
                let shown = match appearance {
                    Appearance::Dark => Theme::dark(config.accent),
                    Appearance::Light => Theme::light(config.accent),
                };
                fill_rounded(canvas, area, theme::RADIUS, shown.bg, scale);
                border(canvas, area, theme::RADIUS, theme.border, scale);
                let panel = inside(area, 8, 8, area.width - 16, area.height - 16);
                fill_rounded(canvas, panel, theme::RADIUS, shown.surface, scale);
                let words = inside(panel, 8, 8, panel.width / 2, 4);
                fill_rounded(canvas, words, 2, shown.text, scale);
                let more = inside(panel, 8, 20, panel.width / 3, 4);
                fill_rounded(canvas, more, 2, shown.muted, scale);
                let mark = inside(panel, panel.width - 24, 8, 16, 16);
                fill_rounded(canvas, mark, 8, shown.accent, scale);
            }
            Self::Screen(area, position) => {
                fill_rounded(canvas, area, theme::RADIUS, theme.bg, scale);
                border(canvas, area, theme::RADIUS, theme.border, scale);
                let y = match position {
                    Position::Top => 4,
                    Position::Bottom => area.height - 12,
                };
                let bar = inside(area, 4, y, area.width - 8, 8);
                fill_rounded(canvas, bar, 2, theme.accent, scale);
            }
            Self::Sample(area) => {
                let track = inside(area, 0, 2, 32, 20);
                fill_rounded(canvas, track, 10, theme.accent, scale);
                fill_rounded(
                    canvas,
                    inside(track, 15, 3, 14, 14),
                    7,
                    theme.on_accent,
                    scale,
                );
                let rail = inside(area, 48, 10, 160, 4);
                fill_rounded(canvas, rail, 2, theme.border, scale);
                fill_rounded(canvas, inside(rail, 0, 0, 96, 4), 2, theme.accent, scale);
                fill_rounded(canvas, inside(area, 138, 6, 12, 12), 6, theme.accent, scale);
                let pill = inside(area, 224, 0, 72, area.height);
                fill_rounded(canvas, pill, theme::RADIUS, theme.accent, scale);
            }
            Self::Swatch(..) => {}
        }
    }

    fn over(self, canvas: &mut PixmapMut, assets: &mut Assets, config: &Config, scale: u32) {
        let Self::Swatch(area, accent, chosen) = self else {
            return;
        };
        let shown = match config.theme {
            Appearance::Dark => Theme::dark(accent),
            Appearance::Light => Theme::light(accent),
        };
        let margin = (SWATCH - DOT) / 2;
        let dot = inside(area, margin, margin, DOT, DOT);
        fill_rounded(canvas, dot, DOT / 2, shown.accent, scale);
        if !chosen {
            return;
        }
        let check = assets
            .icons
            .get(Icon::Check, true, theme::ICON_S * scale, shown.on_accent);
        let offset = (DOT - theme::ICON_S) / 2;
        canvas.draw_pixmap(
            ((dot.x + offset) * scale) as i32,
            ((dot.y + offset) * scale) as i32,
            check,
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
}

struct Page {
    area: Rect,
    bottom: u32,
    card: u32,
    notes: Vec<Button>,
    items: Vec<Button>,
    choices: Vec<Choice>,
    art: Vec<Art>,
}

impl Page {
    fn new(area: Rect) -> Self {
        Self {
            area,
            bottom: area.y,
            card: area.y,
            notes: Vec::new(),
            items: Vec::new(),
            choices: Vec::new(),
            art: Vec::new(),
        }
    }

    fn row(&self, height: u32) -> Rect {
        Rect {
            x: self.area.x + INSET,
            y: self.bottom,
            width: self.area.width - 2 * INSET,
            height,
        }
    }

    fn open(&mut self) {
        self.card = self.bottom;
        self.bottom += INSET;
    }

    fn close(&mut self) {
        self.bottom += INSET;
        self.art.push(Art::Card(Rect {
            x: self.area.x,
            y: self.card,
            width: self.area.width,
            height: self.bottom - self.card,
        }));
        self.bottom += INSET;
    }

    fn note(&mut self, content: Element) -> &mut Button {
        let mut note = Button::sized(self.row(theme::CONTROL_S), content);
        note.left = true;
        note.inset = 0;
        note.state.subtle = true;
        note.state.on_surface = true;
        self.bottom += theme::CONTROL_S;
        self.notes.push(note);
        let last = self.notes.len() - 1;
        &mut self.notes[last]
    }

    fn caption(&mut self, text: &str) {
        self.note(Element::Caption(text.into()));
    }

    fn add(&mut self, area: Rect, content: Element, choice: Choice) -> &mut Button {
        let mut button = Button::sized(area, content);
        button.state.subtle = true;
        self.items.push(button);
        self.choices.push(choice);
        let last = self.items.len() - 1;
        &mut self.items[last]
    }

    fn tiles(&mut self, tiles: [(&str, Choice, fn(Rect) -> Art); 2], config: &Config) {
        let row = self.row(PREVIEW);
        let width = (row.width - theme::SPACE_XS) / 2;
        for (index, (text, choice, art)) in (0..).zip(tiles) {
            let x = index * (width + theme::SPACE_XS);
            self.art.push(art(inside(row, x, 0, width, PREVIEW)));
            let under = inside(row, x, PREVIEW + theme::SPACE_XS, width, theme::CONTROL);
            let button = self.add(under, label(text), choice);
            button.outlined = true;
            if choice.current(config) {
                button.state.show_active();
            }
        }
        self.bottom += PREVIEW + theme::SPACE_XS + theme::CONTROL;
    }

    fn switch(&mut self, name: &str, choice: Choice, example: &str, config: &Config) {
        let area = self.row(theme::CONTROL);
        let on = choice.current(config);
        let button = self.add(area, label(name), choice);
        button.left = true;
        button.inset = 0;
        button.switch = Some(Fade::at(on));
        self.bottom += theme::CONTROL;
        self.caption(example);
    }

    fn accents(&mut self, config: &Config) {
        let name = ACCENTS
            .iter()
            .find(|(_, accent)| *accent == config.accent)
            .map_or("", |(name, _)| name);
        self.caption(&format!("Accent color: {name}"));
        self.art.push(Art::Sample(self.row(SAMPLE)));
        self.bottom += SAMPLE + INSET;
        let row = self.row(SWATCH);
        for (index, (_, accent)) in (0..).zip(ACCENTS) {
            let area = inside(row, index * (SWATCH + theme::SPACE_XS), 0, SWATCH, SWATCH);
            let chosen = accent == config.accent;
            let choice = Choice::Accent(accent);
            let button = self.add(area, Element::Row(Vec::new()), choice);
            if chosen {
                button.state.show_active();
            }
            self.art.push(Art::Swatch(area, accent, chosen));
        }
        self.bottom += SWATCH;
    }

    fn appearance(&mut self, config: &Config) {
        self.open();
        self.caption("Theme");
        self.tiles(
            [
                ("Dark", Choice::Theme(Appearance::Dark), |area| {
                    Art::Theme(area, Appearance::Dark)
                }),
                ("Light", Choice::Theme(Appearance::Light), |area| {
                    Art::Theme(area, Appearance::Light)
                }),
            ],
            config,
        );
        self.close();
        self.open();
        self.accents(config);
        self.close();
        self.open();
        let example = "Panels and the bar change at once, without sliding";
        self.switch("Reduced motion", Choice::ReducedMotion, example, config);
        self.close();
    }

    fn bar(&mut self, config: &Config) {
        self.open();
        self.caption("Position");
        self.tiles(
            [
                ("Bottom", Choice::Bar(Position::Bottom), |area| {
                    Art::Screen(area, Position::Bottom)
                }),
                ("Top", Choice::Bar(Position::Top), |area| {
                    Art::Screen(area, Position::Top)
                }),
            ],
            config,
        );
        self.close();
        self.open();
        self.caption("Clock format");
        let row = self.row(theme::CONTROL);
        let width = (row.width - theme::SPACE_XS) / 2;
        let formats = [("21:04", Hours::TwentyFour), ("9:04 PM", Hours::Twelve)];
        for (index, (text, hours)) in (0..).zip(formats) {
            let x = index * (width + theme::SPACE_XS);
            let area = inside(row, x, 0, width, theme::CONTROL);
            let choice = Choice::Clock(hours);
            let button = self.add(area, label(text), choice);
            button.outlined = true;
            if choice.current(config) {
                button.state.show_active();
            }
        }
        self.bottom += theme::CONTROL + INSET;
        let today = ZonedDateTime::now().strftime("%a %-d %b").to_string();
        let example = format!("Shows {today} under the time");
        self.switch("Show date", Choice::ShowDate, &example, config);
        self.close();
    }

    fn about(&mut self, confirming: bool) {
        self.open();
        self.note(Element::Title(format!(
            "Coral {}",
            env!("CARGO_PKG_VERSION")
        )));
        for line in ABOUT {
            self.caption(line);
        }
        self.close();
        self.open();
        self.caption("Puts every setting back to how Coral came");
        let first = self.row(theme::CONTROL);
        if !confirming {
            let button = self.add(first, label("Reset settings"), Choice::AskReset);
            button.outlined = true;
            button.danger = Fade::at(true);
            self.bottom += theme::CONTROL;
            self.close();
            return;
        }
        self.add(first, label("Cancel"), Choice::KeepSettings)
            .outlined = true;
        self.bottom += theme::CONTROL + theme::SPACE_XS;
        let second = self.row(theme::CONTROL);
        let button = self.add(second, label("Reset all settings"), Choice::Reset);
        button.outlined = true;
        button.danger = Fade::at(true);
        self.bottom += theme::CONTROL;
        self.close();
    }
}

pub struct Settings {
    window: Window,
    dialog: Dialog,
    choices: Vec<Choice>,
    art: Vec<Art>,
    confirming: bool,
    error: Option<String>,
    size: (u32, u32),
    scale: i32,
    configured: bool,
    frame_pending: bool,
    pub focused: bool,
}

impl Settings {
    fn owns(&self, surface: &wl_surface::WlSurface) -> bool {
        self.window.wl_surface() == surface
    }

    fn refresh(&mut self, config: &Config) {
        let mut page = Page::new(self.dialog.content());
        match self.dialog.tab() {
            APPEARANCE => page.appearance(config),
            BAR => page.bar(config),
            _ => page.about(self.confirming),
        }
        if let Some(error) = &self.error {
            let note = page.note(Element::Caption(error.clone()));
            note.danger = Fade::at(true);
        }
        self.choices = page.choices;
        self.art = page.art;
        self.dialog.fill(page.notes, page.items);
    }
}

impl Coral {
    pub fn open_settings(&mut self, qh: &QueueHandle<Self>) {
        if self.settings.is_some() {
            self.close_settings();
        }
        let surface = self.compositor.create_surface(qh);
        let window = self
            .xdg
            .create_window(surface, WindowDecorations::RequestServer, qh);
        window.set_title("Settings");
        window.set_app_id("coral-settings");
        window.set_min_size(Some(SIZE));
        window.set_max_size(Some(SIZE));
        window.commit();
        let mut settings = Settings {
            window,
            dialog: Dialog::new("Settings", &TABS, SIZE),
            choices: Vec::new(),
            art: Vec::new(),
            confirming: false,
            error: None,
            size: SIZE,
            scale: 1,
            configured: false,
            frame_pending: false,
            focused: false,
        };
        settings.refresh(&self.config);
        self.settings = Some(settings);
    }

    fn close_settings(&mut self) {
        self.settings = None;
    }

    pub fn refresh_settings(&mut self, qh: &QueueHandle<Self>) {
        if let Some(settings) = &mut self.settings {
            settings.refresh(&self.config);
            self.draw_settings(qh);
        }
    }

    fn picked(&mut self, qh: &QueueHandle<Self>, picked: Picked) {
        let Some(settings) = &mut self.settings else {
            return;
        };
        match picked {
            Picked::Idle => return,
            Picked::Redraw => {}
            Picked::Close => return self.close_settings(),
            Picked::Tab(tab) => {
                settings.confirming = false;
                settings.dialog.select(tab);
                settings.refresh(&self.config);
            }
            Picked::Item(item) => {
                let Some(&choice) = settings.choices.get(item) else {
                    return;
                };
                settings.confirming = matches!(choice, Choice::AskReset);
                let saved = match choice {
                    Choice::AskReset | Choice::KeepSettings => Ok(()),
                    Choice::Reset => Config::reset(),
                    _ => Config::save(|config| choice.apply(config)),
                };
                settings.error = saved.err();
                settings.refresh(&self.config);
            }
        }
        self.draw_settings(qh);
    }

    pub fn settings_key(&mut self, qh: &QueueHandle<Self>, key: Key) {
        let Some(settings) = &mut self.settings else {
            return;
        };
        let picked = settings.dialog.key(key);
        self.picked(qh, picked);
    }

    pub fn settings_pointer(
        &mut self,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        input: Input,
        button: u32,
    ) -> bool {
        let Some(settings) = self.settings.as_mut().filter(|s| s.owns(surface)) else {
            return false;
        };
        if !matches!(button, BTN_MIDDLE | BTN_RIGHT) {
            let picked = settings.dialog.handle(input);
            self.picked(qh, picked);
        }
        true
    }

    pub fn settings_focus(&mut self, surface: &wl_surface::WlSurface, focused: bool) {
        if let Some(settings) = self.settings.as_mut().filter(|s| s.owns(surface)) {
            settings.focused = focused;
        }
    }

    pub fn settings_scale(
        &mut self,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        scale: i32,
    ) -> bool {
        let Some(settings) = self.settings.as_mut().filter(|s| s.owns(surface)) else {
            return false;
        };
        settings.scale = scale;
        self.draw_settings(qh);
        true
    }

    pub fn settings_frame(
        &mut self,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
    ) -> bool {
        let Some(settings) = self.settings.as_mut().filter(|s| s.owns(surface)) else {
            return false;
        };
        settings.frame_pending = false;
        self.draw_settings(qh);
        true
    }

    pub fn draw_settings(&mut self, qh: &QueueHandle<Self>) {
        let Some(settings) = self.settings.as_mut().filter(|s| s.configured) else {
            return;
        };
        let width = settings.size.0 as i32 * settings.scale;
        let height = settings.size.1 as i32 * settings.scale;
        let Ok((buffer, canvas)) =
            self.pool
                .create_buffer(width, height, width * 4, wl_shm::Format::Argb8888)
        else {
            return;
        };
        let now = Instant::now();
        if let Some(mut pixmap) = PixmapMut::from_bytes(canvas, width as u32, height as u32) {
            let scale = settings.scale as u32;
            let (theme, config, art) = (&self.theme, &self.config, &settings.art);
            settings.dialog.paint(
                &mut pixmap,
                theme,
                &mut self.assets,
                scale,
                now,
                |canvas, _| {
                    for piece in art {
                        piece.under(canvas, theme, config, scale);
                    }
                },
                |canvas, assets| {
                    for piece in art {
                        piece.over(canvas, assets, config, scale);
                    }
                },
            );
        }
        let surface = settings.window.wl_surface();
        if !settings.frame_pending && settings.dialog.animating(now) {
            surface.frame(qh, surface.clone());
            settings.frame_pending = true;
        }
        surface.set_buffer_scale(settings.scale);
        surface.damage_buffer(0, 0, width, height);
        if buffer.attach_to(surface).is_ok() {
            surface.commit();
        }
    }
}

impl WindowHandler for Coral {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.close_settings();
    }

    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        window: &Window,
        configure: WindowConfigure,
        _: u32,
    ) {
        let Some(settings) = self
            .settings
            .as_mut()
            .filter(|s| s.owns(window.wl_surface()))
        else {
            return;
        };
        let (width, height) = configure.new_size;
        settings.size = (
            width.map_or(SIZE.0, |width| width.get()),
            height.map_or(SIZE.1, |height| height.get()),
        );
        settings.configured = true;
        self.draw_settings(qh);
    }
}

delegate_xdg_window!(Coral);
delegate_dispatch!(Coral: [ZxdgToplevelDecorationV1: WindowData] => XdgShell);
