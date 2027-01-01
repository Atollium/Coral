use super::{color::oklch, state::mix};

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
    fn pastel(self) -> u32 {
        match self {
            Self::Red => 0xffff_9b94,
            Self::Orange => 0xffff_b28d,
            Self::Yellow => 0xfffd_d492,
            Self::Green => 0xff81_dca2,
            Self::Blue => 0xff81_bdfc,
            Self::Purple => 0xffc0_adff,
            Self::Pink => 0xffff_9fc2,
        }
    }

    fn hue(self) -> f64 {
        match self {
            Self::Red => 24.0,
            Self::Orange => 47.0,
            Self::Yellow => 79.0,
            Self::Green => 155.0,
            Self::Blue => 251.0,
            Self::Purple => 294.0,
            Self::Pink => 357.0,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: u32,
    pub surface: u32,
    pub hover: u32,
    pub pressed: u32,
    pub selected: u32,
    pub selected_hover: u32,
    pub selected_pressed: u32,
    pub border: u32,
    pub divider: u32,
    pub outline: u32,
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
    pub fn dark(accent: Accent) -> Self {
        let hue = accent.hue();
        let neutral = |lightness| oklch(lightness, 0.008, hue);
        let bg = neutral(0.17);
        let surface = neutral(0.21);
        let text = neutral(0.93);
        let fill = accent.pastel();
        let tinted = |amount| mix(surface, fill, amount);
        Self {
            bg,
            surface,
            hover: neutral(0.26),
            pressed: neutral(0.30),
            selected: tinted(0.11),
            selected_hover: tinted(0.15),
            selected_pressed: tinted(0.19),
            border: neutral(0.34),
            divider: neutral(0.29),
            outline: neutral(0.56),
            text,
            muted: neutral(0.73),
            accent: fill,
            accent_hover: mix(fill, text, 0.12),
            accent_pressed: mix(fill, bg, 0.12),
            on_accent: oklch(0.20, 0.02, hue),
            danger: oklch(0.74, 0.15, 25.0),
            selection: tinted(0.30),
        }
    }

    pub fn light(accent: Accent) -> Self {
        let hue = accent.hue();
        let neutral = |lightness, chroma| oklch(lightness, chroma, hue);
        let surface = neutral(0.99, 0.003);
        let text = neutral(0.24, 0.015);
        let fill = oklch(0.48, 0.12, hue);
        let tinted = |amount| mix(surface, accent.pastel(), amount);
        Self {
            bg: neutral(0.955, 0.006),
            surface,
            hover: neutral(0.93, 0.008),
            pressed: neutral(0.90, 0.01),
            selected: tinted(0.22),
            selected_hover: tinted(0.32),
            selected_pressed: tinted(0.42),
            border: neutral(0.86, 0.008),
            divider: neutral(0.915, 0.008),
            outline: neutral(0.62, 0.008),
            text,
            muted: neutral(0.47, 0.015),
            accent: fill,
            accent_hover: mix(fill, text, 0.12),
            accent_pressed: mix(fill, text, 0.24),
            on_accent: surface,
            danger: oklch(0.51, 0.18, 27.0),
            selection: tinted(0.50),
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
            ];
            for ground in grounds {
                for color in [theme.text, theme.muted] {
                    assert!(contrast(color, ground) >= READABLE);
                }
                assert!(contrast(theme.accent, ground) >= VISIBLE);
            }
            for fill in [theme.accent, theme.accent_hover, theme.accent_pressed] {
                assert!(contrast(theme.on_accent, fill) >= READABLE);
            }
            assert!(contrast(theme.danger, theme.surface) >= READABLE);
            assert!(contrast(theme.outline, theme.surface) >= VISIBLE);
        }
    }
}
