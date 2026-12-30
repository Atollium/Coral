//! Coral, a desktop shell by Atollium.

mod app;
mod bar;
mod keyboard;
mod popup;
mod services;
mod ui;
mod widgets;

use smithay_client_toolkit::{
    compositor::CompositorState,
    output::OutputState,
    reexports::client::{globals::registry_queue_init, Connection},
    registry::RegistryState,
    seat::SeatState,
    shell::{
        wlr_layer::{Anchor, LayerShell},
        xdg::XdgShell,
    },
    shm::{slot::SlotPool, Shm},
};

use app::Coral;
use ui::theme;
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let has_flag = |flag: &str| std::env::args().any(|arg| arg == flag);
    let theme = if has_flag("--light") {
        theme::Theme::light()
    } else {
        theme::Theme::dark()
    };
    let edge = if has_flag("--top") {
        Anchor::TOP
    } else {
        Anchor::BOTTOM
    };

    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init(&connection)?;
    let qh = queue.handle();

    let shm = Shm::bind(&globals, &qh)?;
    let pool = SlotPool::new(4096, &shm)?;
    let mut coral = Coral {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        compositor: CompositorState::bind(&globals, &qh)?,
        layer_shell: LayerShell::bind(&globals, &qh)?,
        xdg: XdgShell::bind(&globals, &qh)?,
        shm,
        pool,
        edge,
        theme,
        seats: SeatState::new(&globals, &qh),
        pointer: None,
        seat: None,
        keyboard_device: None,
        keyboard: keyboard::Keyboard::default(),
        press_serial: 0,
        popup: None,
        windows: services::windows::Windows::default(),
        assets: ui::Assets::default(),
        bars: Vec::new(),
    };

    // Without this protocol the taskbar stays empty.
    let _windows = globals.bind::<ZwlrForeignToplevelManagerV1, _, _>(&qh, 1..=3, ());

    // Sleeps until the compositor sends an event.
    loop {
        queue.blocking_dispatch(&mut coral)?;
    }
}
