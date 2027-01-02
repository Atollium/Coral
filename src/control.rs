use std::time::Duration;

use smithay_client_toolkit::{
    reexports::{
        calloop::{
            timer::{TimeoutAction, Timer},
            RegistrationToken,
        },
        client::{protocol::wl_surface, QueueHandle},
    },
    seat::pointer::{PointerEvent, PointerEventKind, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT},
    shell::{wlr_layer::KeyboardInteractivity, WaylandSurface},
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1 as Window;

use crate::{
    app::Coral,
    bar::Stop,
    ipc::Command,
    popup::{Action, Kind, Tool},
    services::{
        apps, launches,
        windows::{self, Click},
    },
    ui::{motion, popup::Key, sheet, state::Input},
    widgets::network::Page,
};

const LEAVE_DELAY: Duration = Duration::from_millis(200);
const KEEP_OPEN: usize = 2;

#[derive(Default)]
pub struct Control {
    open_timer: Option<RegistrationToken>,
    close_timer: Option<RegistrationToken>,
    tool: Option<Tool>,
    tip_timer: Option<RegistrationToken>,
    over: Option<String>,
    pressed: Option<(String, Option<Click<Window>>)>,
    middle: Option<String>,
    right: Option<Tool>,
    popup_button: u32,
    press_serial: u32,
    keys: Option<(wl_surface::WlSurface, usize)>,
    panel_keys: bool,
    last_bar: Option<wl_surface::WlSurface>,
}

impl Coral {
    pub fn bar_index(&self, surface: &wl_surface::WlSurface) -> Option<usize> {
        self.bars
            .iter()
            .position(|bar| bar.layer.wl_surface() == surface)
    }

    pub fn update_keyboard(&mut self, index: usize) {
        let surface = self.bars[index].layer.wl_surface();
        let popup = self
            .popup
            .as_ref()
            .is_some_and(|p| p.grabbed && &p.parent == surface);
        let keys = self.control.keys.as_ref().is_some_and(|k| &k.0 == surface);
        let mode = if popup {
            KeyboardInteractivity::OnDemand
        } else if keys {
            KeyboardInteractivity::Exclusive
        } else {
            KeyboardInteractivity::None
        };
        self.bars[index].layer.set_keyboard_interactivity(mode);
        self.bars[index].layer.commit();
    }

    fn after(
        &self,
        delay: Duration,
        qh: &QueueHandle<Self>,
        run: impl Fn(&mut Coral, &QueueHandle<Coral>) + 'static,
    ) -> Option<RegistrationToken> {
        let qh = qh.clone();
        self.handle
            .insert_source(Timer::from_duration(delay), move |_, _, coral| {
                run(coral, &qh);
                TimeoutAction::Drop
            })
            .ok()
    }

    fn cancel_open(&mut self) {
        if let Some(timer) = self.control.open_timer.take() {
            self.handle.remove(timer);
        }
    }

    fn cancel_close(&mut self) {
        if let Some(timer) = self.control.close_timer.take() {
            self.handle.remove(timer);
        }
    }

    fn previewing(&self) -> Option<&str> {
        match &self.popup.as_ref()?.kind {
            Kind::Previews(app) => Some(app),
            _ => None,
        }
    }

    pub fn close_unless_entered(&mut self, qh: &QueueHandle<Self>) {
        if self.control.over.is_none() && self.control.keys.is_none() {
            self.close_later(qh);
        }
    }

    fn close_later(&mut self, qh: &QueueHandle<Self>) {
        self.cancel_close();
        if self.previewing().is_some() {
            self.control.close_timer = self.after(LEAVE_DELAY, qh, |coral, qh| {
                coral.control.close_timer = None;
                if coral.previewing().is_some() {
                    coral.close_popup(qh);
                }
            });
        }
    }

    fn hover(&mut self, qh: &QueueHandle<Self>, index: usize, over: Option<String>) {
        if over == self.control.over {
            return;
        }
        self.control.over = over.clone();
        self.cancel_open();
        let Some(app) = over else {
            self.close_later(qh);
            return;
        };
        self.cancel_close();
        match self.previewing() {
            Some(shown) if shown != app => {
                self.open_popup(qh, index, Kind::Previews(app), None);
            }
            Some(_) => {}
            None if self.popup.is_none() && self.overlay.is_none() => {
                let bar = self.bars[index].layer.wl_surface().clone();
                self.control.open_timer =
                    self.after(motion::TOOLTIP_DELAY, qh, move |coral, qh| {
                        coral.control.open_timer = None;
                        let resting = coral.control.over.as_deref() == Some(&app);
                        if let Some(index) = coral.bar_index(&bar).filter(|_| resting) {
                            coral.open_popup(qh, index, Kind::Previews(app.clone()), None);
                        }
                    });
            }
            None => {}
        }
    }

    fn hover_tool(&mut self, qh: &QueueHandle<Self>, index: usize, tool: Option<Tool>) {
        if tool == self.control.tool {
            return;
        }
        self.control.tool = tool;
        self.cancel_tip();
        if self
            .popup
            .as_ref()
            .is_some_and(|p| matches!(p.kind, Kind::Tooltip(_)))
        {
            self.close_popup(qh);
        }
        let Some(tool) = tool else {
            return;
        };
        let bar = self.bars[index].layer.wl_surface().clone();
        self.control.tip_timer = self.after(motion::TOOLTIP_DELAY, qh, move |coral, qh| {
            coral.control.tip_timer = None;
            let free = coral.popup.is_none() && coral.overlay.is_none();
            if let Some(index) = coral.bar_index(&bar).filter(|_| free) {
                coral.open_popup(qh, index, Kind::Tooltip(tool), None);
            }
        });
    }

    fn show_volume_tip(&mut self, qh: &QueueHandle<Self>, index: usize) {
        self.cancel_tip();
        self.control.tool = Some(Tool::Volume);
        let tip = Kind::Tooltip(Tool::Volume);
        let shown = self.popup.as_ref().is_some_and(|p| p.kind == tip);
        let busy = self.overlay.is_some() || self.popup.as_ref().is_some_and(|p| p.mixer.is_some());
        if !shown && !busy {
            self.open_popup(qh, index, tip, None);
        }
    }

    fn cancel_tip(&mut self) {
        if let Some(timer) = self.control.tip_timer.take() {
            self.handle.remove(timer);
        }
    }

    pub fn set_targets(&self, index: usize, app: &str) {
        let bar = &self.bars[index];
        if let Some(area) = bar.taskbar.anchor(app) {
            for window in self.windows.of(app) {
                window.handle.set_rectangle(
                    bar.layer.wl_surface(),
                    area.x as i32,
                    area.y as i32,
                    area.width as i32,
                    area.height as i32,
                );
            }
        }
    }

    fn launch(&mut self, qh: &QueueHandle<Self>, index: usize, app: &str) {
        let start = |info: &apps::Info| {
            info.launch();
            info.opens_own_window()
        };
        let awaited = match self.bars[index].taskbar.info(app) {
            Some(info) => start(info),
            None => start(&apps::info(app)),
        };
        if awaited {
            self.expect_window(qh, app);
        }
    }

    pub fn expect_window(&mut self, qh: &QueueHandle<Self>, app: &str) {
        self.launches.start(app, self.windows.of(app).len());
        let later = qh.clone();
        let timer = Timer::from_duration(launches::LIMIT);
        let added = self.handle.insert_source(timer, move |_, _, coral| {
            coral.update_taskbars(&later);
            TimeoutAction::Drop
        });
        if let Err(error) = added {
            eprintln!("coral: could not time the start of {app}: {error}");
        }
        self.update_taskbars(qh);
    }

    fn activate(
        &mut self,
        qh: &QueueHandle<Self>,
        index: usize,
        app: &str,
        click: Option<Click<Window>>,
    ) {
        let count = self.windows.of(app).len();
        if count > 1 {
            if self.previewing() != Some(app) {
                self.open_popup(qh, index, Kind::Previews(app.into()), None);
            }
            return;
        }
        self.leave_keys(qh);
        self.close_popup(qh);
        if count == 0 {
            if !self.launches.pending(app) {
                self.launch(qh, index, app);
            }
        } else if let (Some(click), Some(seat)) =
            (click.or_else(|| self.windows.click(app)), &self.seat)
        {
            self.set_targets(index, app);
            windows::run(click, seat);
        }
    }

    pub fn pointer(&mut self, qh: &QueueHandle<Self>, event: &PointerEvent) {
        use PointerEventKind::{Enter, Leave, Motion, Press, Release};

        let (x, y) = event.position;
        if let PointerEventKind::Axis { vertical, .. } = event.kind {
            let notches = if vertical.value120 != 0 {
                f64::from(vertical.value120) / 120.0
            } else if vertical.discrete != 0 {
                f64::from(vertical.discrete)
            } else {
                vertical.absolute / 15.0
            };
            let mixer = self
                .popup
                .as_ref()
                .filter(|p| p.surface.wl_surface() == &event.surface)
                .and_then(|p| p.mixer.as_ref());
            if mixer.is_some() {
                let steps = self.volume_steps(notches);
                let change = self
                    .popup
                    .as_ref()
                    .and_then(|p| p.mixer.as_ref())
                    .filter(|_| steps != 0)
                    .and_then(|m| m.scroll(steps));
                if let Some(change) = change {
                    self.apply_volume(qh, change);
                }
                return;
            }
            let over_volume = self
                .bar_index(&event.surface)
                .is_some_and(|index| self.bars[index].tool_at(x, y) == Some(Tool::Volume));
            if over_volume {
                self.scroll_volume(qh, notches);
                if let Some(index) = self.bar_index(&event.surface) {
                    self.show_volume_tip(qh, index);
                }
                return;
            }
            let copies = self.popup.as_ref().is_some_and(|p| {
                p.kind == Kind::Clipboard && p.surface.wl_surface() == &event.surface
            });
            if copies {
                self.scroll_clipboard(qh, vertical.absolute);
                return;
            }
            let calendar = self.popup.as_ref().is_some_and(|p| {
                p.kind == Kind::Calendar && p.surface.wl_surface() == &event.surface
            });
            if calendar {
                self.scroll_calendar(qh, notches);
                return;
            }
            let networks = self.popup.as_ref().is_some_and(|p| {
                p.kind == Kind::Network && p.surface.wl_surface() == &event.surface
            });
            if networks {
                self.scroll_networks(qh, vertical.absolute);
                return;
            }
            let devices = self.popup.as_ref().is_some_and(|p| {
                p.kind == Kind::Bluetooth && p.surface.wl_surface() == &event.surface
            });
            if devices {
                self.scroll_devices(qh, vertical.absolute);
                return;
            }
            let notes = self.popup.as_ref().is_some_and(|p| {
                p.kind == Kind::Notifications && p.surface.wl_surface() == &event.surface
            });
            if notes {
                self.scroll_notes(qh, vertical.absolute);
                return;
            }
            if self.settings_scroll(qh, &event.surface, vertical.absolute) {
                return;
            }
            self.scroll(qh, &event.surface, vertical.absolute);
            return;
        }
        let (input, button, serial) = match event.kind {
            Enter { .. } | Motion { .. } => (Input::At(x, y), 0, 0),
            Leave { .. } => (Input::Gone, 0, 0),
            Press { button, serial, .. } => {
                self.control.press_serial = serial;
                (Input::Press, button, serial)
            }
            Release { button, .. } => (Input::Release, button, self.control.press_serial),
            _ => return,
        };
        if !matches!(button, 0 | BTN_LEFT | BTN_MIDDLE | BTN_RIGHT) {
            return;
        }
        if self.settings_pointer(qh, &event.surface, input, button) {
            return;
        }
        if self.toast_pointer(qh, &event.surface, input, button, serial) {
            return;
        }
        if self.overlay_pointer(qh, &event.surface, input, button) {
            return;
        }
        if self
            .popup
            .as_ref()
            .is_some_and(|p| p.surface.wl_surface() == &event.surface)
        {
            if matches!(event.kind, Enter { .. }) {
                self.cancel_close();
            }
            self.popup_pointer(qh, input, button, serial);
        } else if let Some(index) = self.bar_index(&event.surface) {
            self.control.last_bar = Some(event.surface.clone());
            self.bar_pointer(qh, index, input, button, serial, (x, y));
        }
    }

    fn popup_pointer(&mut self, qh: &QueueHandle<Self>, input: Input, button: u32, serial: u32) {
        let Some(open) = &mut self.popup else {
            return;
        };
        if matches!(input, Input::Press) {
            self.control.popup_button = button;
        }
        if let Some(mixer) = &mut open.mixer {
            let (redraw, change) = mixer.handle(input);
            if let Some(change) = change {
                self.apply_volume(qh, change);
            }
            if redraw {
                self.draw_popup(qh);
            }
            return;
        }
        let typed = open.content.field.as_mut();
        let typed = typed.is_some_and(|field| field.handle(input, &mut self.assets.text));
        let mut response = open.content.handle(input);
        response.redraw |= typed;
        let chosen = response.chosen.map(|i| open.actions[i].clone());
        if let Some(progress) = response.scrolled {
            self.scroll_popup_to(qh, progress);
        }
        if let Some(action) = chosen {
            self.choose(qh, action, self.control.popup_button, Some(serial));
        } else {
            if response.redraw {
                self.draw_popup(qh);
            }
            if matches!(input, Input::Gone) {
                self.control.over = None;
                self.close_later(qh);
            }
        }
    }

    fn scroll_popup_to(&mut self, qh: &QueueHandle<Self>, progress: f32) {
        let Some(open) = &self.popup else {
            return;
        };
        let Some(list) = &open.content.list else {
            return;
        };
        let target = (progress * sheet::furthest(list.count) as f32).round();
        let amount = (f64::from(target) - list.first as f64) * sheet::NOTCH;
        match open.kind {
            Kind::Clipboard => self.scroll_clipboard(qh, amount),
            Kind::Network => self.scroll_networks(qh, amount),
            Kind::Bluetooth => self.scroll_devices(qh, amount),
            Kind::Notifications => self.scroll_notes(qh, amount),
            _ => {}
        }
    }

    fn confirming_too_soon(&self) -> bool {
        self.popup.as_ref().is_some_and(|open| {
            matches!(open.kind, Kind::CloseAll(_))
                && open.content.focus().is_none()
                && open.opened.elapsed() < motion::SETTLE
        })
    }

    fn choose(&mut self, qh: &QueueHandle<Self>, action: Action, button: u32, serial: Option<u32>) {
        let Some(index) = self.popup.as_ref().and_then(|p| self.bar_index(&p.parent)) else {
            return;
        };
        match (action, button) {
            (Action::Focus(window), BTN_MIDDLE) => window.close(),
            (Action::Activate(app), BTN_RIGHT) => {
                self.follow_up(qh, index, Kind::Menu(app), serial, 0);
            }
            (Action::Nothing | Action::Readout, _) => {}
            (Action::Station(ssid), _) => self.choose_station(qh, &ssid, button),
            (_, BTN_MIDDLE | BTN_RIGHT) => {}
            (Action::ToggleQuiet, _) => self.toggle_quiet(qh),
            (Action::ReadNote(id), _) => {
                let surface = self.popup.as_ref().map(|p| p.surface.wl_surface().clone());
                if self.open_note(qh, id, surface.zip(serial)) {
                    self.close_popup(qh);
                }
            }
            (Action::InvokeNote(id, key), _) => {
                let surface = self.popup.as_ref().map(|p| p.surface.wl_surface().clone());
                self.invoke_note(qh, id, &key, surface.zip(serial));
                self.close_popup(qh);
            }
            (Action::DismissNote(id), _) => self.dismiss_note(qh, id),
            (Action::ClearNotes, _) => self.clear_notes(qh),
            (Action::AskToClear(clearing), _) => self.ask_to_clear(qh, clearing),
            (Action::StepMonth(months), _) => self.step_month(qh, months),
            (Action::StepDuration(minutes), _) => self.step_duration(qh, minutes),
            (Action::EnterDuration(unit), _) => self.select_unit(qh, unit),
            (Action::ToggleCountdown, _) => self.toggle_countdown(qh),
            (Action::ResetCountdown, _) => self.reset_countdown(qh),
            (Action::ToggleStopwatch, _) => self.toggle_stopwatch(qh),
            (Action::ResetStopwatch, _) => self.reset_stopwatch(qh),
            (Action::CopyEntry(id), _) => self.copy_entry(qh, id),
            (Action::DropEntry(id), _) => self.drop_entry(qh, id),
            (Action::ClearHistory, _) => self.clear_history(qh),
            (Action::AskToClearHistory(clearing), _) => self.ask_to_clear_history(qh, clearing),
            (Action::ToggleWifi, _) => self.toggle_wifi(),
            (Action::ToggleBluetooth, _) => self.toggle_bluetooth(),
            (Action::PairDevice(path), _) => self.pair_device(path),
            (Action::ConnectDevice(path), _) => self.connect_device(path),
            (Action::DisconnectDevice(path), _) => self.disconnect_device(path),
            (Action::ForgetDevice(path), _) => self.forget_device(qh, path),
            (Action::ShowDevices(page), _) => self.show_bluetooth_page(qh, page),
            (Action::ConfirmPairing, _) => self.confirm_pairing(qh),
            (Action::CancelPairing, _) => self.cancel_pairing(qh),
            (Action::SubmitPin, _) => self.submit_pin(qh),
            (Action::SubmitName, _) => self.submit_name(qh),
            (Action::ToggleTrust(path), _) => self.toggle_trust(path),
            (Action::NextAdapter, _) => self.next_adapter(),
            (Action::SendFile(path, file), _) => self.send_file(qh, path, file),
            (Action::StopTransfer, _) => self.stop_transfer(),
            (Action::WiredRow, _) => self.show_network_page(qh, Page::Wired),
            (Action::Connect(ssid), _) => self.connect_network(ssid),
            (Action::Submit, _) => self.submit_password(),
            (Action::Forget(ssid), _) => self.forget_network(qh, ssid),
            (Action::Disconnect, _) => self.disconnect_network(),
            (Action::Show(page), _) => self.show_network_page(qh, page),
            (Action::Focus(window), _) => {
                self.leave_keys(qh);
                self.close_popup(qh);
                if let Some(seat) = &self.seat {
                    windows::focus(&window, seat);
                }
            }
            (Action::Close(window), _) => window.close(),
            (Action::Launch(app), _) => {
                self.close_popup(qh);
                self.leave_keys(qh);
                self.launch(qh, index, &app);
            }
            (Action::Pin(app, pin), _) => {
                self.close_popup(qh);
                if pin {
                    self.order.pin(&app);
                } else {
                    self.order.unpin(&app);
                }
                self.order.save();
                self.update_taskbars(qh);
            }
            (Action::AskToClose(app), _) => {
                self.follow_up(qh, index, Kind::CloseAll(app), serial, KEEP_OPEN);
            }
            (Action::Cancel, _) => self.close_popup(qh),
            (Action::MoveApp(app, place), _) => self.move_app(qh, index, &app, place),
            (Action::CloseAll(_), _) if self.confirming_too_soon() => {}
            (Action::CloseAll(app), _) => {
                self.close_popup(qh);
                for window in self.windows.of(&app) {
                    window.handle.close();
                }
            }
            (Action::Activate(app), _) => {
                self.close_popup(qh);
                self.activate(qh, index, &app, None);
            }
        }
    }

    fn bar_pointer(
        &mut self,
        qh: &QueueHandle<Self>,
        index: usize,
        input: Input,
        button: u32,
        serial: u32,
        (x, y): (f64, f64),
    ) {
        let bar = &mut self.bars[index];
        match input {
            Input::At(x, y) => bar.pointer = Some((x, y)),
            Input::Gone => bar.pointer = None,
            Input::Press | Input::Release => {}
        }
        let over = bar.taskbar.app_at(x, y).map(str::to_string);
        let tool = bar.tool_at(x, y);

        match (input, button) {
            (Input::Press, _) => self.bar_press(qh, index, over.clone(), button, serial, (x, y)),
            (Input::Release, BTN_MIDDLE) => {
                if let Some(app) = self
                    .control
                    .middle
                    .take()
                    .filter(|a| over.as_ref() == Some(a))
                {
                    self.launch(qh, index, &app);
                }
            }
            (Input::Release, BTN_RIGHT) => {
                let pressed = self.control.right.take();
                if let Some(tool) = tool.filter(|&tool| pressed == Some(tool)) {
                    self.stop_options(qh, index, Stop::Tool(tool), serial);
                }
            }
            _ => self.bar_left(qh, index, input, serial),
        }

        match input {
            Input::At(..) => {
                self.hover_tool(qh, index, tool);
                let over = over.filter(|_| !self.bars[index].taskbar.dragging());
                self.hover(qh, index, over);
            }
            Input::Gone => {
                self.hover_tool(qh, index, None);
                self.hover(qh, index, None);
            }
            Input::Press | Input::Release => {}
        }
    }

    fn bar_press(
        &mut self,
        qh: &QueueHandle<Self>,
        index: usize,
        over: Option<String>,
        button: u32,
        serial: u32,
        (x, y): (f64, f64),
    ) {
        self.cancel_open();
        self.cancel_close();
        self.cancel_tip();
        self.leave_keys(qh);

        let bar = &self.bars[index];
        let on_launcher = bar.launcher.area().contains(x, y);
        let on_more = bar.taskbar.more_area().is_some_and(|a| a.contains(x, y));
        let keep = self.popup.as_ref().is_some_and(|p| match &p.kind {
            Kind::Overflow => on_more,
            Kind::Mixer => bar.tool_at(x, y) == Some(Tool::Volume),
            Kind::Network => bar.tool_at(x, y) == Some(Tool::Network),
            Kind::Bluetooth => bar.tool_at(x, y) == Some(Tool::Bluetooth),
            Kind::Battery => bar.tool_at(x, y) == Some(Tool::Battery),
            Kind::Notifications => bar.tool_at(x, y) == Some(Tool::Notifications),
            Kind::Calendar => bar.clock.area().contains(x, y),
            Kind::Clipboard => bar.tool_at(x, y) == Some(Tool::Clipboard),
            Kind::Previews(app) => button == BTN_LEFT && over.as_ref() == Some(app),
            Kind::Menu(_) | Kind::CloseAll(_) | Kind::Name(_) | Kind::Tooltip(_) => false,
        });
        if !keep {
            self.close_popup(qh);
        }
        if !on_launcher {
            self.close_launcher(qh);
        }

        match button {
            BTN_MIDDLE => self.control.middle = over,
            BTN_RIGHT => {
                self.control.right = self.bars[index].tool_at(x, y);
                if let Some(app) = over {
                    self.open_popup(qh, index, Kind::Menu(app), Some(serial));
                }
            }
            _ => {
                self.control.pressed = over.map(|app| {
                    let click = self.windows.click(&app);
                    (app, click)
                });
                let bar = &mut self.bars[index];
                bar.taskbar.grab(x, y);
                bar.taskbar.handle(Input::Press);
                bar.launcher.handle(Input::Press);
                bar.clock.handle(Input::Press);
                if let Some(network) = &mut bar.network {
                    network.handle(Input::Press);
                }
                if let Some(bluetooth) = &mut bar.bluetooth {
                    bluetooth.handle(Input::Press);
                }
                if let Some(battery) = &mut bar.battery {
                    battery.handle(Input::Press);
                }
                if let Some(volume) = &mut bar.volume {
                    volume.handle(Input::Press);
                }
                if let Some(bell) = &mut bar.bell {
                    bell.handle(Input::Press);
                }
                if let Some(copies) = &mut bar.copies {
                    copies.handle(Input::Press);
                }
                if let Some(minimize) = &mut bar.minimize {
                    minimize.handle(Input::Press);
                }
                if self.control.pressed.is_some() {
                    bar.layer
                        .set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
                }
                self.draw(qh, index);
            }
        }
    }

    fn bar_left(&mut self, qh: &QueueHandle<Self>, index: usize, input: Input, serial: u32) {
        let bar = &mut self.bars[index];
        let tasks = bar.taskbar.handle(input);
        let launcher = bar.launcher.handle(input);
        let clock = bar.clock.handle(input);
        let network = bar.network.as_mut().map(|n| n.handle(input));
        let network = network.unwrap_or_default();
        let bluetooth = bar.bluetooth.as_mut().map(|b| b.handle(input));
        let bluetooth = bluetooth.unwrap_or_default();
        let battery = bar.battery.as_mut().map(|b| b.handle(input));
        let battery = battery.unwrap_or_default();
        let volume = bar.volume.as_mut().map(|v| v.handle(input));
        let volume = volume.unwrap_or_default();
        let bell = bar.bell.as_mut().map(|b| b.handle(input));
        let bell = bell.unwrap_or_default();
        let copies = bar.copies.as_mut().map(|c| c.handle(input));
        let copies = copies.unwrap_or_default();
        let minimize = bar.minimize.as_mut().map(|m| m.handle(input));
        let minimize = minimize.unwrap_or_default();
        let released = matches!(input, Input::Release);
        let shift = self.keyboard.shift();
        let pressed = released.then(|| self.control.pressed.take()).flatten();
        if pressed.is_some() && self.popup.as_ref().is_none_or(|p| !p.grabbed) {
            self.update_keyboard(index);
        }

        if let Some((app, place)) = tasks.reorder {
            self.order.reorder(&app, place);
            self.update_taskbars(qh);
        }
        if tasks.dropped {
            self.order.save();
        }
        if let Some(app) = tasks.clicked {
            if shift {
                self.close_popup(qh);
                self.launch(qh, index, &app);
            } else {
                let click = pressed.filter(|p| p.0 == app).and_then(|p| p.1);
                self.activate(qh, index, &app, click);
            }
        }
        if tasks.more {
            if self
                .popup
                .as_ref()
                .is_some_and(|p| p.kind == Kind::Overflow)
            {
                self.close_popup(qh);
            } else {
                self.open_popup(qh, index, Kind::Overflow, Some(serial));
            }
        }
        if launcher.clicked {
            self.toggle_launcher(qh, index);
        }
        if network.clicked {
            if self.popup.as_ref().is_some_and(|p| p.kind == Kind::Network) {
                self.close_popup(qh);
            } else {
                self.open_popup(qh, index, Kind::Network, Some(serial));
            }
        }
        if bluetooth.clicked {
            if self
                .popup
                .as_ref()
                .is_some_and(|p| p.kind == Kind::Bluetooth)
            {
                self.close_popup(qh);
            } else {
                self.open_popup(qh, index, Kind::Bluetooth, Some(serial));
            }
        }
        if battery.clicked {
            if self.popup.as_ref().is_some_and(|p| p.kind == Kind::Battery) {
                self.close_popup(qh);
            } else {
                self.open_popup(qh, index, Kind::Battery, Some(serial));
            }
        }
        if volume.clicked {
            if self.popup.as_ref().is_some_and(|p| p.kind == Kind::Mixer) {
                self.close_popup(qh);
            } else {
                self.open_popup(qh, index, Kind::Mixer, Some(serial));
            }
        }
        if bell.clicked {
            if self
                .popup
                .as_ref()
                .is_some_and(|p| p.kind == Kind::Notifications)
            {
                self.close_popup(qh);
            } else {
                self.open_popup(qh, index, Kind::Notifications, Some(serial));
            }
        }
        if clock.clicked {
            if self
                .popup
                .as_ref()
                .is_some_and(|p| p.kind == Kind::Calendar)
            {
                self.close_popup(qh);
            } else {
                self.open_popup(qh, index, Kind::Calendar, Some(serial));
            }
        }
        if copies.clicked {
            if self
                .popup
                .as_ref()
                .is_some_and(|p| p.kind == Kind::Clipboard)
            {
                self.close_popup(qh);
            } else {
                self.open_popup(qh, index, Kind::Clipboard, Some(serial));
            }
        }
        if minimize.clicked {
            self.windows.minimize_all();
        }
        if tasks.redraw
            || launcher.redraw
            || clock.redraw
            || network.redraw
            || bluetooth.redraw
            || battery.redraw
            || volume.redraw
            || bell.redraw
            || copies.redraw
            || minimize.redraw
            || released
        {
            self.draw(qh, index);
        }
    }

    fn follow_up(
        &mut self,
        qh: &QueueHandle<Self>,
        index: usize,
        kind: Kind,
        serial: Option<u32>,
        focus: usize,
    ) {
        let open = self.popup.as_ref();
        let keyed = open.is_some_and(|open| open.content.focus().is_some());
        self.open_popup(qh, index, kind, serial);
        if let Some(open) = self.popup.as_mut().filter(|_| keyed) {
            open.content.set_focus(Some(focus));
            self.draw_popup(qh);
        }
    }

    fn move_app(&mut self, qh: &QueueHandle<Self>, index: usize, app: &str, place: usize) {
        self.close_popup(qh);
        self.order.reorder(app, place);
        self.order.save();
        self.update_taskbars(qh);
        if self.control.keys.is_some() {
            if let Some(task) = self.bars[index].taskbar.index_of(app) {
                self.focus_stop(qh, index, Stop::Task(task));
            }
        }
    }

    pub fn keep_bar_focus(&mut self, index: usize) {
        let surface = self.bars[index].layer.wl_surface();
        let keys = self.control.keys.as_ref();
        let keys = keys.filter(|keys| &keys.0 == surface && !self.control.panel_keys);
        let Some(position) = keys.map(|keys| keys.1) else {
            return;
        };
        let stops = self.bars[index].stops(&self.config.widgets);
        let position = position.min(stops.len().saturating_sub(1));
        self.bars[index].focus(stops.get(position).copied());
    }

    pub fn leave_panel_keys(&mut self, qh: &QueueHandle<Self>) {
        if self.control.panel_keys {
            self.leave_keys(qh);
        }
    }

    pub fn leave_keys(&mut self, qh: &QueueHandle<Self>) {
        self.control.panel_keys = false;
        let Some((surface, _)) = self.control.keys.take() else {
            return;
        };
        if self.popup.as_ref().is_some_and(|open| open.kind.is_tip()) {
            self.close_popup(qh);
        }
        if let Some(index) = self.bar_index(&surface) {
            self.bars[index].focus(None);
            self.update_keyboard(index);
            self.draw(qh, index);
        }
    }

    fn focus_key(&mut self, qh: &QueueHandle<Self>, index: usize, position: usize) {
        let surface = self.bars[index].layer.wl_surface().clone();
        self.control.keys = Some((surface, position));
        self.control.panel_keys = false;
        let stop = self.bars[index]
            .stops(&self.config.widgets)
            .get(position)
            .copied();
        self.bars[index].focus(stop);
        self.update_keyboard(index);
        self.draw(qh, index);
        match stop.and_then(|stop| self.stop_tip(index, stop)) {
            Some(tip) => self.open_popup(qh, index, tip, None),
            None => self.close_popup(qh),
        }
    }

    fn focus_stop(&mut self, qh: &QueueHandle<Self>, index: usize, stop: Stop) {
        let stops = self.bars[index].stops(&self.config.widgets);
        let position = stops.iter().position(|&other| other == stop);
        self.focus_key(qh, index, position.unwrap_or(0));
    }

    fn stop_tip(&self, index: usize, stop: Stop) -> Option<Kind> {
        match stop {
            Stop::Launcher => Some(Kind::Tooltip(Tool::Launcher)),
            Stop::Task(position) => Some(match self.bars[index].taskbar.app(position) {
                Some(app) => Kind::Name(app.into()),
                None => Kind::Tooltip(Tool::More),
            }),
            Stop::Tool(tool) => Some(Kind::Tooltip(tool)),
            Stop::Clock => None,
        }
    }

    pub fn key(&mut self, qh: &QueueHandle<Self>, key: Key, serial: u32) {
        if let Some(open) = self.popup.as_mut().filter(|open| !open.kind.is_tip()) {
            if let Some(mixer) = open
                .mixer
                .as_mut()
                .filter(|m| key != Key::Close || m.menu_open())
            {
                if let Some(change) = mixer.key(key) {
                    self.apply_volume(qh, change);
                }
                self.draw_popup(qh);
                return;
            }
            if open.grabbed || self.control.keys.is_some() {
                self.scroll_for_key(qh, key);
                self.scroll_devices_for_key(qh, key);
                self.scroll_notes_for_key(qh, key);
                self.scroll_calendar_for_key(qh, key);
                self.scroll_clipboard_for_key(qh, key);
                let today = key == Key::Home;
                if today
                    && self
                        .popup
                        .as_ref()
                        .is_some_and(|p| p.kind == Kind::Calendar)
                {
                    return;
                }
                let Some(open) = &mut self.popup else {
                    return;
                };
                let response = open.content.key(key);
                let chosen = response.chosen.map(|i| open.actions[i].clone());
                if response.close {
                    if !self.panel_back(qh) {
                        self.close_popup(qh);
                    }
                } else if let Some(action) = chosen {
                    let button = if key == Key::Menu {
                        BTN_RIGHT
                    } else {
                        BTN_LEFT
                    };
                    self.choose(qh, action, button, Some(serial));
                } else if response.redraw {
                    self.draw_popup(qh);
                }
                return;
            }
        }

        let Some((surface, position)) = self.control.keys.clone() else {
            return;
        };
        let Some(index) = self.bar_index(&surface) else {
            self.control.keys = None;
            return;
        };
        if key == Key::Close {
            if self.popup.as_ref().is_some_and(|open| open.kind.is_tip()) {
                self.close_popup(qh);
            } else {
                self.leave_keys(qh);
            }
            return;
        }
        let stops = self.bars[index].stops(&self.config.widgets);
        let count = stops.len();
        let position = position.min(count - 1);
        match key {
            Key::Left | Key::Previous => {
                self.focus_key(qh, index, (position + count - 1) % count);
            }
            Key::Right | Key::Next => self.focus_key(qh, index, (position + 1) % count),
            Key::Home => self.focus_key(qh, index, 0),
            Key::End => self.focus_key(qh, index, count - 1),
            Key::Activate => self.activate_stop(qh, index, stops[position], serial),
            Key::Menu => self.stop_options(qh, index, stops[position], serial),
            _ => {}
        }
    }

    fn activate_stop(&mut self, qh: &QueueHandle<Self>, index: usize, stop: Stop, serial: u32) {
        match stop {
            Stop::Launcher => self.toggle_launcher(qh, index),
            Stop::Task(position) => {
                let app = self.bars[index].taskbar.app(position).map(str::to_string);
                let Some(app) = app else {
                    self.open_from_keys(qh, index, Kind::Overflow, serial);
                    return;
                };
                self.activate(qh, index, &app, None);
                if self.previewing().is_some() {
                    self.focus_entry(qh);
                }
            }
            Stop::Clock => self.open_from_keys(qh, index, Kind::Calendar, serial),
            Stop::Tool(Tool::Network) => self.open_from_keys(qh, index, Kind::Network, serial),
            Stop::Tool(Tool::Bluetooth) => self.open_from_keys(qh, index, Kind::Bluetooth, serial),
            Stop::Tool(Tool::Volume) => self.open_from_keys(qh, index, Kind::Mixer, serial),
            Stop::Tool(Tool::Notifications) => {
                self.open_from_keys(qh, index, Kind::Notifications, serial);
            }
            Stop::Tool(Tool::Clipboard) => {
                self.open_from_keys(qh, index, Kind::Clipboard, serial);
            }
            Stop::Tool(Tool::Minimize) => {
                self.leave_keys(qh);
                self.windows.minimize_all();
            }
            Stop::Tool(Tool::Battery) => self.open_from_keys(qh, index, Kind::Battery, serial),
            Stop::Tool(Tool::Launcher | Tool::More) => {}
        }
    }

    fn open_from_keys(&mut self, qh: &QueueHandle<Self>, index: usize, kind: Kind, serial: u32) {
        self.open_popup(qh, index, kind, Some(serial));
        self.focus_entry(qh);
    }

    fn focus_entry(&mut self, qh: &QueueHandle<Self>) {
        if let Some(open) = &mut self.popup {
            open.content.set_focus(open.content.entry());
        }
        self.draw_popup(qh);
    }

    fn stop_options(&mut self, qh: &QueueHandle<Self>, index: usize, stop: Stop, serial: u32) {
        match stop {
            Stop::Task(position) => {
                let app = self.bars[index].taskbar.app(position).map(str::to_string);
                if let Some(app) = app {
                    self.open_from_keys(qh, index, Kind::Menu(app), serial);
                }
            }
            Stop::Tool(Tool::Volume) => self.toggle_mute(qh),
            Stop::Tool(Tool::Network) => self.toggle_wifi(),
            Stop::Tool(Tool::Bluetooth) => self.toggle_bluetooth(),
            Stop::Tool(Tool::Notifications) => self.toggle_quiet(qh),
            _ => {}
        }
    }

    fn toggle_panel(&mut self, qh: &QueueHandle<Self>, index: usize, kind: Kind) {
        let shown = self.popup.as_ref().is_some_and(|p| p.kind == kind);
        self.close_popup(qh);
        self.leave_keys(qh);
        if shown {
            return;
        }
        self.open_popup(qh, index, kind, None);
        let Some(open) = &mut self.popup else {
            return;
        };
        open.content.set_focus(open.content.entry());
        let surface = self.bars[index].layer.wl_surface().clone();
        self.control.keys = Some((surface, 0));
        self.control.panel_keys = true;
        self.update_keyboard(index);
    }

    pub fn command(&mut self, command: Command) {
        let qh = self.qh.clone();
        let last = self.control.last_bar.as_ref();
        let Some(index) = last
            .and_then(|s| self.bar_index(s))
            .or((!self.bars.is_empty()).then_some(0))
        else {
            return;
        };
        match command {
            Command::Launcher => self.toggle_launcher(&qh, index),
            Command::Notifications => self.toggle_panel(&qh, index, Kind::Notifications),
            Command::Calendar => self.toggle_panel(&qh, index, Kind::Calendar),
            Command::Clipboard => self.toggle_panel(&qh, index, Kind::Clipboard),
            Command::Settings => self.open_settings(&qh),
            Command::Timer(length) => self.start_countdown(&qh, length),
            Command::ToggleTimer => self.toggle_countdown(&qh),
            Command::ResetTimer => self.reset_countdown(&qh),
            Command::ToggleStopwatch => self.toggle_stopwatch(&qh),
            Command::ResetStopwatch => self.reset_stopwatch(&qh),
            Command::Focus => {
                if self.control.keys.is_some() {
                    self.close_popup(&qh);
                    self.leave_keys(&qh);
                    return;
                }
                self.close_popup(&qh);
                let focused = self.windows.apps().into_iter().find(|a| a.focused);
                let task = focused.and_then(|a| self.bars[index].taskbar.index_of(&a.id));
                self.focus_stop(&qh, index, Stop::Task(task.unwrap_or(0)));
            }
            Command::Activate(number) => {
                let entries = self.order.entries(&self.windows.apps());
                if let Some(entry) = entries.get(number - 1) {
                    let position = self.bars[index].taskbar.index_of(&entry.id);
                    if let Some(position) = position.filter(|_| entry.windows > 1) {
                        self.focus_stop(&qh, index, Stop::Task(position));
                    }
                    self.activate(&qh, index, &entry.id, None);
                }
            }
        }
    }
}
