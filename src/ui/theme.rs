use super::{color::oklch, state::mix};

pub const SPACE_XXS: u32 = 2;
pub const SPACE_XS: u32 = 4;
pub const SPACE_S: u32 = 8;
pub const RADIUS: u32 = 9;
pub const RADIUS_ITEM: u32 = 6;
pub const RADIUS_PANEL: u32 = 10;
pub const RADIUS_CARD: u32 = 8;
pub const RADIUS_SHEET: u32 = 10;
pub const RADIUS_TOOLTIP: u32 = 6;
pub const SHEET_EDGE: u32 = 12;
pub const ICON_XS: u32 = 12;
pub const ICON_S: u32 = 16;
pub const ICON: u32 = 18;
pub const ICON_APP: u32 = 20;
pub const ICON_L: u32 = 24;
pub const DIVIDER: u32 = 1;
pub const CONTROL_S: u32 = 24;
pub const CONTROL: u32 = 32;
pub const CONTROL_L: u32 = 40;
pub const ROW: u32 = 48;
pub const ROW_GAP: u32 = SPACE_XS;
pub const PANEL_PADDING: u32 = SPACE_XS;
pub const ROW_INSET: u32 = SPACE_S;
pub const DIVIDER_INSET: u32 = PANEL_PADDING + SPACE_S;
pub const SCREEN_GAP: u32 = SPACE_S;
pub const STROKE_FOCUS: u32 = 2;
pub const STROKE_MARK: u32 = 4;
pub const RADIUS_MARK: u32 = STROKE_MARK / 2;

pub const WEIGHT: f32 = 400.0;

#[derive(Clone, Copy, PartialEq)]
pub struct Type {
    pub size: u32,
    muted: bool,
    pub heavy: bool,
}

pub const DISPLAY: Type = Type {
    size: 22,
    muted: false,
    heavy: true,
};
pub const TITLE: Type = Type {
    size: 16,
    muted: false,
    heavy: true,
};
pub const BODY: Type = Type {
    size: 14,
    muted: false,
    heavy: false,
};
pub const BODY_MUTED: Type = Type {
    size: 14,
    muted: true,
    heavy: false,
};
pub const CAPTION: Type = Type {
    size: 12,
    muted: false,
    heavy: false,
};
pub const CAPTION_MUTED: Type = Type {
    size: 12,
    muted: true,
    heavy: false,
};

const HEAVY_KEY: u32 = 1 << 31;

impl Type {
    pub fn key(self) -> u32 {
        if self.heavy {
            self.size | HEAVY_KEY
        } else {
            self.size
        }
    }

    pub fn parts(key: u32) -> (u32, bool) {
        (key & !HEAVY_KEY, key & HEAVY_KEY != 0)
    }

    pub fn color(self, theme: &Theme) -> u32 {
        if self.muted {
            theme.muted
        } else {
            theme.text
        }
    }
}

pub const BAR_HEIGHT: u32 = 48;

#[derive(Clone, Copy, Default)]
#[allow(dead_code)]
pub enum Accent {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    #[default]
    Purple,
    Pink,
}

impl Accent {
    fn hue_saturation_lightness(self) -> (f64, f64, f64) {
        match self {
            Self::Red => (19.0, 1.5, 0.84),
            Self::Orange => (37.0, 1.4, 0.9),
            Self::Yellow => (73.0, 1.38, 1.07),
            Self::Green => (145.0, 1.6, 0.95),
            Self::Blue => (248.0, 1.45, 0.82),
            Self::Purple => (298.0, 1.28, 0.9),
            Self::Pink => (340.0, 1.35, 0.93),
        }
    }
}

const NEGATIVE: (f64, f64, f64) = (23.0, 1.9, 0.83);

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub struct Theme {
    pub bg: u32,
    pub surface: u32,
    pub hover: u32,
    pub pressed: u32,
    pub selected: u32,
    pub selected_hover: u32,
    pub selected_pressed: u32,
    pub text: u32,
    pub muted: u32,
    pub accent_text: u32,
    pub accent_line_hover: u32,
    pub accent_line_pressed: u32,
    pub on_accent_line: u32,
    pub danger: u32,
    pub border: u32,
    pub divider: u32,
    pub selection: u32,
    pub row: u32,
    pub row_hover: u32,
    pub row_pressed: u32,
    pub group: u32,
    pub tint: u32,
    pub accent_fill: u32,
    pub on_fill: u32,
    pub glow: u32,
    pub menu: u32,
    pub menu_border: u32,
    pub menu_hover: u32,
    pub field: u32,
    pub field_border: u32,
    pub field_focus: u32,
    pub focus_glow: u32,
    pub highlight: u32,
}

