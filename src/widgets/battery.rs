use std::time::{Duration, Instant};

use smithay_client_toolkit::reexports::client::QueueHandle;

use crate::{
    app::Coral,
    popup::Tool,
    services::battery::{Charge, Reading},
    ui::{
        button::Button,
        icon::Icon,
        layout::{icon, parted},
    },
};

const LOW_PERCENT: u8 = 20;
const MEDIUM_PERCENT: u8 = 60;
const SECONDS_PER_MINUTE: u64 = 60;
const MINUTES_PER_HOUR: u64 = 60;

fn low(reading: Reading) -> bool {
    reading.percent <= LOW_PERCENT
}

fn symbol(reading: Reading) -> Icon {
    if matches!(reading.charge, Charge::Charging(_)) {
        Icon::BatteryCharging
    } else if low(reading) {
        Icon::BatteryLow
    } else if reading.percent <= MEDIUM_PERCENT {
        Icon::BatteryMedium
    } else {
        Icon::BatteryHigh
    }
}

fn span(length: Duration) -> String {
    let minutes = length.as_secs() / SECONDS_PER_MINUTE;
    let hours = minutes / MINUTES_PER_HOUR;
    let rest = minutes % MINUTES_PER_HOUR;
    if hours > 0 {
        format!("{hours} h {rest} min")
    } else {
        format!("{rest} min")
    }
}

fn state(charge: Charge) -> Option<String> {
    match charge {
        Charge::Charging(Some(left)) => Some(format!("{} to full", span(left))),
        Charge::Charging(None) => Some("Charging".into()),
        Charge::Discharging(left) => left.map(|left| format!("{} left", span(left))),
        Charge::Full => Some("Fully charged".into()),
        Charge::Idle => Some("Not charging".into()),
    }
}

fn status(symbol: Icon) -> Button {
    let mut button = Button::tray(0, icon(symbol));
    button.state.disabled = true;
    button.state.readable = true;
    button
}

impl Coral {
    pub fn show_battery(&mut self, index: usize) {
        let reading = self.battery;
        let slot = &mut self.bars[index].battery;
        let Some(reading) = reading else {
            *slot = None;
            return;
        };
        let symbol = symbol(reading);
        let button = slot.get_or_insert_with(|| status(symbol));
        button.content = icon(symbol);
        button.danger.set(low(reading), Instant::now());
    }

    pub fn battery_changed(&mut self, qh: &QueueHandle<Self>, reading: Option<Reading>) {
        if self.battery == reading {
            return;
        }
        self.battery = reading;
        for index in 0..self.bars.len() {
            self.show_battery(index);
            self.update_taskbar(index);
            self.draw(qh, index);
        }
        let tip = self.battery_tip().map(|tip| parted(&tip));
        self.retitle_tip(qh, Tool::Battery, tip);
    }

    pub fn battery_tip(&self) -> Option<String> {
        let reading = self.battery?;
        let mut tip = format!("Battery\n{}%", reading.percent);
        if let Some(state) = state(reading.charge) {
            tip.push('\n');
            tip.push_str(&state);
        }
        Some(tip)
    }
}
