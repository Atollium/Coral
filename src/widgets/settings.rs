use std::time::Instant;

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
    config::{Appearance, Config, Hours, Position, Widget},
    services::session,
    ui::{
        border,
        button::Button,
        dialog::{Dialog, Picked},
        fill_rounded,
        icon::Icon,
        layout::{label, Element},
        motion::{self, Tween},
        popup::Key,
        state::{Fade, Input, Rect},
        theme::{self, Accent, Theme},
        Assets,
    },
};

const SIZE: (u32, u32) = (560, 500);
const TABS: [(Icon, &str); 4] = [
    (Icon::Brightness, "Appearance"),
    (Icon::Desktop, "Bar"),
    (Icon::Launcher, "Widgets"),
    (Icon::Gear, "About"),
];
const APPEARANCE: usize = 0;
const BAR: usize = 1;
const WIDGETS: usize = 2;
const MOVE: u32 = 96;
const INSET: u32 = theme::SPACE_S;
const PREVIEW: u32 = 48;
const TILE: u32 = PREVIEW + theme::CONTROL + theme::SPACE_XS;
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
const REPOSITORY: &str = "https://github.com/Atollium/Coral";
// Name, license, website.
const CREDITS: [(&str, &str, &str); 5] = [
    (
        "Clearstem",
        "MIT",
        "https://github.com/aurora-silicon/clearstem",
    ),
    ("EvenLab", "MIT", "https://meetevenlab.vercel.app"),
    ("Geist Mono", "OFL 1.1", "https://vercel.com/font"),
    (
        "Hanken Grotesk",
        "OFL 1.1",
        "https://github.com/marcologous/hanken-grotesk",
    ),
    ("MingCute", "Apache 2.0", "https://www.mingcute.com"),
];

#[derive(Clone, Copy)]
enum Choice {
    Theme(Appearance),
    Accent(Accent),
    ReducedMotion,
    Bar(Position),
    Clock(Hours),
    ShowDate,
    Shift(Widget, bool),
    Cross(Widget),
    AskReset,
    Reset,
    Open(&'static str),
    OpenConfig,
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
            Self::Shift(widget, later) => config.widgets.shift(widget, later),
            Self::Cross(widget) => config.widgets.cross(widget),
            Self::AskReset | Self::Reset | Self::Open(_) | Self::OpenConfig => {}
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
            Self::Shift(..)
            | Self::Cross(_)
            | Self::AskReset
            | Self::Reset
            | Self::Open(_)
            | Self::OpenConfig => false,
        }
    }
}

/// The accent being left, the one being taken, and how far along that is.
type Recolor = (Accent, Accent, f32);

#[derive(Clone, Copy)]
enum Art {
    Rule(Rect),
    Theme(Rect, Appearance),
    Screen(Rect, Position),
    /// The number is the button the swatch belongs to.
    Swatch(Rect, Accent, usize),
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
    fn shape(
        self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        (was, is, faded_in): Recolor,
        scale: u32,
    ) {
        match self {
            Self::Rule(area) => fill_rounded(canvas, area, 0, theme.divider, scale),
            Self::Theme(area, appearance) => {
                let make = match appearance {
                    Appearance::Dark => Theme::dark,
                    Appearance::Light => Theme::light,
                };
                let shown = make(was).blend(&make(is), faded_in);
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
            Self::Swatch(..) => {}
        }
    }

    fn under(self, canvas: &mut PixmapMut, theme: &Theme, accent: Recolor, scale: u32) {
        if matches!(self, Self::Rule(_)) {
            self.shape(canvas, theme, accent, scale);
        }
    }

    // Previews are drawn after the buttons, so a tile's fill does not cover them.
    #[allow(clippy::too_many_arguments)]
    fn over(
        self,
        canvas: &mut PixmapMut,
        assets: &mut Assets,
        theme: &Theme,
        config: &Config,
        accent_shift: Recolor,
        dialog: &Dialog,
        now: Instant,
        scale: u32,
    ) {
        let (area, accent, item) = match self {
            Self::Rule(_) => return,
            Self::Theme(area, appearance) => {
                self.shape(canvas, theme, accent_shift, scale);
                let name = match appearance {
                    Appearance::Dark => "Dark",
                    Appearance::Light => "Light",
                };
                return caption(canvas, assets, theme, area, name, scale);
            }
            Self::Screen(area, position) => {
                self.shape(canvas, theme, accent_shift, scale);
                let name = match position {
                    Position::Top => "Top",
                    Position::Bottom => "Bottom",
                };
                return caption(canvas, assets, theme, area, name, scale);
            }
            Self::Swatch(area, accent, item) => (area, accent, item),
        };
        let shown = match config.theme {
            Appearance::Dark => Theme::dark(accent),
            Appearance::Light => Theme::light(accent),
        };
        let margin = (SWATCH - DOT) / 2;
        let dot = inside(area, margin, margin, DOT, DOT);
        fill_rounded(canvas, dot, DOT / 2, shown.accent, scale);
        let chosen = dialog.chosen(item, now);
        if chosen <= 0.0 {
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
            &PixmapPaint {
                opacity: chosen,
                ..PixmapPaint::default()
            },
            Transform::identity(),
            None,
        );
    }
}

fn caption(
    canvas: &mut PixmapMut,
    assets: &mut Assets,
    theme: &Theme,
    above: Rect,
    name: &str,
    scale: u32,
) {
    let (width, height) = assets.text.measure(name, theme::BODY);
    let x = above.x + above.width.saturating_sub(width) / 2;
    let y = above.y + above.height + theme::CONTROL.saturating_sub(height) / 2;
    let (x, y) = (x * scale, y * scale);
    assets
        .text
        .draw(canvas, name, theme::BODY, scale, theme.text, x, y);
}

fn name(widget: Widget) -> &'static str {
    match widget {
        Widget::Launcher => "Launcher",
        Widget::Notifications => "Notifications",
        Widget::Clipboard => "Clipboard",
        Widget::Volume => "Volume",
        Widget::Network => "Internet",
        Widget::Bluetooth => "Bluetooth",
        Widget::Battery => "Battery",
        Widget::Clock => "Clock",
        Widget::Desktop => "Show desktop",
    }
}

