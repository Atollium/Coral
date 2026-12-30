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
pub const TEXT: u32 = 13;
pub const CAPTION: u32 = 12;

/// Bar height in logical pixels.
pub const BAR_HEIGHT: u32 = 48;

/// Pink, close to #F26D8E.
const ACCENT_HUE: f64 = 11.0;
/// A faint tint of the accent, so grays belong to it.
const TINT: f64 = 0.006;

/// Colors as opaque 0xAARRGGBB.
#[derive(Clone, Copy)]
#[allow(dead_code)] // Some tokens wait for their first component.
pub struct Theme {
    pub bg: u32,
    pub surface: u32,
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
    /// Behind selected text.
    pub selection: u32,
    pub row: u32,
    pub row_hover: u32,
    pub row_pressed: u32,
}

impl Theme {
    pub fn dark() -> Self {
        let gray = |l| lch(l, TINT, ACCENT_HUE);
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
            accent: lch(0.63, 0.31, ACCENT_HUE),
            accent_hover: lch(0.69, 0.31, ACCENT_HUE),
            accent_pressed: lch(0.57, 0.31, ACCENT_HUE),
            on_accent: gray(0.12),
            accent_text: lch(0.63, 0.31, ACCENT_HUE),
            danger: lch(0.70, 0.34, 28.0),
            border: gray(0.18),
            selection: lch(0.42, 0.18, ACCENT_HUE),
            row: gray(0.14),
            row_hover: gray(0.17),
            row_pressed: gray(0.21),
        }
    }

    pub fn light() -> Self {
        let gray = |l| lch(l, TINT, ACCENT_HUE);
        Self {
            bg: gray(0.96),
            surface: gray(0.99),
            hover: gray(0.91),
            pressed: gray(0.86),
            selected: gray(0.99),
            selected_hover: gray(0.935),
            selected_pressed: gray(0.885),
            text: gray(0.15),
            muted: gray(0.42),
            accent: lch(0.63, 0.31, ACCENT_HUE),
            accent_hover: lch(0.69, 0.31, ACCENT_HUE),
            accent_pressed: lch(0.57, 0.31, ACCENT_HUE),
            on_accent: gray(0.12),
            accent_text: lch(0.45, 0.28, ACCENT_HUE),
            danger: lch(0.48, 0.38, 28.0),
            border: gray(0.87),
            selection: lch(0.85, 0.12, ACCENT_HUE),
            row: gray(0.925),
            row_hover: gray(0.90),
            row_pressed: gray(0.84),
        }
    }
}