impl Theme {
    pub fn dark(accent: Accent) -> Self {
        let (hue, saturation, lightness) = accent.hue_saturation_lightness();
        let surface = |l, chroma: f64| oklch(l, saturation * chroma, hue);
        let root = surface(0.18, 0.03);
        let card = surface(0.21, 0.03);
        let raised = surface(0.26, 0.03);
        let button = surface(0.29, 0.04);
        let shade = |l: f64| oklch(lightness * l, saturation * 0.46, hue);
        let fill = shade(0.7);
        let deep = shade(0.49);
        let soft = saturation.min(1.0) * 0.07;
        let ink = oklch(0.0, 0.0, hue);
        let (negative_hue, negative_saturation, negative_lightness) = NEGATIVE;
        Self {
            bg: root,
            surface: card,
            hover: mix(card, raised, 0.6),
            pressed: mix(card, raised, 0.8),
            selected: mix(card, deep, 0.2),
            selected_hover: mix(card, deep, 0.3),
            selected_pressed: mix(card, deep, 0.4),
            text: oklch(0.87, soft, hue),
            muted: oklch(0.6, soft, hue),
            accent_text: fill,
            accent_line_hover: shade(0.658),
            accent_line_pressed: shade(0.616),
            on_accent_line: ink,
            danger: oklch(
                negative_lightness * 0.72,
                negative_saturation * 0.46,
                negative_hue,
            ),
            border: mix(card, button, 0.7),
            divider: mix(card, button, 0.6),
            selection: mix(card, deep, 0.5),
            row: button,
            row_hover: mix(root, button, 0.9),
            row_pressed: mix(root, button, 0.8),
            group: card,
            tint: mix(card, deep, 0.2),
            accent_fill: fill,
            on_fill: ink,
            glow: deep,
            menu: oklch(0.16, saturation * 0.02, hue),
            menu_border: mix(oklch(0.16, saturation * 0.02, hue), button, 0.5),
            menu_hover: mix(oklch(0.16, saturation * 0.02, hue), raised, 0.6),
            field: mix(card, button, 0.3),
            field_border: mix(card, button, 0.6),
            field_focus: mix(card, shade(0.72), 0.3),
            focus_glow: shade(0.49),
            highlight: oklch(lightness * 0.92, saturation * 0.4, hue),
        }
    }

    pub fn light(accent: Accent) -> Self {
        let (hue, saturation, lightness) = accent.hue_saturation_lightness();
        let gray = |l| oklch(l, 0.0, hue);
        let root = oklch(0.98, saturation * 0.02, hue);
        let card = gray(1.0);
        let raised = gray(0.91);
        let button = gray(0.94);
        let line = gray(0.82);
        let shade = |l: f64| oklch(lightness * l, saturation * 0.4, hue);
        let fill = shade(0.76);
        let deep = oklch(
            lightness.clamp(0.7, 1.1) * 0.63,
            saturation.min(2.0) * 0.6,
            hue,
        );
        let ink = gray(0.0);
        let (negative_hue, negative_saturation, negative_lightness) = NEGATIVE;
        Self {
            bg: root,
            surface: card,
            hover: mix(card, raised, 0.6),
            pressed: mix(card, raised, 0.8),
            selected: mix(card, deep, 0.2),
            selected_hover: mix(card, deep, 0.3),
            selected_pressed: mix(card, deep, 0.4),
            text: oklch(0.28, saturation * 0.04, hue),
            muted: oklch(0.55, saturation * 0.02, hue),
            accent_text: fill,
            accent_line_hover: mix(fill, deep, 0.2),
            accent_line_pressed: mix(fill, deep, 0.4),
            on_accent_line: ink,
            danger: oklch(
                negative_lightness * 0.51,
                negative_saturation * 0.33,
                negative_hue,
            ),
            border: gray(0.87),
            divider: mix(card, line, 0.55),
            selection: mix(card, deep, 0.5),
            row: button,
            row_hover: mix(root, button, 0.9),
            row_pressed: mix(root, button, 0.8),
            group: card,
            tint: mix(card, deep, 0.2),
            accent_fill: fill,
            on_fill: ink,
            glow: deep,
            menu: card,
            menu_border: gray(0.86),
            menu_hover: mix(card, raised, 0.6),
            field: mix(card, button, 0.3),
            field_border: mix(card, button, 0.6),
            field_focus: mix(card, shade(0.51), 0.3),
            focus_glow: shade(0.49),
            highlight: oklch(lightness * 0.92, saturation * 0.4, hue),
        }
    }
}
