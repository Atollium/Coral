//! The design system. Widgets get every color and size from here.

pub mod button;
mod color;
pub mod icon;
pub mod theme;

/// A 0xAARRGGBB color for tiny-skia. Red and blue are swapped because
/// tiny-skia writes RGBA and the Wayland buffer is BGRA.
fn skia(color: u32) -> resvg::tiny_skia::Color {
    let [b, g, r, a] = color.to_le_bytes();
    resvg::tiny_skia::Color::from_rgba8(b, g, r, a)
}
