use std::time::{Duration, Instant};

use smithay_client_toolkit::{reexports::client::QueueHandle, shell::wlr_layer::Anchor};

use crate::{
    app::Coral,
    popup::{Action, Kind, Tool},
    services::battery::{Battery, Charge, Reading, HISTORY_HOURS},
    ui::{
        button::Button,
        graph,
        icon::Icon,
        layout::{icon, parted},
        popup::Popup,
        sheet::Sheet,
        theme,
    },
};

const LOW_PERCENT: u8 = 20;
const MEDIUM_PERCENT: u8 = 60;
const SECONDS_PER_MINUTE: u64 = 60;
const MINUTES_PER_HOUR: u64 = 60;
const FULL_CHARGE: u64 = 100;
const QUIET_TENTHS: u64 = 100;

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

fn status(charge: Charge) -> (&'static str, Option<(&'static str, Duration)>) {
    match charge {
        Charge::Charging(left) => ("Charging", left.map(|left| ("Time to full", left))),
        Charge::Discharging(left) => ("On battery", left.map(|left| ("Time left", left))),
        Charge::Full => ("Fully charged", None),
        Charge::Idle => ("Not charging", None),
    }
}

fn facts(battery: &Battery) -> Vec<(&'static str, String)> {
    let (state, left) = status(battery.reading.charge);
    let details = &battery.details;
    let mut facts = vec![("Status", state.to_string())];
    facts.extend(left.map(|(name, left)| (name, span(left))));
    let energy = details.energy;
    facts.extend(energy.map(|(now, full)| ("Energy", format!("{now:.1} of {full:.1} Wh"))));
    facts.extend(
        details
            .health
            .map(|health| ("Health", format!("{health}%"))),
    );
    facts.extend(
        details
            .cycles
            .map(|cycles| ("Charge cycles", cycles.to_string())),
    );
    facts
}

fn trace(values: &[u64], least_ceiling: u64) -> graph::Trace {
    let peak = values.iter().copied().max().unwrap_or(0);
    let now = Instant::now();
    graph::Trace {
        values: values.to_vec(),
        ceiling: peak.max(least_ceiling),
        taken: now.checked_sub(graph::PERIOD).unwrap_or(now),
    }
}

impl Coral {
    pub fn show_battery(&mut self, index: usize) {
        let reading = self.battery.as_ref().map(|battery| battery.reading);
        let slot = &mut self.bars[index].battery;
        let Some(reading) = reading else {
            *slot = None;
            return;
        };
        let symbol = symbol(reading);
        let button = slot.get_or_insert_with(|| Button::tray(0, icon(symbol)));
        button.content = icon(symbol);
        button.danger.set(low(reading), Instant::now());
    }

    pub fn battery_changed(&mut self, qh: &QueueHandle<Self>, battery: Option<Battery>) {
        if self.battery == battery {
            return;
        }
        self.battery = battery;
        for index in 0..self.bars.len() {
            self.show_battery(index);
            self.update_taskbar(index);
            self.draw(qh, index);
        }
        let tip = self.battery_tip().map(|tip| parted(&tip));
        self.retitle_tip(qh, Tool::Battery, tip);
        self.refresh_battery_panel(qh);
    }

    fn refresh_battery_panel(&mut self, qh: &QueueHandle<Self>) {
        let open = self.popup.as_ref();
        if open.is_none_or(|open| open.kind != Kind::Battery) {
            return;
        }
        match self.battery_panel() {
            Some((content, actions)) => self.replace_panel(qh, content, actions, 0.0),
            None => self.close_popup(qh),
        }
    }

    pub fn battery_panel(&mut self) -> Option<(Popup, Vec<Action>)> {
        let battery = self.battery.as_ref()?;
        let text = &mut self.assets.text;
        let mut sheet = Sheet::<Action>::new();
        sheet.title("Battery");
        for (name, value) in facts(battery) {
            sheet.pair(text, name, &value, theme::CONTROL_S);
        }
        let details = &battery.details;
        sheet.section(&format!("Last {HISTORY_HOURS} hours"));
        let percent = format!("{}%", battery.reading.percent);
        sheet.live("Charge", Some(percent), theme::CONTROL_S);
        let charge = trace(&details.charge_history, FULL_CHARGE);
        sheet.graph("Charge", charge, theme::CONTROL_S);
        if let Some(watts) = details.watts {
            sheet.live("Power", Some(format!("{watts:.1} W")), theme::CONTROL_S);
            let power = trace(&details.power_history, QUIET_TENTHS);
            sheet.graph("Power", power, theme::CONTROL_S);
        }
        Some(sheet.finish(self.edge == Anchor::TOP))
    }

    pub fn battery_tip(&self) -> Option<String> {
        let reading = self.battery.as_ref()?.reading;
        let mut tip = format!("Battery\n{}%", reading.percent);
        if let Some(state) = state(reading.charge) {
            tip.push('\n');
            tip.push_str(&state);
        }
        Some(tip)
    }
}
