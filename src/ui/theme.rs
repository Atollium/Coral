use serde::{Deserialize, Serialize};

use super::{color::lch, state::mix};

pub const SPACE_XXS: u32 = 2;
pub const SPACE_XS: u32 = 4;
pub const SPACE_S: u32 = 8;
pub const RADIUS: u32 = 6;
pub const RADIUS_PANEL: u32 = 10;
pub const ICON_XS: u32 = 12;
pub const ICON_S: u32 = 16;
pub const ICON: u32 = 18;
pub const ICON_APP: u32 = 20;
pub const ICON_L: u32 = 24;
pub const DIVIDER: u32 = 1;
pub const CONTROL_S: u32 = 24;
pub const CONTROL: u32 = 32;
pub const CONTROL_L: u32 = 40;
pub const ROW: u32 = 44;
pub const ROW_GAP: u32 = SPACE_XXS;
pub const PANEL_PADDING: u32 = SPACE_XS;
pub const ROW_INSET: u32 = SPACE_S;
pub const DIVIDER_INSET: u32 = PANEL_PADDING + SPACE_S;
pub const SCREEN_GAP: u32 = SPACE_S;
pub const STROKE_FOCUS: u32 = 2;
pub const STROKE_TAB: u32 = 2;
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
    size: 14,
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

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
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
    fn chroma_hue(self) -> (f64, f64) {
        match self {
            Self::Red => (0.258, 30.6),
            Self::Orange => (0.244, 52.4),
            Self::Yellow => (0.239, 80.0),
            Self::Green => (0.250, 152.2),
            Self::Blue => (0.261, 255.1),
            Self::Purple => (0.268, 292.2),
            Self::Pink => (0.247, 358.3),
        }
    }
}

const DARK_ACCENT: f64 = 0.76;
const LIGHT_ACCENT: f64 = 0.42;
const DANGER_CHROMA_DARK: f64 = 0.30;
const DANGER_CHROMA_LIGHT: f64 = 0.34;
const DANGER_HUE: f64 = 30.0;
const ACCENT_HOVER: f32 = 0.12;
const ACCENT_PRESS_DARK: f32 = 0.12;
const ACCENT_PRESS_LIGHT: f32 = 0.24;
const SELECTION_DARK: f32 = 0.30;
const SELECTION_LIGHT: f32 = 0.22;

fn gray(lightness: f64) -> u32 {
    lch(lightness, 0.0, 0.0)
}

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub bg: u32,
    pub surface: u32,
    pub hover: u32,
    pub pressed: u32,
    pub selected: u32,
    pub selected_hover: u32,
    pub selected_pressed: u32,
    pub thumb: u32,
    pub border: u32,
    pub divider: u32,
    pub outline: u32,
    pub faint: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub accent_pressed: u32,
    pub on_accent: u32,
    pub danger: u32,
    pub selection: u32,
}

impl Theme {
    pub fn blend(&self, to: &Self, amount: f32) -> Self {
        let between = |from: u32, to: u32| mix(from, to, amount);
        Self {
            bg: between(self.bg, to.bg),
            surface: between(self.surface, to.surface),
            hover: between(self.hover, to.hover),
            pressed: between(self.pressed, to.pressed),
            selected: between(self.selected, to.selected),
            selected_hover: between(self.selected_hover, to.selected_hover),
            selected_pressed: between(self.selected_pressed, to.selected_pressed),
            thumb: between(self.thumb, to.thumb),
            border: between(self.border, to.border),
            divider: between(self.divider, to.divider),
            outline: between(self.outline, to.outline),
            faint: between(self.faint, to.faint),
            text: between(self.text, to.text),
            muted: between(self.muted, to.muted),
            accent: between(self.accent, to.accent),
            accent_hover: between(self.accent_hover, to.accent_hover),
            accent_pressed: between(self.accent_pressed, to.accent_pressed),
            on_accent: between(self.on_accent, to.on_accent),
            danger: between(self.danger, to.danger),
            selection: between(self.selection, to.selection),
        }
    }

    pub fn dark(accent: Accent) -> Self {
        let (chroma, hue) = accent.chroma_hue();
        let fill = lch(DARK_ACCENT, chroma, hue);
        let bg = gray(0.11);
        let surface = gray(0.15);
        let text = gray(0.94);
        Self {
            bg,
            surface,
            hover: gray(0.21),
            pressed: gray(0.27),
            selected: gray(0.25),
            selected_hover: gray(0.29),
            selected_pressed: gray(0.31),
            thumb: gray(0.26),
            border: gray(0.28),
            divider: gray(0.23),
            outline: gray(0.52),
            faint: gray(0.50),
            text,
            muted: gray(0.76),
            accent: fill,
            accent_hover: mix(fill, text, ACCENT_HOVER),
            accent_pressed: mix(fill, bg, ACCENT_PRESS_DARK),
            on_accent: gray(0.15),
            danger: lch(0.75, DANGER_CHROMA_DARK, DANGER_HUE),
            selection: mix(surface, fill, SELECTION_DARK),
        }
    }

    pub fn light(accent: Accent) -> Self {
        let (chroma, hue) = accent.chroma_hue();
        let fill = lch(LIGHT_ACCENT, chroma, hue);
        let surface = gray(1.0);
        let text = gray(0.16);
        Self {
            bg: gray(0.955),
            surface,
            hover: gray(0.92),
            pressed: gray(0.84),
            selected: gray(0.875),
            selected_hover: gray(0.855),
            selected_pressed: gray(0.82),
            thumb: surface,
            border: gray(0.855),
            divider: gray(0.905),
            outline: gray(0.57),
            faint: gray(0.62),
            text,
            muted: gray(0.35),
            accent: fill,
            accent_hover: mix(fill, text, ACCENT_HOVER),
            accent_pressed: mix(fill, text, ACCENT_PRESS_LIGHT),
            on_accent: surface,
            danger: lch(0.355, DANGER_CHROMA_LIGHT, DANGER_HUE),
            selection: mix(surface, fill, SELECTION_LIGHT),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const READABLE: f64 = 4.5;
    const VISIBLE: f64 = 3.0;
    const ACCENTS: [Accent; 7] = [
        Accent::Red,
        Accent::Orange,
        Accent::Yellow,
        Accent::Green,
        Accent::Blue,
        Accent::Purple,
        Accent::Pink,
    ];

    fn luminance(color: u32) -> f64 {
        let [_, red, green, blue] = color.to_be_bytes();
        let linear = |channel: u8| {
            let value = f64::from(channel) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue)
    }

    fn contrast(first: u32, second: u32) -> f64 {
        let (first, second) = (luminance(first), luminance(second));
        (first.max(second) + 0.05) / (first.min(second) + 0.05)
    }

    #[test]
    fn every_accent_stays_readable_in_both_themes() {
        for theme in ACCENTS
            .into_iter()
            .flat_map(|accent| [Theme::dark(accent), Theme::light(accent)])
        {
            let grounds = [
                theme.bg,
                theme.surface,
                theme.hover,
                theme.pressed,
                theme.selected,
                theme.selected_hover,
                theme.selected_pressed,
                theme.thumb,
            ];
            for ground in grounds {
                for color in [theme.text, theme.muted, theme.danger] {
                    assert!(contrast(color, ground) >= READABLE);
                }
                assert!(contrast(theme.accent, ground) >= VISIBLE);
            }
            for fill in [theme.accent, theme.accent_hover, theme.accent_pressed] {
                assert!(contrast(theme.on_accent, fill) >= READABLE);
            }
            assert!(contrast(theme.outline, theme.surface) >= VISIBLE);
        }
    }
}
