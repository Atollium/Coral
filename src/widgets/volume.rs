pub mod mixer;

use std::time::{Duration, Instant};

use smithay_client_toolkit::reexports::client::QueueHandle;

use self::mixer::Change;
use super::osd;
use crate::{
    app::Coral,
    popup::{Kind, Tool},
    services::volume::{Control, Level, Sound, Target, FULL_PERCENT},
    ui::{
        button::Button,
        icon::Icon,
        layout::{icon, parted},
    },
};

const STEP: u32 = 5;
const QUIET_LIMIT: u32 = 49;
const SCROLL_QUIET: Duration = Duration::from_secs(1);

pub struct Volume {
    control: Control,
    pub sound: Sound,
    scrolled: f64,
    scrolled_at: Option<Instant>,
}

impl Volume {
    pub fn new(control: Control) -> Self {
        Self {
            control,
            sound: Sound::default(),
            scrolled: 0.0,
            scrolled_at: None,
        }
    }
}

fn symbol(output: Level) -> Icon {
    match output.percent() {
        _ if output.muted => Icon::VolumeMuted,
        0 => Icon::VolumeNone,
        1..=QUIET_LIMIT => Icon::VolumeLow,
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
        format!("Volume\n{percent}%")
    }
}

pub fn texts() -> impl Iterator<Item = String> {
    let levels = (0..=FULL_PERCENT).map(|percent| wording(percent, false));
    levels.chain([wording(0, true)])
}

fn stepped(percent: u32, steps: i32) -> u32 {
    let change = steps.unsigned_abs() * STEP;
    if steps > 0 {
        (percent + change).min(percent.max(FULL_PERCENT))
    } else {
        percent.saturating_sub(change)
    }
}

fn send_volume(control: &Control, target: Target, old: Level, new: Level) {
    if old.muted && !new.muted {
        control.set_muted(target, false, new);
    } else if old.percent() != new.percent() {
        control.set_volume(target, new);
    }
}

impl Coral {
    pub fn show_volume(&mut self, index: usize) {
        let output = self.volume.as_ref().and_then(|volume| volume.sound.output);
        let microphone_muted = self
            .volume
            .as_ref()
            .and_then(|volume| volume.sound.input)
            .is_some_and(|input| input.muted);
        let slot = &mut self.bars[index].volume;
        match output {
            Some(output) => {
                let button = slot.get_or_insert_with(|| Button::tray(0, icon(symbol(output))));
                button.content = icon(symbol(output));
                button.danger.set(output.muted, Instant::now());
                button.badge = Some(Icon::MicrophoneMuted);
                button.badged.set(microphone_muted, Instant::now());
            }
            None => *slot = None,
        }
    }

    pub fn volume_changed(&mut self, qh: &QueueHandle<Self>, sound: Sound) {
        let Some(volume) = &mut self.volume else {
            return;
        };
        if volume.sound == sound {
            return;
        }
        let notice = osd::sound_notice(&volume.sound, &sound, symbol);
        let muted = |sound: &Sound| sound.input.is_some_and(|input| input.muted);
        let bar_changed =
            volume.sound.output != sound.output || muted(&volume.sound) != muted(&sound);
        volume.sound = sound;
        let scrolling = volume
            .scrolled_at
            .is_some_and(|at| at.elapsed() < SCROLL_QUIET);
        if bar_changed {
            self.show_output(qh);
        }
        self.refresh_volume_popup(qh);
        if let Some(notice) = notice.filter(|_| !scrolling && !self.showing_volume()) {
            self.show_osd(qh, notice);
        }
    }

    fn show_output(&mut self, qh: &QueueHandle<Self>) {
        for index in 0..self.bars.len() {
            self.show_volume(index);
            self.update_taskbar(index);
            self.draw(qh, index);
        }
    }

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
            open.content
                .set_content(parted(&text(output)), &mut self.assets);
        }
        self.draw_popup(qh);
    }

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
                .find(|app| app.stream == stream)
                .map(|app| &mut app.level),
        };
        let Some(level) = level else {
            return;
        };
        match change {
            Change::Volume(_, new) => {
                send_volume(&volume.control, target, *level, new);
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
        if let Some(output) = self.volume.as_ref().and_then(|volume| volume.sound.output) {
            self.apply_volume(qh, Change::Mute(Target::Output, !output.muted));
        }
    }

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
        let Some(old) = self.volume.as_ref().and_then(|volume| volume.sound.output) else {
            return;
        };
        if steps == 0 {
            return;
        }
        let mut new = old.at(stepped(old.percent(), steps));
        new.muted = false;
        if let Some(volume) = &mut self.volume {
            volume.scrolled_at = Some(Instant::now());
        }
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
