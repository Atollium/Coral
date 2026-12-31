//! Volume: scroll the speaker to change the output, click it for every app.

pub mod mixer;

use std::time::Instant;

use smithay_client_toolkit::reexports::client::QueueHandle;

use self::mixer::Change;
use crate::{
    app::Coral,
    popup::{Kind, Tool},
    services::volume::{Control, Level, Sound, Target},
    ui::{
        button,
        button::Button,
        icon::Icon,
        layout::icon,
        theme,
    },
};

const STEP: u32 = 5;

pub struct Volume {
    control: Control,
    /// Without an output the button is hidden.
    pub sound: Sound,
    /// Scrolling that does not add up to a step yet.
    scrolled: f64,
}

impl Volume {
    pub fn new(control: Control) -> Self {
        Self {
            control,
            sound: Sound::default(),
            scrolled: 0.0,
        }
    }
}

fn symbol(output: Level) -> Icon {
    match output.percent() {
        _ if output.muted => Icon::VolumeMuted,
        0 => Icon::VolumeNone,
        1..=49 => Icon::VolumeLow,
        _ => Icon::VolumeHigh,
    }
}

pub fn text(output: Level) -> String {
    wording(output.percent(), output.muted)
}

fn wording(percent: u32, muted: bool) -> String {
    if muted {
        "Muted".into()
    } else {
        format!("Volume: {percent}%")
    }
}

/// Everything `text` can turn into while its tooltip is open.
pub fn texts() -> impl Iterator<Item = String> {
    let levels = (0..=100).map(|percent| wording(percent, false));
    levels.chain([wording(0, true)])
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
        let output = self.volume.as_ref().and_then(|v| v.sound.output);
        let mic_muted = self
            .volume
            .as_ref()
            .and_then(|v| v.sound.input)
            .is_some_and(|input| input.muted);
        let slot = &mut self.bars[index].volume;
        match output {
            Some(output) => {
                let y = (theme::BAR_HEIGHT - button::TILE) / 2;
                let button = slot.get_or_insert_with(|| Button::tile(0, y, icon(symbol(output))));
                button.content = icon(symbol(output));
                button.danger.set(output.muted, Instant::now());
                button.badge = Some(Icon::MicrophoneMuted);
                button.badged.set(mic_muted, Instant::now());
            }
            None => *slot = None,
        }
    }

    /// The server reports a new state.
    pub fn volume_changed(&mut self, qh: &QueueHandle<Self>, sound: Sound) {
        let Some(volume) = &mut self.volume else {
            return;
        };
        if volume.sound == sound {
            return;
        }
        // The bar also marks a muted microphone.
        let muted = |sound: &Sound| sound.input.is_some_and(|input| input.muted);
        let bar_changed =
            volume.sound.output != sound.output || muted(&volume.sound) != muted(&sound);
        volume.sound = sound;
        if bar_changed {
            self.show_output(qh);
        }
        self.refresh_volume_popup(qh);
    }

    /// The bar's button follows the output.
    fn show_output(&mut self, qh: &QueueHandle<Self>) {
        for index in 0..self.bars.len() {
            self.show_volume(index);
            // The taskbar gives way when the button appears.
            self.update_taskbar(index);
            self.draw(qh, index);
        }
    }

    /// Brings an open tooltip or mixer up to date.
    fn refresh_volume_popup(&mut self, qh: &QueueHandle<Self>) {
        let (Some(volume), Some(open)) = (&self.volume, &mut self.popup) else {
            return;
        };
        let tip = open.kind == Kind::Tooltip(Tool::Volume);
        if !tip && open.kind != Kind::Mixer {
            return;
        }
        let Some(output) = volume.sound.output else {
            self.close_popup(qh);
            return;
        };
        if let Some(mixer) = &mut open.mixer {
            mixer.sync(&volume.sound);
        } else {
            open.content.set_text(&text(output), &mut self.assets);
        }
        self.draw_popup(qh);
    }

    /// Does what the mixer asked, showing it before the server confirms.
    pub fn apply_volume(&mut self, qh: &QueueHandle<Self>, change: Change) {
        let Some(volume) = &mut self.volume else {
            return;
        };
        let mut sound = volume.sound.clone();
        let target = match change {
            Change::Volume(target, _) | Change::Mute(target, _) | Change::Default(target, _) => {
                target
            }
        };
        if let Change::Default(_, name) = change {
            let devices = if target == Target::Input {
                &mut sound.inputs
            } else {
                &mut sound.outputs
            };
            for device in devices {
                device.current = device.name == name;
            }
            volume.control.set_default(target, name);
            self.volume_changed(qh, sound);
            return;
        }
        let level = match target {
            Target::Output => sound.output.as_mut(),
            Target::Input => sound.input.as_mut(),
            Target::App(stream) => sound
                .apps
                .iter_mut()
                .find(|a| a.stream == stream)
                .map(|a| &mut a.level),
        };
        let Some(level) = level else {
            return;
        };
        match change {
            Change::Volume(_, new) => {
                if level.muted && !new.muted {
                    // Changing the level also unmutes, fading in to it.
                    volume.control.set_muted(target, false, new);
                } else if level.percent() != new.percent() {
                    volume.control.set_volume(target, *level, new);
                }
                *level = new;
            }
            Change::Mute(_, mute) => {
                volume.control.set_muted(target, mute, *level);
                level.muted = mute;
            }
            Change::Default(..) => {}
        }
        self.volume_changed(qh, sound);
    }

    pub fn toggle_mute(&mut self, qh: &QueueHandle<Self>) {
        if let Some(output) = self.volume.as_ref().and_then(|v| v.sound.output) {
            self.apply_volume(qh, Change::Mute(Target::Output, !output.muted));
        }
    }

    /// Whole steps from scrolling `notches`, positive downward.
    pub fn volume_steps(&mut self, notches: f64) -> i32 {
        let Some(volume) = &mut self.volume else {
            return 0;
        };
        volume.scrolled -= notches;
        let steps = volume.scrolled.trunc();
        volume.scrolled -= steps;
        steps as i32
    }

    pub fn scroll_volume(&mut self, qh: &QueueHandle<Self>, notches: f64) {
        let steps = self.volume_steps(notches);
        let Some(old) = self.volume.as_ref().and_then(|v| v.sound.output) else {
            return;
        };
        if steps == 0 {
            return;
        }
        let mut new = old.at(stepped(old.percent(), steps));
        new.muted = false;
        self.apply_volume(qh, Change::Volume(Target::Output, new));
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
