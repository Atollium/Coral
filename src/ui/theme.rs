use super::color::lch;

pub const SPACE_XXS: u32 = 2;
pub const SPACE_XS: u32 = 4;
pub const SPACE_S: u32 = 8;
pub const RADIUS: u32 = 8;
pub const RADIUS_PANEL: u32 = 12;
pub const RADIUS_CARD: u32 = 12;
pub const RADIUS_SHEET: u32 = 16;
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
pub const MENU_GAP: u32 = SPACE_XXS;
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
    #[default]
    Yellow,
    Green,
    Blue,
    Purple,
    Pink,
}

impl Accent {
    fn lightness_chroma_hue(self) -> (f64, f64, f64) {
        match self {
            Self::Red => (0.74, 0.30, 30.0),
            Self::Orange => (0.79, 0.28, 52.0),
            Self::Yellow => (0.84, 0.22, 72.0),
            Self::Green => (0.81, 0.25, 152.0),
            Self::Blue => (0.75, 0.26, 255.0),
            Self::Purple => (0.75, 0.27, 292.0),
            Self::Pink => (0.76, 0.29, 358.0),
        }
    }
}

const HOVER_LIGHTEN: f64 = 0.04;
const PRESS_DARKEN: f64 = 0.06;
const TINT: f64 = 0.03;
const INK: f64 = 0.06;
const DARK_TINT: f64 = 0.018;
const DARK_INK: f64 = 0.028;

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
}

impl Theme {
    pub fn dark(accent: Accent) -> Self {
        let (lightness, chroma, hue) = accent.lightness_chroma_hue();
        let gray = |l| lch(l, DARK_TINT, hue);
        Self {
            bg: gray(0.04),
            surface: gray(0.07),
            hover: gray(0.14),
            pressed: gray(0.19),
            selected: gray(0.13),
            selected_hover: gray(0.16),
            selected_pressed: gray(0.22),
            text: lch(0.88, DARK_INK, hue),
            muted: lch(0.60, DARK_INK, hue),
            accent_text: lch(lightness, chroma, hue),
            accent_line_hover: lch(lightness + HOVER_LIGHTEN, chroma, hue),
            accent_line_pressed: lch(lightness - PRESS_DARKEN, chroma, hue),
            on_accent_line: gray(0.07),
            danger: lch(0.70, 0.34, 28.0),
            border: gray(0.18),
            divider: gray(0.15),
            selection: lch(0.42, 0.12, hue),
            row: gray(0.15),
            row_hover: gray(0.18),
            row_pressed: gray(0.21),
            group: gray(0.095),
            tint: lch(0.14, 0.055, hue),
            accent_fill: lch(lightness, chroma, hue),
            on_fill: gray(0.07),
        }
    }

    pub fn light(accent: Accent) -> Self {
        let (lightness, chroma, hue) = accent.lightness_chroma_hue();
        let gray = |l| lch(l, TINT, hue);
        Self {
            bg: gray(0.95),
            surface: gray(0.965),
            hover: gray(0.93),
            pressed: gray(0.89),
            selected: gray(1.0),
            selected_hover: gray(0.95),
            selected_pressed: gray(0.91),
            text: lch(0.24, INK, hue),
            muted: lch(0.42, INK, hue),
            accent_text: lch(0.45, 0.20, hue),
            accent_line_hover: lch(0.50, 0.20, hue),
            accent_line_pressed: lch(0.38, 0.20, hue),
            on_accent_line: gray(0.99),
            danger: lch(0.38, 0.38, 28.0),
            border: gray(0.82),
            divider: gray(0.88),
            selection: lch(0.87, 0.10, hue),
            row: gray(0.935),
            row_hover: gray(0.91),
            row_pressed: gray(0.87),
            group: gray(1.0),
            tint: lch(0.92, 0.06, hue),
            accent_fill: lch(lightness, chroma, hue),
            on_fill: lch(0.18, INK, hue),
        }
    }
}
