mod app;
mod bar;
mod config;
mod control;
mod ime;
mod ipc;
mod keyboard;
mod overlay;
mod popup;
mod services;
mod ui;
mod widgets;

use smithay_client_toolkit::{
    compositor::CompositorState,
    output::OutputState,
    reexports::{
        calloop::{
            channel,
            timer::{TimeoutAction, Timer},
            EventLoop,
        },
        calloop_wayland_source::WaylandSource,
        client::{globals::registry_queue_init, Connection},
    },
    registry::RegistryState,
    seat::{pointer::CursorIcon, SeatState},
    shell::{
        wlr_layer::{Anchor, LayerShell},
        xdg::XdgShell,
    },
    shm::{slot::SlotPool, Shm},
    subcompositor::SubcompositorState,
};

use app::Coral;
use config::{Appearance, Config, Hours, Position};
use ui::theme;
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| {
        [
            "taskbar",
            "launcher",
            "notifications",
            "calendar",
            "clipboard",
            "timer",
            "stopwatch",
        ]
        .contains(&a.as_str())
    }) {
        let line = args.join(" ");
        if ipc::parse(&line).is_none() {
            return Err(
                "usage: coral launcher | coral notifications | coral calendar | coral clipboard | coral timer <length, like 10m or 1h30m> | coral timer toggle | coral timer reset | coral stopwatch toggle | coral stopwatch reset | coral taskbar focus | coral taskbar activate <number>"
                    .into(),
            );
        }
        return Ok(ipc::send(&line)?);
    }
    let has_flag = |flag: &str| args.iter().any(|arg| arg == flag);
    let config = Config::load();
    if config.reduced_motion || has_flag("--reduced-motion") {
        ui::motion::reduce();
    }
    if config.clock == Hours::Twelve {
        widgets::clock::use_twelve_hours();
    }
    let theme = if config.theme == Appearance::Light || has_flag("--light") {
        theme::Theme::light(config.accent)
    } else {
        theme::Theme::dark(config.accent)
    };
    let edge = if config.bar == Position::Top || has_flag("--top") {
        Anchor::TOP
    } else {
        Anchor::BOTTOM
    };

    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init(&connection)?;
    let qh = queue.handle();
    let mut event_loop = EventLoop::<Coral>::try_new()?;
    let handle = event_loop.handle();

    let shm = Shm::bind(&globals, &qh)?;
    let compositor = CompositorState::bind(&globals, &qh)?;
    let subcompositor =
        SubcompositorState::bind(compositor.wl_compositor().clone(), &globals, &qh)?;
    let pool = SlotPool::new(4096, &shm)?;
    let (decoded, pictures) = channel::channel();
    let mut coral = Coral {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        compositor,
        subcompositor,
        layer_shell: LayerShell::bind(&globals, &qh)?,
        xdg: XdgShell::bind(&globals, &qh)?,
        shm,
        pool,
        edge,
        theme,
        seats: SeatState::new(&globals, &qh),
        pointer: None,
        cursor: CursorIcon::Default,
        seat: None,
        keyboard_device: None,
        clipboard: services::clipboard::Clipboard::bind(&globals, &qh),
        history: services::history::History::bind(&globals, &qh, decoded),
        clipboard_view: widgets::clipboard::Panel::default(),
        calendar: widgets::clock::calendar::Calendar::default(),
        timing: widgets::clock::timer::Timing::default(),
        keyboard: keyboard::Keyboard::default(),
        control: control::Control::default(),
        order: services::order::Order::load(),
        captures: services::capture::Captures::bind(&globals, &qh),
        catalog: services::apps::Catalog::default(),
        handle: handle.clone(),
        qh: qh.clone(),
        popup: None,
        closing_popup: None,
        overlay: None,
        closing_overlay: None,
        ime: ime::Ime::bind(&globals, &qh),
        windows: services::windows::Windows::default(),
        can_minimize: false,
        time: Default::default(),
        battery: None,
        volume: None,
        network: None,
        bluetooth: None,
        notifications: None,
        toast: None,
        osds: Vec::new(),
        activation: smithay_client_toolkit::activation::ActivationState::bind(&globals, &qh).ok(),
        assets: ui::Assets::default(),
        bars: Vec::new(),
    };

    widgets::clock::show(&mut coral.time);

    let windows = globals.bind::<ZwlrForeignToplevelManagerV1, _, _>(&qh, 1..=3, ());
    let niri = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.eq_ignore_ascii_case("niri"));
    coral.can_minimize = windows.is_ok() && !niri;

    if let Err(error) = ipc::listen(&handle) {
        eprintln!("coral: commands are off: {error}");
    }
    let clock = Timer::from_duration(widgets::clock::until_next_minute());
    let clock_qh = qh.clone();
    handle.insert_source(clock, move |_, _, coral| {
        coral.tick_clock(&clock_qh);
        TimeoutAction::ToDuration(widgets::clock::until_next_minute())
    })?;
    let (updates, volume) = channel::channel();
    coral.volume = Some(widgets::volume::Volume::new(services::volume::start(
        updates,
    )));
    let volume_qh = qh.clone();
    handle.insert_source(volume, move |event, _, coral| {
        if let channel::Event::Msg(sound) = event {
            coral.volume_changed(&volume_qh, sound);
        }
    })?;
    let (updates, network) = channel::channel();
    coral.network = Some(widgets::network::Widget::new(services::network::start(
        updates,
    )));
    let network_qh = qh.clone();
    handle.insert_source(network, move |event, _, coral| {
        if let channel::Event::Msg(network) = event {
            coral.network_changed(&network_qh, network);
        }
    })?;
    let (updates, bluetooth) = channel::channel();
    coral.bluetooth = Some(widgets::bluetooth::Widget::new(services::bluetooth::start(
        updates,
    )));
    let bluetooth_qh = qh.clone();
    handle.insert_source(bluetooth, move |event, _, coral| {
        if let channel::Event::Msg(bluetooth) = event {
            coral.bluetooth_changed(&bluetooth_qh, bluetooth);
        }
    })?;
    let (updates, notifications) = channel::channel();
    services::notifications::start(updates);
    let notifications_qh = qh.clone();
    handle.insert_source(notifications, move |event, _, coral| {
        if let channel::Event::Msg(event) = event {
            coral.notified(&notifications_qh, event);
        }
    })?;
    let (updates, battery) = channel::channel();
    services::battery::start(updates);
    let battery_qh = qh.clone();
    handle.insert_source(battery, move |event, _, coral| {
        if let channel::Event::Msg(battery) = event {
            coral.battery_changed(&battery_qh, battery);
        }
    })?;
    let (updates, backlight) = channel::channel();
    services::backlight::start(updates);
    let backlight_qh = qh.clone();
    handle.insert_source(backlight, move |event, _, coral| {
        if let channel::Event::Msg(change) = event {
            coral.show_osd(&backlight_qh, widgets::osd::brightness_notice(change));
        }
    })?;
    handle.insert_source(pictures, |event, _, coral| {
        if let channel::Event::Msg((id, picture)) = event {
            coral.picture_decoded(id, picture);
        }
    })?;
    WaylandSource::new(connection, queue).insert(handle)?;

    loop {
        event_loop.dispatch(None, &mut coral)?;
    }
}
