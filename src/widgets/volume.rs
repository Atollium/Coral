//! Output volume: scroll to change it, click to mute.

use smithay_client_toolkit::reexports::client::QueueHandle;

use crate::{
    app::Coral,
    popup::{Kind, Tool},
    services::volume::{Control, Output},
    ui::{
        button,
        button::Button,
        icon::Icon,
        layout::{icon, label},
        theme,
    },
};

const STEP: u32 = 5;

pub struct Volume {
    control: Control,
    /// None without a sound server or an output, which hides the button.
    pub output: Option<Output>,
    /// Scrolling that does not add up to a step yet.
    scrolled: f64,
}

impl Volume {
    pub fn new(control: Control) -> Self {
        Self {
            control,
            output: None,
            scrolled: 0.0,
        }
    }
}

fn symbol(output: Output) -> Icon {
    match output.percent() {
        _ if output.muted => Icon::VolumeMuted,
        0 => Icon::VolumeNone,
        1..=49 => Icon::VolumeLow,
        _ => Icon::VolumeHigh,
    }
}

pub fn text(output: Output) -> String {
    let muted = if output.muted { ", muted" } else { "" };
    format!("Volume {}%{muted}", output.percent())
}

/// The volume after `steps`, up being positive. Scrolling never amplifies past
/// 100%, and never lowers a volume that is already past it.
fn stepped(percent: u32, steps: i32) -> u32 {
    let change = steps.unsigned_abs() * STEP;
    if steps > 0 {
        (percent + change).min(percent.max(100))
    } else {
        percent.saturating_sub(change)
    }
}

impl Coral {
    /// Adds, updates or removes each bar's button to match the output.
    pub fn show_volume(&mut self, index: usize) {
        let output = self.volume.as_ref().and_then(|v| v.output);
        let slot = &mut self.bars[index].volume;
        match output {
            Some(output) => {
                let y = (theme::BAR_HEIGHT - button::TILE) / 2;
                let button = slot.get_or_insert_with(|| Button::tile(0, y, icon(symbol(output))));
                button.content = icon(symbol(output));
            }
            None => *slot = None,
        }
    }

    /// The server reports a new state.
    pub fn volume_changed(&mut self, qh: &QueueHandle<Self>, output: Option<Output>) {
        let Some(volume) = &mut self.volume else {
            return;
        };
        if volume.output == output {
            return;
        }
        volume.output = output;
        for index in 0..self.bars.len() {
            self.show_volume(index);
            // The taskbar gives way when the button appears.
            self.update_taskbar(index);
            self.draw(qh, index);
        }
        self.refresh_volume_tip(qh, output);
    }

    fn refresh_volume_tip(&mut self, qh: &QueueHandle<Self>, output: Option<Output>) {
        let Some(open) = self
            .popup
            .as_mut()
            .filter(|p| p.kind == Kind::Tooltip(Tool::Volume))
        else {
            return;
        };
        let Some(output) = output else {
            self.close_popup(qh);
            return;
        };
        if let Some(item) = open.content.items.first_mut() {
            item.content = label(&text(output));
        }
        self.draw_popup(qh);
    }

    pub fn toggle_mute(&mut self, qh: &QueueHandle<Self>) {
        let Some(volume) = &self.volume else {
            return;
        };
        let Some(mut output) = volume.output else {
            return;
        };
        output.muted = !output.muted;
        volume.control.set_muted(output.muted);
        // Shown at once; the server's event confirms it.
        self.volume_changed(qh, Some(output));
    }

    /// `amount` is in wheel notches, positive downward.
    pub fn scroll_volume(&mut self, qh: &QueueHandle<Self>, amount: f64) {
        let Some(volume) = &mut self.volume else {
            return;
        };
        let Some(old) = volume.output else {
            return;
        };
        volume.scrolled -= amount;
        let steps = volume.scrolled.trunc() as i32;
        if steps == 0 {
            return;
        }
        volume.scrolled -= f64::from(steps);
        let mut new = old.at(stepped(old.percent(), steps));
        // Turning it up also unmutes.
        if steps > 0 && old.muted {
            new.muted = false;
            volume.control.set_muted(false);
        }
        if new.percent() != old.percent() {
            volume.control.set_volume(new);
        }
        self.volume_changed(qh, Some(new));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_stay_in_range() {
        assert_eq!(stepped(98, 1), 100);
        assert_eq!(stepped(120, 1), 120);
        assert_eq!(stepped(120, -1), 115);
        assert_eq!(stepped(3, -1), 0);
    }
}
