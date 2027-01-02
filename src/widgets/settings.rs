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
    config::{Appearance, Config, Hours, LauncherTab, Position, Widget, Widgets, WIDGETS},
    services::session,
    ui::{
        border,
        button::Button,
        dialog::{Dialog, Picked},
        faded, fill_rounded,
        icon::Icon,
        layout::{action, label, Element},
        motion::{self, Tween},
        popup::Key,
        state::{Fade, Input, Rect},
        theme::{self, Accent, Theme},
        Assets,
    },
};

const SIZE: (u32, u32) = (560, 500);
const TABS: [(Icon, &str); 3] = [
    (Icon::Brightness, "Appearance"),
    (Icon::Panel, "Bar"),
    (Icon::Gear, "About"),
];
const APPEARANCE: usize = 0;
const BAR: usize = 1;
const ROW: u32 = theme::CONTROL + theme::SPACE_XXS;
// How far the pointer goes before a press on a row becomes a drag.
const SLACK: f64 = 4.0;
const EDGE: f64 = theme::CONTROL_L as f64;
const EDGE_SPEED: f64 = 6.0;
const CONTROLS: u32 = 2 * (theme::CONTROL + theme::SPACE_XS);
const KEYS: u8 = 3;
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
const CREDITS: [(&str, &str, &str); 4] = [
    (
        "Clearstem",
        "MIT",
        "https://github.com/aurora-silicon/clearstem",
    ),
    ("EvenLab", "MIT", "https://meetevenlab.vercel.app"),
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
    ShowSeconds,
    ShowDate,
    OpensTo(LauncherTab),
    Configure(Widget),
    Back,
    Step(Widget),
    Toggle(Widget),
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
            Self::ShowSeconds => config.show_seconds = !config.show_seconds,
            Self::ShowDate => config.hide_date = !config.hide_date,
            Self::OpensTo(tab) => config.launcher_tab = tab,
            Self::Step(widget) => config.widgets.step(widget),
            Self::Toggle(widget) => config.widgets.toggle(widget),
            Self::Configure(_)
            | Self::Back
            | Self::AskReset
            | Self::Reset
            | Self::Open(_)
            | Self::OpenConfig => {}
        }
    }

    fn current(self, config: &Config) -> bool {
        match self {
            Self::Theme(theme) => config.theme == theme,
            Self::Accent(accent) => config.accent == accent,
            Self::ReducedMotion => config.reduced_motion,
            Self::Bar(bar) => config.bar == bar,
            Self::Clock(clock) => config.clock == clock,
            Self::ShowSeconds => config.show_seconds,
            Self::ShowDate => !config.hide_date,
            Self::OpensTo(tab) => config.launcher_tab == tab,
            Self::Configure(_)
            | Self::Back
            | Self::Step(_)
            | Self::Toggle(_)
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
    /// A divider, how far it still has to travel, and the travel.
    Rule(Rect, f32, Tween),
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
            Self::Rule(..) => {}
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

    fn under(self, canvas: &mut PixmapMut, theme: &Theme, now: Instant, scale: u32) {
        if let Self::Rule(area, from, travel) = self {
            let left = from * (1.0 - travel.value(now));
            let y = (area.y as f32 + left).round().max(0.0) as u32;
            fill_rounded(canvas, Rect { y, ..area }, 0, theme.divider, scale);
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
            Self::Rule(..) => return,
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

fn symbol(widget: Widget) -> Icon {
    match widget {
        Widget::Launcher => Icon::Launcher,
        Widget::Notifications => Icon::Bell,
        Widget::Clipboard => Icon::Clipboard,
        Widget::Volume => Icon::VolumeHigh,
        Widget::Network => Icon::WifiHigh,
        Widget::Bluetooth => Icon::Bluetooth,
        Widget::Battery => Icon::BatteryHigh,
        Widget::Clock => Icon::Clock,
        Widget::Desktop => Icon::Desktop,
    }
}

fn row_button(widget: Widget, area: Rect, shown: bool) -> Button {
    let words = if shown {
        label(name(widget))
    } else {
        Element::Quiet(name(widget).into())
    };
    let parts = vec![
        Element::Leading(Icon::Grip),
        Element::Leading(symbol(widget)),
        words,
    ];
    let area = Rect {
        width: area.width - CONTROLS,
        ..area
    };
    let mut button = Button::sized(area, Element::Row(parts));
    button.state.subtle = true;
    button.left = true;
    button.key = Some(widget as u8 * KEYS);
    button
}

fn configurable(widget: Widget) -> bool {
    matches!(widget, Widget::Launcher | Widget::Clock)
}

struct Control {
    area: Rect,
    icon: Icon,
    choice: Choice,
    slot: u8,
    disabled: bool,
}

fn controls(widget: Widget, row: Rect, shown: bool) -> impl Iterator<Item = Control> {
    let at = |from_end: u32| {
        let x = row.width + theme::SPACE_XS - from_end * (theme::CONTROL + theme::SPACE_XS);
        inside(row, x, 0, theme::CONTROL, theme::CONTROL)
    };
    let gear = configurable(widget).then(|| Control {
        area: at(2),
        icon: Icon::Gear,
        choice: Choice::Configure(widget),
        slot: 1,
        disabled: false,
    });
    let eye = Control {
        area: at(1),
        icon: if shown { Icon::Eye } else { Icon::EyeOff },
        choice: Choice::Toggle(widget),
        slot: 2,
        disabled: !widget.hideable(),
    };
    gear.into_iter().chain([eye])
}

#[derive(Clone, Copy)]
struct Drag {
    widget: Widget,
    /// Where the pointer took hold: the press, and its height within the row.
    start: (f64, f64),
    grab: f64,
    row: Rect,
    y: f64,
    moving: bool,
}

/// Where each side's rows begin, to tell where a dragged row would land.
#[derive(Clone, Copy, Default)]
struct Slots {
    left: u32,
    right_heading: u32,
    right: u32,
    end: u32,
}

impl Slots {
    /// The side and place under a row whose top is at `top`.
    fn target(self, top: f64) -> (bool, usize) {
        let middle = top + f64::from(theme::CONTROL) / 2.0;
        let right = middle >= f64::from(self.right_heading);
        let first = if right { self.right } else { self.left };
        let at = (middle - f64::from(first)) / f64::from(ROW);
        (right, at.max(0.0) as usize)
    }
}

struct Page {
    area: Rect,
    bottom: u32,
    notes: Vec<Button>,
    items: Vec<Button>,
    choices: Vec<Choice>,
    art: Vec<Art>,
    slots: Slots,
    rows: Vec<(Widget, Rect)>,
    /// The row being dragged, whose place is left empty.
    held: Option<Widget>,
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
            slots: Slots::default(),
            rows: Vec::new(),
            held: None,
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
            let line = Rect {
                x: self.area.x,
                y: self.bottom,
                width: self.area.width,
                height: theme::DIVIDER,
            };
            self.art.push(Art::Rule(line, 0.0, Tween::new(1.0)));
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

    fn segments(&mut self, options: [(&str, Choice); 2], config: &Config) {
        let row = self.row(theme::CONTROL);
        let width = (row.width - theme::SPACE_XS) / 2;
        for (index, (text, choice)) in (0..).zip(options) {
            let x = index * (width + theme::SPACE_XS);
            let area = inside(row, x, 0, width, theme::CONTROL);
            let button = self.add(area, label(text), choice);
            button.outlined = true;
            if choice.current(config) {
                button.state.show_active();
            }
        }
        self.bottom += theme::CONTROL;
    }

    fn detail(&mut self, widget: Widget, config: &Config) {
        self.open();
        let row = self.row(theme::CONTROL);
        let parts = vec![Element::Leading(Icon::Back), label(name(widget))];
        self.add(row, Element::Row(parts), Choice::Back).left = true;
        self.bottom += theme::CONTROL;
        self.close();
        self.open();
        match widget {
            Widget::Launcher => {
                self.caption("Opens to");
                let tabs = [
                    ("All apps", Choice::OpensTo(LauncherTab::All)),
                    ("Pinned", Choice::OpensTo(LauncherTab::Pinned)),
                ];
                self.segments(tabs, config);
            }
            Widget::Clock => {
                self.caption("Clock format");
                let formats = [
                    ("24-hour", Choice::Clock(Hours::TwentyFour)),
                    ("12-hour", Choice::Clock(Hours::Twelve)),
                ];
                self.segments(formats, config);
                self.bottom += INSET;
                self.switch("Show seconds", Choice::ShowSeconds, config);
                self.switch("Show date", Choice::ShowDate, config);
            }
            _ => {}
        }
        self.close();
    }

    fn side(&mut self, heading: &str, widgets: &[Widget], all: Widgets) {
        self.open();
        self.caption(heading);
        if widgets.is_empty() {
            let row = self.row(theme::CONTROL);
            self.note(Element::Caption("Drag a widget here".into()))
                .place(row);
            self.bottom = row.y + ROW;
        }
        for &widget in widgets {
            let row = self.row(theme::CONTROL);
            self.rows.push((widget, row));
            let shown = all.shows(widget);
            if self.held != Some(widget) {
                self.items.push(row_button(widget, row, shown));
                self.choices.push(Choice::Step(widget));
                for control in controls(widget, row, shown) {
                    let content = Element::SmallIcon(control.icon);
                    let button = self.add(control.area, content, control.choice);
                    button.key = Some(widget as u8 * KEYS + control.slot);
                    button.state.disabled = control.disabled;
                    button.inked = shown && !control.disabled;
                }
            }
            self.bottom += ROW;
        }
        self.close();
    }

    fn unavailable(&mut self, missing: &[Widget], all: Widgets) {
        if missing.is_empty() {
            return;
        }
        self.open();
        self.caption("Unavailable");
        for &widget in missing {
            let row = self.row(theme::CONTROL);
            let parts = vec![
                Element::Leading(Icon::Grip),
                Element::Leading(symbol(widget)),
                label(name(widget)),
            ];
            let note = self.note(Element::Row(parts));
            note.place(Rect {
                width: row.width - CONTROLS,
                ..row
            });
            note.inset = theme::ROW_INSET;
            note.state.disabled = true;
            for control in controls(widget, row, all.shows(widget)) {
                let content = Element::SmallIcon(control.icon);
                let button = self.add(control.area, content, control.choice);
                button.state.disabled = true;
            }
            self.bottom = row.y + ROW;
        }
        self.close();
    }

    fn bar(&mut self, config: &Config, widgets: Widgets, missing: &[Widget]) {
        self.open();
        self.caption("Bar position");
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
        let offered = |side: &[Widget]| -> Vec<Widget> {
            side.iter()
                .copied()
                .filter(|widget| !missing.contains(widget))
                .collect()
        };
        let heading = theme::CONTROL_S;
        self.slots.left = self.bottom + heading;
        self.side("Left", &offered(widgets.left()), widgets);
        // The next section starts with its divider.
        self.slots.right_heading = self.bottom;
        self.slots.right = self.bottom + theme::DIVIDER + INSET + heading;
        self.side("Right", &offered(widgets.right()), widgets);
        self.slots.end = self.bottom;
        self.unavailable(missing, widgets);
    }

    fn link(&mut self, name: &str, mark: Option<Icon>, detail: String, url: &'static str) {
        let row = self.row(theme::CONTROL);
        // Wider than the text column, so the hover fill has room around the words.
        let area = Rect {
            x: row.x - INSET,
            width: row.width + 2 * INSET,
            ..row
        };
        let title = match mark {
            Some(icon) => action(icon, name),
            None => label(name),
        };
        let destination = Element::Row(vec![
            Element::Caption(detail),
            Element::SmallIcon(Icon::External),
        ]);
        let content = Element::Spread(Box::new(title), Box::new(destination), row.width);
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
        let detail = "MIT \u{b7} github.com".into();
        self.link("Source code", Some(Icon::GitHub), detail, REPOSITORY);
        self.close();
        self.open();
        self.caption("Credits");
        for (name, license, url) in CREDITS {
            let host = url.trim_start_matches("https://").split('/').next();
            let host = host.unwrap_or_default().trim_start_matches("www.");
            self.link(name, None, format!("{license} \u{b7} {host}"), url);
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
    /// An order chosen here that the config has not caught up with yet.
    preview: Option<Widgets>,
    drag: Option<Drag>,
    /// A row just let go, and how lifted it was then.
    settling: Option<(Drag, f32)>,
    /// How far a dragged row has risen out of the list.
    lift: Tween,
    slots: Slots,
    rows: Vec<(Widget, Rect)>,
    missing: Vec<Widget>,
    detail: Option<Widget>,
    drawn: (usize, Option<Widget>),
    pointer: (f64, f64),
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

    fn edge_speed(&self) -> f64 {
        if !self.drag.is_some_and(|drag| drag.moving) {
            return 0.0;
        }
        let on_screen = self.pointer.1 - self.dialog.scrolled();
        let top = f64::from(self.dialog.content().y);
        let bottom = f64::from(self.size.1);
        let speed = if on_screen < top + EDGE {
            -EDGE_SPEED
        } else if on_screen > bottom - EDGE {
            EDGE_SPEED
        } else {
            return 0.0;
        };
        if self.dialog.can_scroll(speed) {
            speed
        } else {
            0.0
        }
    }

    fn show_detail(&mut self, detail: Option<Widget>) {
        self.detail = detail;
        self.settling = None;
        self.dialog.turn();
    }

    fn refresh(&mut self, config: &Config) {
        if config.accent != self.accent.1 {
            let mut tween = Tween::new(0.0);
            tween.go(1.0, motion::ROLL, Instant::now());
            self.accent = (self.accent.1, config.accent, tween);
        }
        let mut page = Page::new(self.dialog.content());
        if self.preview == Some(config.widgets) {
            self.preview = None;
        }
        let dragged = self.drag.filter(|drag| drag.moving);
        page.held = dragged
            .or(self.settling.map(|(drag, _)| drag))
            .map(|drag| drag.widget);
        match self.dialog.tab() {
            APPEARANCE => page.appearance(config),
            BAR => match self.detail {
                Some(widget) => page.detail(widget, config),
                None => page.bar(
                    config,
                    self.preview.unwrap_or(config.widgets),
                    &self.missing,
                ),
            },
            _ => page.about(self.confirming),
        }
        if let Some(error) = &self.error {
            let note = page.note(Element::Caption(error.clone()));
            note.danger = Fade::at(true);
        }
        self.choices = page.choices;
        let now = Instant::now();
        let mut old = self.art.iter().filter_map(|piece| match *piece {
            Art::Rule(area, from, travel) => Some(area.y as f32 + from * (1.0 - travel.value(now))),
            _ => None,
        });
        let drawing = (self.dialog.tab(), self.detail);
        if self.drawn == drawing {
            for piece in &mut page.art {
                if let Art::Rule(area, from, travel) = piece {
                    let Some(was) = old.next() else { break };
                    if was != area.y as f32 {
                        *from = was - area.y as f32;
                        *travel = Tween::new(0.0);
                        travel.go(1.0, motion::SLOW, now);
                    }
                }
            }
        }
        self.drawn = drawing;
        self.art = page.art;
        self.slots = page.slots;
        self.rows = page.rows;
        self.dialog.reserve(page.bottom);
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
            preview: None,
            drag: None,
            settling: None,
            lift: Tween::new(0.0),
            slots: Slots::default(),
            rows: Vec::new(),
            missing: self.missing_widgets(),
            detail: None,
            drawn: (APPEARANCE, None),
            pointer: (0.0, 0.0),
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

    fn missing_widgets(&self) -> Vec<Widget> {
        let Some(bar) = self.bars.first() else {
            return Vec::new();
        };
        WIDGETS
            .into_iter()
            .filter(|&widget| !bar.offers(widget))
            .collect()
    }

    pub fn follow_availability(&mut self) {
        let missing = self.missing_widgets();
        let Some(settings) = &mut self.settings else {
            return;
        };
        if settings.missing == missing {
            return;
        }
        settings.missing = missing;
        settings.drag = None;
        settings.settling = None;
        settings.preview = None;
        settings.refresh(&self.config);
        let qh = self.qh.clone();
        self.draw_settings(&qh);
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
                settings.settling = None;
                settings.detail = None;
                if settings.drag.take().is_some() {
                    settings.preview = None;
                }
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
                    Choice::Configure(widget) => {
                        settings.show_detail(Some(widget));
                        Ok(())
                    }
                    Choice::Back => {
                        settings.show_detail(None);
                        Ok(())
                    }
                    Choice::Reset => {
                        settings.preview = None;
                        Config::reset()
                    }
                    Choice::Open(url) => session::open(url),
                    Choice::OpenConfig => Config::ensure_file()
                        .and_then(|path| session::open(&path.to_string_lossy())),
                    Choice::Step(widget) | Choice::Toggle(widget) => {
                        let mut widgets = settings.preview.unwrap_or(self.config.widgets);
                        if matches!(choice, Choice::Step(_)) {
                            widgets.step_among(widget, &settings.missing);
                        } else {
                            widgets.toggle(widget);
                        }
                        settings.preview = Some(widgets);
                        Config::save(|config| config.widgets = widgets)
                    }
                    _ => Config::save(|config| choice.apply(config)),
                };
                if saved.is_err() {
                    settings.preview = None;
                }
                settings.error = saved.err();
                settings.refresh(&self.config);
                if matches!(choice, Choice::Configure(_) | Choice::Back) {
                    settings.dialog.follow(0);
                }
                if let Choice::Step(widget) | Choice::Toggle(widget) = choice {
                    let moved = |c: &Choice| match (choice, c) {
                        (Choice::Step(_), Choice::Step(w)) => *w == widget,
                        (Choice::Toggle(_), Choice::Toggle(w)) => *w == widget,
                        _ => false,
                    };
                    if let Some(item) = settings.choices.iter().position(moved) {
                        settings.dialog.follow(item);
                    }
                }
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
        if !self.settings.as_ref().is_some_and(|s| s.owns(surface)) {
            return false;
        }
        if !matches!(button, BTN_MIDDLE | BTN_RIGHT) {
            if self.drag_row(qh, input) {
                return true;
            }
            let Some(settings) = &mut self.settings else {
                return true;
            };
            let picked = settings.dialog.handle(input);
            self.picked(qh, picked);
        }
        true
    }

    pub fn settings_scroll(
        &mut self,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        amount: f64,
    ) -> bool {
        let Some(settings) = self.settings.as_mut().filter(|s| s.owns(surface)) else {
            return false;
        };
        let (x, y) = settings.pointer;
        let on_screen = y - settings.dialog.scrolled();
        settings.dialog.scroll(amount);
        self.follow_scroll(qh, x, on_screen);
        true
    }

    fn follow_scroll(&mut self, qh: &QueueHandle<Self>, x: f64, on_screen: f64) {
        if !self.drag_row(qh, Input::At(x, on_screen)) {
            self.draw_settings(qh);
        }
    }

    /// Follows a row being dragged. True when the input needs nothing more.
    fn drag_row(&mut self, qh: &QueueHandle<Self>, input: Input) -> bool {
        let Some(settings) = &mut self.settings else {
            return false;
        };
        match input {
            Input::At(x, y) => {
                let y = y + settings.dialog.scrolled();
                settings.pointer = (x, y);
                let Some(mut drag) = settings.drag else {
                    return false;
                };
                let scrolled = settings.dialog.scrolled();
                let page_top = scrolled + f64::from(settings.dialog.content().y);
                let highest = page_top.max(f64::from(settings.slots.left));
                let window_end = scrolled + f64::from(settings.size.1 - theme::CONTROL);
                let list_end = settings.slots.end.saturating_sub(INSET + theme::CONTROL);
                let lowest = window_end.min(f64::from(list_end));
                drag.y = (y - drag.grab).min(lowest).max(highest);
                let far = (x - drag.start.0).abs().max((y - drag.start.1).abs()) > SLACK;
                let began = !drag.moving && far;
                drag.moving |= far;
                settings.drag = Some(drag);
                if !drag.moving {
                    return false;
                }
                let before = settings.preview.unwrap_or(self.config.widgets);
                let mut widgets = before;
                let (right, at) = settings.slots.target(drag.y);
                widgets.insert_among(drag.widget, right, at, &settings.missing);
                if began {
                    settings.settling = None;
                    settings.lift = Tween::new(0.0);
                    settings.lift.go(1.0, motion::ROLL, Instant::now());
                    // Lets go of the hover on the row that was picked up.
                    settings.dialog.handle(Input::Gone);
                }
                if began || widgets != before {
                    settings.preview = Some(widgets);
                    settings.refresh(&self.config);
                }
            }
            Input::Press => {
                let (x, y) = settings.pointer;
                let top = f64::from(settings.dialog.content().y);
                if y - settings.dialog.scrolled() < top {
                    return false;
                }
                let row = settings.rows.iter().find(|(_, row)| {
                    row.contains(x, y) && x < f64::from(row.x + row.width - CONTROLS)
                });
                settings.drag = row.map(|&(widget, row)| Drag {
                    widget,
                    start: (x, y),
                    grab: y - f64::from(row.y),
                    row,
                    y: f64::from(row.y),
                    moving: false,
                });
                return false;
            }
            Input::Release => {
                // A click on a row does nothing: only the keyboard steps it.
                let Some(drag) = settings.drag.take() else {
                    return false;
                };
                settings.dialog.handle(Input::Gone);
                if drag.moving {
                    let now = Instant::now();
                    settings.settling = Some((drag, settings.lift.value(now)));
                    settings.lift.go(0.0, motion::ROLL, now);
                    let widgets = settings.preview.unwrap_or(self.config.widgets);
                    let saved = Config::save(|config| config.widgets = widgets);
                    if saved.is_err() {
                        settings.preview = None;
                    }
                    settings.error = saved.err();
                    settings.refresh(&self.config);
                }
            }
            Input::Gone => {
                if settings.drag.take().is_none() {
                    return false;
                }
                settings.preview = None;
                settings.refresh(&self.config);
                self.draw_settings(qh);
                return false;
            }
        }
        self.draw_settings(qh);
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
        let speed = settings.edge_speed();
        if speed == 0.0 {
            self.draw_settings(qh);
            return true;
        }
        let (x, y) = settings.pointer;
        let on_screen = y - settings.dialog.scrolled();
        settings.dialog.nudge(speed);
        self.follow_scroll(qh, x, on_screen);
        true
    }

    pub fn draw_settings(&mut self, qh: &QueueHandle<Self>) {
        let Some(settings) = self.settings.as_mut().filter(|s| s.configured) else {
            return;
        };
        if settings.settling.is_some() && !settings.lift.animating(Instant::now()) {
            settings.settling = None;
            settings.refresh(&self.config);
        }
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
            let shown = settings.preview.unwrap_or(config.widgets);
            let level = settings.lift.value(now).clamp(0.0, 1.0);
            let dragged = settings.drag.filter(|drag| drag.moving);
            let settling = settings.settling.map(|(drag, from)| {
                let row = settings.rows.iter().find(|(w, _)| *w == drag.widget);
                let to = row.map_or(drag.y, |(_, row)| f64::from(row.y));
                // The way back down also carries it to its place.
                let left = f64::from(level / from.max(f32::EPSILON)).min(1.0);
                let y = to + (drag.y - to) * left;
                Drag { y, ..drag }
            });
            let lifted = dragged.or(settling).map(|drag| {
                let row = Rect {
                    y: drag.y.max(0.0).round() as u32,
                    ..drag.row
                };
                let visible = shown.shows(drag.widget);
                let mut button = row_button(drag.widget, row, visible);
                button.state.on_surface = true;
                let beside: Vec<Button> = controls(drag.widget, row, visible)
                    .map(|control| {
                        let content = Element::SmallIcon(control.icon);
                        let mut button = Button::sized(control.area, content);
                        button.state.on_surface = true;
                        button.state.disabled = control.disabled;
                        button.inked = visible && !control.disabled;
                        button.presence = 1.0 - level;
                        button
                    })
                    .collect();
                (button, beside)
            });
            dialog.paint(
                &mut pixmap,
                theme,
                &mut self.assets,
                scale,
                now,
                |canvas, _| {
                    for piece in art {
                        piece.under(canvas, theme, now, scale);
                    }
                },
                |canvas, assets| {
                    for piece in art {
                        piece.over(canvas, assets, theme, config, accent, dialog, now, scale);
                    }
                    if let Some((button, beside)) = &lifted {
                        let area = button.area();
                        let fill = faded(theme.surface, level);
                        fill_rounded(canvas, area, theme::RADIUS, fill, scale);
                        let edge = faded(theme.border, level);
                        border(canvas, area, theme::RADIUS, edge, scale);
                        button.paint(canvas, theme, assets, scale, now);
                        for control in beside {
                            control.paint(canvas, theme, assets, scale, now);
                        }
                    }
                },
            );
        }
        let surface = settings.window.wl_surface();
        if !settings.frame_pending
            && (settings.dialog.animating(now)
                || settings.edge_speed() != 0.0
                || settings.accent.2.animating(now)
                || settings.lift.animating(now)
                || settings.settling.is_some()
                || settings
                    .art
                    .iter()
                    .any(|piece| matches!(piece, Art::Rule(_, _, travel) if travel.animating(now))))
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
