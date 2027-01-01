use super::color::lch;

pub const SPACE_XXS: u32 = 2;
pub const SPACE_XS: u32 = 4;
pub const SPACE_S: u32 = 8;
pub const RADIUS: u32 = 4;
pub const RADIUS_PANEL: u32 = 8;
pub const ICON_XS: u32 = 12;
pub const ICON_S: u32 = 16;
pub const ICON: u32 = 18;
pub const ICON_APP: u32 = 20;
pub const ICON_L: u32 = 24;
pub const DIVIDER: u32 = 1;
pub const CONTROL_S: u32 = 24;
pub const CONTROL: u32 = 32;
pub const CONTROL_L: u32 = 40;
pub const ROW: u32 = CONTROL_L;
pub const ROW_GAP: u32 = SPACE_XS;
pub const MENU_GAP: u32 = SPACE_XXS;
pub const PANEL_PADDING: u32 = SPACE_XS;
pub const ROW_INSET: u32 = SPACE_S;
pub const DIVIDER_INSET: u32 = PANEL_PADDING + SPACE_S;
pub const SCREEN_GAP: u32 = SPACE_S;
pub const STROKE_FOCUS: u32 = 2;
pub const STROKE_MARK: u32 = 3;
pub const RADIUS_MARK: u32 = 1;

pub const WEIGHT: f32 = 400.0;

#[derive(Clone, Copy, PartialEq)]
pub struct Type {
    pub size: u32,
    muted: bool,
}

pub const DISPLAY: Type = Type {
    size: 20,
    muted: false,
};
pub const BODY: Type = Type {
    size: 13,
    muted: false,
};
pub const BODY_MUTED: Type = Type {
    size: 13,
    muted: true,
};
pub const CAPTION: Type = Type {
    size: 12,
    muted: false,
};
pub const CAPTION_MUTED: Type = Type {
    size: 12,
    muted: true,
};

impl Type {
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
    #[default]
    Blue,
    Purple,
    Pink,
}

impl Accent {
    fn lightness_chroma_hue(self) -> (f64, f64, f64) {
        match self {
            Self::Red => (0.74, 0.30, 30.0),
            Self::Orange => (0.79, 0.28, 52.0),
            Self::Yellow => (0.87, 0.24, 80.0),
            Self::Green => (0.81, 0.25, 152.0),
            Self::Blue => (0.75, 0.26, 255.0),
            Self::Purple => (0.75, 0.27, 292.0),
            Self::Pink => (0.76, 0.29, 358.0),
        }
    }
}

const HOVER_LIGHTEN: f64 = 0.04;
const PRESS_DARKEN: f64 = 0.06;
const TINT: f64 = 0.006;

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
    pub accent: u32,
    pub accent_hover: u32,
    pub accent_pressed: u32,
    pub on_accent: u32,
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
}

impl Theme {
    pub fn dark(accent: Accent) -> Self {
        let (lightness, chroma, hue) = accent.lightness_chroma_hue();
        let gray = |l| lch(l, TINT, hue);
        Self {
            bg: gray(0.04),
            surface: gray(0.07),
            hover: gray(0.13),
            pressed: gray(0.18),
            selected: gray(0.11),
            selected_hover: gray(0.16),
            selected_pressed: gray(0.20),
            text: gray(0.94),
            muted: gray(0.68),
            accent: lch(lightness, chroma, hue),
            accent_hover: lch(lightness + HOVER_LIGHTEN, chroma, hue),
            accent_pressed: lch(lightness - PRESS_DARKEN, chroma, hue),
            on_accent: gray(0.12),
            accent_text: lch(lightness, chroma, hue),
            accent_line_hover: lch(lightness + HOVER_LIGHTEN, chroma, hue),
            accent_line_pressed: lch(lightness - PRESS_DARKEN, chroma, hue),
            on_accent_line: gray(0.12),
            danger: lch(0.70, 0.34, 28.0),
            border: gray(0.18),
            divider: gray(0.24),
            selection: lch(0.42, 0.12, hue),
            row: gray(0.14),
            row_hover: gray(0.17),
            row_pressed: gray(0.21),
        }
    }

    pub fn light(accent: Accent) -> Self {
        let (lightness, chroma, hue) = accent.lightness_chroma_hue();
        let gray = |l| lch(l, TINT, hue);
        Self {
            bg: gray(0.96),
            surface: gray(0.99),
            hover: gray(0.91),
            pressed: gray(0.86),
            selected: gray(0.99),
            selected_hover: gray(0.935),
            selected_pressed: gray(0.885),
            text: gray(0.15),
            muted: gray(0.38),
            accent: lch(lightness, chroma, hue),
            accent_hover: lch(lightness + HOVER_LIGHTEN, chroma, hue),
            accent_pressed: lch(lightness - PRESS_DARKEN, chroma, hue),
            on_accent: gray(0.12),
            accent_text: lch(0.45, 0.20, hue),
            accent_line_hover: lch(0.50, 0.20, hue),
            accent_line_pressed: lch(0.38, 0.20, hue),
            on_accent_line: gray(0.99),
            danger: lch(0.38, 0.38, 28.0),
            border: gray(0.87),
            divider: gray(0.82),
            selection: lch(0.87, 0.10, hue),
            row: gray(0.925),
            row_hover: gray(0.90),
            row_pressed: gray(0.84),
        }
    }
}
