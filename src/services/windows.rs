//! Open windows, from the compositor's wlr foreign toplevel protocol.

use smithay_client_toolkit::reexports::client::{
    event_created_child, protocol::wl_seat::WlSeat, Connection, Dispatch, Proxy, QueueHandle,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self as handle, ZwlrForeignToplevelHandleV1 as Handle},
    zwlr_foreign_toplevel_manager_v1::{self as manager, ZwlrForeignToplevelManagerV1 as Manager},
};

use crate::app::Coral;

struct Window<H> {
    handle: H,
    app_id: String,
    title: String,
    focused: bool,
    /// Higher means focused more recently.
    focused_at: u64,
    /// Every property has arrived at least once.
    ready: bool,
}

impl<H> Window<H> {
    /// What groups windows together. Windows without an app id go by title.
    fn app(&self) -> &str {
        if self.app_id.is_empty() {
            &self.title
        } else {
            &self.app_id
        }
    }
}

/// Windows of one app share an entry.
#[derive(Debug, PartialEq)]
pub struct App {
    pub id: String,
    pub focused: bool,
    /// How many windows it has open.
    pub windows: usize,
}

/// One window of an app.
#[derive(Clone, PartialEq)]
pub struct Info<H = Handle> {
    pub handle: H,
    pub app_id: String,
    pub title: String,
    pub focused: bool,
}

/// What clicking an app should do, and to which window.
#[derive(Debug, PartialEq)]
pub enum Click<H> {
    Focus(H),
    Minimize(H),
}

pub struct Windows<H = Handle> {
    /// In the order they were opened.
    list: Vec<Window<H>>,
    focus_count: u64,
}

impl<H> Default for Windows<H> {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            focus_count: 0,
        }
    }
}

impl<H: Clone + PartialEq> Windows<H> {
    fn add(&mut self, handle: H) {
        self.list.push(Window {
            handle,
            app_id: String::new(),
            title: String::new(),
            focused: false,
            focused_at: 0,
            ready: false,
        });
    }

    fn get(&mut self, handle: &H) -> Option<&mut Window<H>> {
        self.list.iter_mut().find(|w| &w.handle == handle)
    }

    fn set_focused(&mut self, handle: &H, focused: bool) {
        self.focus_count += 1;
        let count = self.focus_count;
        if let Some(window) = self.get(handle) {
            if focused && !window.focused {
                window.focused_at = count;
            }
            window.focused = focused;
        }
    }

    pub fn apps(&self) -> Vec<App> {
        let mut apps: Vec<App> = Vec::new();
        for window in self.list.iter().filter(|w| w.ready) {
            match apps.iter_mut().find(|app| app.id == window.app()) {
                Some(app) => {
                    app.focused |= window.focused;
                    app.windows += 1;
                }
                None => apps.push(App {
                    id: window.app().to_string(),
                    focused: window.focused,
                    windows: 1,
                }),
            }
        }
        apps
    }

    /// The app's windows, oldest first.
    pub fn of(&self, app: &str) -> Vec<Info<H>> {
        self.list
            .iter()
            .filter(|w| w.ready && w.app() == app)
            .map(|w| Info {
                handle: w.handle.clone(),
                app_id: w.app_id.clone(),
                title: w.title.clone(),
                focused: w.focused,
            })
            .collect()
    }

    /// Minimizes the app's focused window, or focuses the one used last.
    pub fn click(&self, app: &str) -> Option<Click<H>> {
        let mine = || self.list.iter().filter(|w| w.ready && w.app() == app);
        if let Some(window) = mine().find(|w| w.focused) {
            return Some(Click::Minimize(window.handle.clone()));
        }
        mine()
            .max_by_key(|w| w.focused_at)
            .map(|w| Click::Focus(w.handle.clone()))
    }
}

impl Windows {
    pub fn minimize_all(&self) {
        for window in &self.list {
            window.handle.set_minimized();
        }
    }
}

pub fn focus(window: &Handle, seat: &WlSeat) {
    window.unset_minimized();
    window.activate(seat);
}

pub fn run(click: Click<Handle>, seat: &WlSeat) {
    match click {
        Click::Focus(window) if window.is_alive() => focus(&window, seat),
        Click::Minimize(window) if window.is_alive() => window.set_minimized(),
        _ => {}
    }
}

impl Dispatch<Manager, ()> for Coral {
    fn event(
        coral: &mut Self,
        _: &Manager,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Toplevel { toplevel } = event {
            coral.windows.add(toplevel);
        }
    }

    event_created_child!(Coral, Manager, [
        manager::EVT_TOPLEVEL_OPCODE => (Handle, ()),
    ]);
}

impl Dispatch<Handle, ()> for Coral {
    fn event(
        coral: &mut Self,
        window: &Handle,
        event: handle::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            handle::Event::AppId { app_id } => {
                if let Some(w) = coral.windows.get(window) {
                    w.app_id = app_id;
                }
            }
            handle::Event::Title { title } => {
                if let Some(w) = coral.windows.get(window) {
                    w.title = title;
                }
            }
            handle::Event::State { state } => {
                let focused = state
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|s| u32::from_ne_bytes(*s) == handle::State::Activated as u32);
                coral.windows.set_focused(window, focused);
            }
            // The events above take effect together.
            handle::Event::Done => {
                if let Some(w) = coral.windows.get(window) {
                    w.ready = true;
                }
                coral.update_taskbars(qh);
            }
            handle::Event::Closed => {
                coral.windows.list.retain(|w| &w.handle != window);
                if window.is_alive() {
                    window.destroy();
                }
                coral.update_taskbars(qh);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(windows: &mut Windows<u8>, handle: u8, app_id: &str) {
        windows.add(handle);
        let window = windows.get(&handle).unwrap();
        window.app_id = app_id.into();
        window.ready = true;
    }

    #[test]
    fn windows_of_one_app_share_an_entry_and_clicks_pick_one() {
        let mut windows = Windows::<u8>::default();
        open(&mut windows, 1, "foot");
        open(&mut windows, 2, "foot");
        open(&mut windows, 3, "notes");
        assert_eq!(windows.apps().len(), 2);

        windows.set_focused(&2, true);
        assert_eq!(windows.click("foot"), Some(Click::Minimize(2)));
        windows.set_focused(&2, false);
        windows.set_focused(&3, true);
        assert_eq!(windows.click("foot"), Some(Click::Focus(2)));
        assert_eq!(windows.click("gone"), None);
    }
}