struct Page {
    area: Rect,
    bottom: u32,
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

    /// Starts a section, with a line between it and the one above.
    fn open(&mut self) {
        if self.bottom > self.area.y {
            self.art.push(Art::Rule(Rect {
                x: self.area.x,
                y: self.bottom,
                width: self.area.width,
                height: theme::DIVIDER,
            }));
            self.bottom += theme::DIVIDER + INSET;
        }
    }

    fn close(&mut self) {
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

    fn tiles(&mut self, tiles: [(Choice, fn(Rect) -> Art); 2], config: &Config) {
        let row = self.row(TILE);
        let width = (row.width - theme::SPACE_XS) / 2;
        for (index, (choice, art)) in (0..).zip(tiles) {
            let tile = inside(row, index * (width + theme::SPACE_XS), 0, width, TILE);
            let edge = theme::SPACE_XS;
            self.art
                .push(art(inside(tile, edge, edge, width - 2 * edge, PREVIEW)));
            let button = self.add(tile, Element::Row(Vec::new()), choice);
            button.outlined = true;
            if choice.current(config) {
                button.state.show_active();
            }
        }
        self.bottom += TILE;
    }

    fn switch(&mut self, name: &str, choice: Choice, config: &Config) {
        let area = self.row(theme::CONTROL);
        let on = choice.current(config);
        let button = self.add(area, Element::Caption(name.into()), choice);
        button.left = true;
        button.inset = 0;
        button.switch = Some(Fade::at(on));
        self.bottom += theme::CONTROL;
    }

    fn accents(&mut self, config: &Config) {
        self.caption("Accent color");
        self.bottom += theme::SPACE_XS;
        let row = self.row(SWATCH);
        for (index, (_, accent)) in (0..).zip(ACCENTS) {
            let area = inside(row, index * (SWATCH + theme::SPACE_XS), 0, SWATCH, SWATCH);
            let item = self.items.len();
            let choice = Choice::Accent(accent);
            let button = self.add(area, Element::Row(Vec::new()), choice);
            if accent == config.accent {
                button.state.show_active();
            }
            self.art.push(Art::Swatch(area, accent, item));
        }
        self.bottom += SWATCH;
    }

    fn appearance(&mut self, config: &Config) {
        self.open();
        self.caption("Theme");
        self.tiles(
            [
                (Choice::Theme(Appearance::Dark), |area| {
                    Art::Theme(area, Appearance::Dark)
                }),
                (Choice::Theme(Appearance::Light), |area| {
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
        self.switch("Reduced motion", Choice::ReducedMotion, config);
        self.close();
    }

    fn bar(&mut self, config: &Config) {
        self.open();
        self.caption("Position");
        self.tiles(
            [
                (Choice::Bar(Position::Bottom), |area| {
                    Art::Screen(area, Position::Bottom)
                }),
                (Choice::Bar(Position::Top), |area| {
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
        let formats = [("24-hour", Hours::TwentyFour), ("12-hour", Hours::Twelve)];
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
        self.switch("Show date", Choice::ShowDate, config);
        self.close();
    }

    fn side(&mut self, heading: &str, widgets: &[Widget], other: &str) {
        self.open();
        self.caption(heading);
        for (index, &widget) in widgets.iter().enumerate() {
            let row = self.row(theme::CONTROL);
            self.note(label(name(widget))).place(row);
            let cross = inside(row, row.width - MOVE, 0, MOVE, theme::CONTROL);
            let later = inside(
                row,
                cross.x - row.x - SWATCH - theme::SPACE_XS,
                0,
                SWATCH,
                SWATCH,
            );
            let earlier = Rect {
                x: later.x - SWATCH,
                ..later
            };
            for (area, icon, down, stuck) in [
                (earlier, Icon::Up, false, index == 0),
                (later, Icon::Down, true, index + 1 == widgets.len()),
            ] {
                let choice = Choice::Shift(widget, down);
                let button = self.add(area, Element::SmallIcon(icon), choice);
                button.state.disabled = stuck;
                // An arrow that cannot move anything is not shown.
                button.concealed = Fade::at(stuck);
                button.state.on_surface = true;
            }
            self.add(cross, label(other), Choice::Cross(widget))
                .outlined = true;
            self.bottom = row.y + theme::CONTROL + theme::SPACE_XXS;
        }
        self.close();
    }

    fn widgets(&mut self, config: &Config) {
        self.side("Left of the apps", config.widgets.left(), "Move right");
        self.side("Right of the apps", config.widgets.right(), "Move left");
    }

    fn link(&mut self, name: &str, detail: String, url: &'static str) {
        let row = self.row(theme::CONTROL);
        // Wider than the text column, so the hover fill has room around the words.
        let area = Rect {
            x: row.x - INSET,
            width: row.width + 2 * INSET,
            ..row
        };
        let content = Element::Spread(
            Box::new(label(name)),
            Box::new(Element::Caption(detail)),
            row.width,
        );
        let button = self.add(area, content, Choice::Open(url));
        button.left = true;
        button.inset = INSET;
        self.bottom += theme::CONTROL;
    }

    fn about(&mut self, confirming: bool) {
        self.open();
        self.note(Element::Title(format!(
            "Coral {}",
            env!("CARGO_PKG_VERSION")
        )));
        self.caption("A minimal, fast Wayland desktop shell by Atollium");
        self.link("Source code", "MIT \u{b7} github.com".into(), REPOSITORY);
        self.close();
        self.open();
        self.caption("Credits");
        for (name, license, url) in CREDITS {
            let host = url.trim_start_matches("https://").split('/').next();
            let host = host.unwrap_or_default().trim_start_matches("www.");
            self.link(name, format!("{license} \u{b7} {host}"), url);
        }
        self.close();
        self.open();
        let row = self.row(theme::CONTROL);
        let width = (self.area.width - theme::SPACE_XS) / 2;
        let left = inside(self.area, 0, row.y - self.area.y, width, theme::CONTROL);
        self.add(left, label("Open config file"), Choice::OpenConfig)
            .outlined = true;
        let right = Rect {
            x: left.x + width + theme::SPACE_XS,
            ..left
        };
        let (text, choice) = if confirming {
            ("Click again to reset", Choice::Reset)
        } else {
            ("Reset settings", Choice::AskReset)
        };
        let button = self.add(right, label(text), choice);
        button.outlined = true;
        button.danger = Fade::at(true);
        self.bottom += theme::CONTROL;
    }
}

pub struct Settings {
    window: Window,
    dialog: Dialog,
    choices: Vec<Choice>,
    art: Vec<Art>,
    confirming: bool,
    accent: (Accent, Accent, Tween),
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
        if config.accent != self.accent.1 {
            let mut tween = Tween::new(0.0);
            tween.go(1.0, motion::ROLL, Instant::now());
            self.accent = (self.accent.1, config.accent, tween);
        }
        let mut page = Page::new(self.dialog.content());
        match self.dialog.tab() {
            APPEARANCE => page.appearance(config),
            BAR => page.bar(config),
            WIDGETS => page.widgets(config),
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
            accent: (self.config.accent, self.config.accent, Tween::new(1.0)),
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
                    Choice::AskReset => Ok(()),
                    Choice::Reset => Config::reset(),
                    Choice::Open(url) => session::open(url),
                    Choice::OpenConfig => Config::ensure_file()
                        .and_then(|path| session::open(&path.to_string_lossy())),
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
            let (was, is, tween) = settings.accent;
            let accent = (was, is, tween.value(now).clamp(0.0, 1.0));
            let dialog = &settings.dialog;
            dialog.paint(
                &mut pixmap,
                theme,
                &mut self.assets,
                scale,
                now,
                |canvas, _| {
                    for piece in art {
                        piece.under(canvas, theme, accent, scale);
                    }
                },
                |canvas, assets| {
                    for piece in art {
                        piece.over(canvas, assets, theme, config, accent, dialog, now, scale);
                    }
                },
            );
        }
        let surface = settings.window.wl_surface();
        if !settings.frame_pending
            && (settings.dialog.animating(now) || settings.accent.2.animating(now))
        {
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
