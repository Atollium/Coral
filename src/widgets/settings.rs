use std::time::Instant;

use resvg::tiny_skia::PixmapMut;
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
        button::Button,
        dialog::{Dialog, Picked},
        icon::Icon,
        layout::{label, Element},
        popup::Key,
        state::{Fade, Input, Rect},
        theme::{self, Accent},
    },
};

const SIZE: (u32, u32) = (520, 360);
const TABS: [(Icon, &str); 2] = [(Icon::Brightness, "Appearance"), (Icon::Desktop, "Bar")];
const APPEARANCE: usize = 0;
const COLUMNS: u32 = 4;

#[derive(Clone, Copy)]
enum Choice {
    Theme(Appearance),
    Accent(Accent),
    ReducedMotion,
    Bar(Position),
    Clock(Hours),
}

impl Choice {
    fn apply(self, config: &mut Config) {
        match self {
            Self::Theme(theme) => config.theme = theme,
            Self::Accent(accent) => config.accent = accent,
            Self::ReducedMotion => config.reduced_motion = !config.reduced_motion,
            Self::Bar(bar) => config.bar = bar,
            Self::Clock(clock) => config.clock = clock,
        }
    }

    fn current(self, config: &Config) -> bool {
        match self {
            Self::Theme(theme) => config.theme == theme,
            Self::Accent(accent) => config.accent == accent,
            Self::ReducedMotion => config.reduced_motion,
            Self::Bar(bar) => config.bar == bar,
            Self::Clock(clock) => config.clock == clock,
        }
    }
}

struct Page {
    area: Rect,
    bottom: u32,
    notes: Vec<Button>,
    items: Vec<Button>,
    choices: Vec<Choice>,
}

impl Page {
    fn new(area: Rect) -> Self {
        Self {
            area,
            bottom: area.y,
            notes: Vec::new(),
            items: Vec::new(),
            choices: Vec::new(),
        }
    }

    fn note(&mut self, content: Element) -> &mut Button {
        let mut note = Button::sized(
            Rect {
                x: self.area.x,
                y: self.bottom,
                width: self.area.width,
                height: theme::CONTROL_S,
            },
            content,
        );
        note.left = true;
        note.state.subtle = true;
        note.state.on_surface = true;
        self.bottom += theme::CONTROL_S;
        self.notes.push(note);
        let last = self.notes.len() - 1;
        &mut self.notes[last]
    }

    fn group(&mut self, name: &str, choices: &[(&str, Choice)], config: &Config) {
        self.note(Element::Caption(name.into()));
        let width = (self.area.width - (COLUMNS - 1) * theme::SPACE_XS) / COLUMNS;
        for (index, &(text, choice)) in (0..).zip(choices) {
            let area = Rect {
                x: self.area.x + index % COLUMNS * (width + theme::SPACE_XS),
                y: self.bottom + index / COLUMNS * (theme::CONTROL + theme::SPACE_XS),
                width,
                height: theme::CONTROL,
            };
            let mut button = Button::sized(area, label(text));
            button.state.subtle = true;
            button.outlined = true;
            if choice.current(config) {
                button.state.show_active();
            }
            self.items.push(button);
            self.choices.push(choice);
        }
        let rows = (choices.len() as u32).div_ceil(COLUMNS);
        self.bottom += rows * (theme::CONTROL + theme::SPACE_XS) + theme::SPACE_S;
    }

    fn switch(&mut self, name: &str, choice: Choice, config: &Config) {
        let area = Rect {
            x: self.area.x,
            y: self.bottom,
            width: self.area.width,
            height: theme::CONTROL,
        };
        let mut button = Button::sized(area, label(name));
        button.left = true;
        button.state.subtle = true;
        button.switch = Some(Fade::at(choice.current(config)));
        self.items.push(button);
        self.choices.push(choice);
        self.bottom += theme::CONTROL + theme::SPACE_S;
    }
}

fn page(tab: usize, area: Rect, config: &Config) -> Page {
    let mut page = Page::new(area);
    if tab == APPEARANCE {
        let themes = [
            ("Dark", Choice::Theme(Appearance::Dark)),
            ("Light", Choice::Theme(Appearance::Light)),
        ];
        page.group("Theme", &themes, config);
        let accents = [
            ("Red", Choice::Accent(Accent::Red)),
            ("Orange", Choice::Accent(Accent::Orange)),
            ("Yellow", Choice::Accent(Accent::Yellow)),
            ("Green", Choice::Accent(Accent::Green)),
            ("Blue", Choice::Accent(Accent::Blue)),
            ("Purple", Choice::Accent(Accent::Purple)),
            ("Pink", Choice::Accent(Accent::Pink)),
        ];
        page.group("Accent color", &accents, config);
        page.switch("Reduced motion", Choice::ReducedMotion, config);
    } else {
        let positions = [
            ("Bottom", Choice::Bar(Position::Bottom)),
            ("Top", Choice::Bar(Position::Top)),
        ];
        page.group("Position", &positions, config);
        let clocks = [
            ("24-hour", Choice::Clock(Hours::TwentyFour)),
            ("12-hour", Choice::Clock(Hours::Twelve)),
        ];
        page.group("Clock", &clocks, config);
    }
    page
}

pub struct Settings {
    window: Window,
    dialog: Dialog,
    choices: Vec<Choice>,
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
        let mut page = page(self.dialog.tab(), self.dialog.content(), config);
        if let Some(error) = &self.error {
            let note = page.note(Element::Caption(error.clone()));
            note.danger = Fade::at(true);
        }
        self.choices = page.choices;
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
                settings.dialog.select(tab);
                settings.refresh(&self.config);
            }
            Picked::Item(item) => {
                let Some(&choice) = settings.choices.get(item) else {
                    return;
                };
                settings.error = Config::save(|config| choice.apply(config)).err();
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

    fn draw_settings(&mut self, qh: &QueueHandle<Self>) {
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
            settings
                .dialog
                .paint(&mut pixmap, &self.theme, &mut self.assets, scale, now);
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
