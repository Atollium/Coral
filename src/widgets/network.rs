use std::time::Instant;

use smithay_client_toolkit::reexports::client::QueueHandle;

use crate::{
    app::Coral,
    popup::{Kind, Tool},
    services::network::{Internet, Network},
    ui::{button, button::Button, icon::Icon, layout::icon, theme},
};

const STRONG_SIGNAL: u8 = 67;
const FAIR_SIGNAL: u8 = 34;

fn symbol(network: &Network) -> Option<Icon> {
    Some(match network {
        Network::Unavailable => return None,
        Network::Offline => Icon::WifiOff,
        Network::Connecting => Icon::WifiNone,
        Network::Connected { signal: None, .. } => Icon::Wired,
        Network::Connected {
            signal: Some(signal),
            ..
        } => match *signal {
            STRONG_SIGNAL.. => Icon::WifiHigh,
            FAIR_SIGNAL.. => Icon::WifiMedium,
            _ => Icon::WifiLow,
        },
    })
}

pub fn text(network: &Network) -> String {
    match network {
        Network::Unavailable => String::new(),
        Network::Offline => "Not connected".into(),
        Network::Connecting => "Connecting…".into(),
        Network::Connected { name, internet, .. } => match internet {
            Internet::Reachable => name.clone(),
            Internet::SignInNeeded => format!("{name}, sign-in needed"),
            Internet::Unreachable => format!("{name}, no internet"),
        },
    }
}

fn troubled(network: &Network) -> bool {
    matches!(
        network,
        Network::Connected {
            internet: Internet::SignInNeeded | Internet::Unreachable,
            ..
        }
    )
}

impl Coral {
    pub fn show_network(&mut self, index: usize) {
        let slot = &mut self.bars[index].network;
        let Some(symbol) = symbol(&self.network) else {
            *slot = None;
            return;
        };
        let y = (theme::BAR_HEIGHT - button::TILE) / 2;
        let button = slot.get_or_insert_with(|| Button::tile(0, y, icon(symbol)));
        button.content = icon(symbol);
        button.danger.set(troubled(&self.network), Instant::now());
    }

    pub fn network_changed(&mut self, qh: &QueueHandle<Self>, network: Network) {
        let renamed = text(&self.network) != text(&network);
        self.network = network;
        for index in 0..self.bars.len() {
            self.show_network(index);
            self.update_taskbar(index);
            self.draw(qh, index);
        }
        if renamed {
            self.refresh_network_tip(qh);
        }
    }

    fn refresh_network_tip(&mut self, qh: &QueueHandle<Self>) {
        let tip = Kind::Tooltip(Tool::Network);
        let Some(parent) = self
            .popup
            .as_ref()
            .filter(|open| open.kind == tip)
            .map(|open| open.parent.clone())
        else {
            return;
        };
        match self.bar_index(&parent) {
            Some(index) if self.network != Network::Unavailable => {
                self.open_popup(qh, index, tip, None)
            }
            _ => self.close_popup(qh),
        }
    }
}
