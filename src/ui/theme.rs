//! Design tokens. Every color Coral draws comes from here.

use super::color::lch;

// Sizes in logical pixels. Components use these and define none of their own.
/// Between stacked controls, as in menus and tabs.
pub const SPACE_XXS: u32 = 2;
pub const SPACE_XS: u32 = 4;
pub const SPACE_S: u32 = 8;
/// Buttons, rows and fields.
pub const RADIUS: u32 = 4;
/// Panels and popups: `RADIUS` plus their `SPACE_XS` padding.
pub const RADIUS_PANEL: u32 = 8;
/// Marks that only inform, such as a pinned row's pin.
pub const ICON_XS: u32 = 12;
/// Icons beside text.
pub const ICON_S: u32 = 16;
/// Icons alone in a button.
pub const ICON: u32 = 18;
/// App icons in popups.
pub const ICON_APP: u32 = 20;
/// App icons on the bar and beside two lines of text.
pub const ICON_L: u32 = 24;
/// Thickness of a dividing line.
pub const DIVIDER: u32 = 1;
/// Small controls, such as a close button.
pub const CONTROL_S: u32 = 24;
/// Buttons, menu rows and taskbar tiles.
pub const CONTROL: u32 = 32;
/// List rows and fields.
pub const CONTROL_L: u32 = 40;
/// Rows of a list: apps, networks and volumes.
pub const ROW: u32 = CONTROL_L;
/// Between the rows of a list.
pub const ROW_GAP: u32 = SPACE_XS;
/// Between the items of a menu.
pub const MENU_GAP: u32 = SPACE_XXS;
/// Between a panel's edge and its content, on every side.
pub const PANEL_PADDING: u32 = SPACE_XS;
/// Inside a button or row, before its content.
pub const ROW_INSET: u32 = SPACE_S;
/// From a panel's edge to the ends of a dividing line.
pub const DIVIDER_INSET: u32 = PANEL_PADDING + SPACE_S;
/// Between a panel and the bar or the screen's edge.
pub const SCREEN_GAP: u32 = SPACE_S;
/// The focus ring and the text caret.
pub const STROKE_FOCUS: u32 = 2;
/// Lines that mark a running, focused or chosen item.
pub const STROKE_MARK: u32 = 3;
/// Carets and marks.
pub const RADIUS_MARK: u32 = 1;

/// The one weight of the bundled fonts.
pub const WEIGHT: f32 = 400.0;

/// A text style: a size and a tone, at `WEIGHT`. All text is one of these.
/// A state, such as disabled or danger, may replace the color.
#[derive(Clone, Copy)]
pub struct Type {
    pub size: u32,
    muted: bool,
}

/// Names, labels and typed text.
pub const BODY: Type = Type {
    size: 13,
    muted: false,
};
/// Placeholders, readouts and empty notes.
pub const BODY_MUTED: Type = Type {
    size: 13,
    muted: true,
};
/// The time on the bar.
pub const CAPTION: Type = Type {
    size: 12,
    muted: false,
};
/// The second line of a row, and the date.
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

/// Bar height in logical pixels.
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
/// A faint tint of the accent, so grays belong to it.
const TINT: f64 = 0.006;

/// Colors as opaque 0xAARRGGBB.
#[derive(Clone, Copy)]
#[allow(dead_code)] // Some tokens wait for their first component.
pub struct Theme {
    pub bg: u32,
    pub surface: u32,
    /// Behind a panel's header, lighter than `surface`.
    pub header: u32,
    pub hover: u32,
    pub pressed: u32,
    /// Quiet fill for the focused app.
    pub selected: u32,
    pub selected_hover: u32,
    pub selected_pressed: u32,
    pub text: u32,
    pub muted: u32,
    /// Fill for active controls.
    pub accent: u32,
    pub accent_hover: u32,
    pub accent_pressed: u32,
    /// Text and icons on top of `accent`.
    pub on_accent: u32,
    /// Accent-colored text and thin lines on `bg`.
    pub accent_text: u32,
    pub danger: u32,
    pub border: u32,
    /// Lines between groups, a little stronger than a panel's edge.
    pub divider: u32,
    /// Behind selected text.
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
            header: gray(0.11),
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
            header: gray(1.0),
            hover: gray(0.91),
            pressed: gray(0.86),
            selected: gray(0.99),
            selected_hover: gray(0.935),
            selected_pressed: gray(0.885),
            text: gray(0.15),
            muted: gray(0.42),
            accent: lch(lightness, chroma, hue),
            accent_hover: lch(lightness + HOVER_LIGHTEN, chroma, hue),
            accent_pressed: lch(lightness - PRESS_DARKEN, chroma, hue),
            on_accent: gray(0.12),
            accent_text: lch(0.45, 0.20, hue),
            danger: lch(0.48, 0.38, 28.0),
            border: gray(0.87),
            divider: gray(0.82),
            selection: lch(0.87, 0.10, hue),
            row: gray(0.925),
            row_hover: gray(0.90),
            row_pressed: gray(0.84),
        }
    }
}
