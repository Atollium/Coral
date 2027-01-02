use std::{env, fs, io, path::PathBuf};

use super::{
    apps::{self, desktop_id},
    windows::App,
};

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub pinned: bool,
    pub focused: bool,
    pub windows: usize,
}

#[derive(Default)]
pub struct Order {
    pinned: Vec<String>,
    running: Vec<String>,
}

fn file() -> Option<PathBuf> {
    let state = env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(state.join("coral/pinned"))
}

fn shift(list: &mut Vec<String>, app: &str, index: usize) {
    if let Some(at) = list.iter().position(|a| a == app) {
        let app = list.remove(at);
        list.insert(index.min(list.len()), app);
    }
}

impl Order {
    pub fn load(installed: &[apps::App]) -> Self {
        let text = file().and_then(|path| fs::read_to_string(path).ok());
        let mut order = Self::default();
        for line in text.unwrap_or_default().lines() {
            if !line.is_empty() {
                order.pin(&desktop_id(installed, line));
            }
        }
        order
    }

    fn write(&self) -> io::Result<()> {
        let Some(path) = file() else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let new = path.with_extension("new");
        let text: String = self.pinned.iter().map(|a| format!("{a}\n")).collect();
        fs::write(&new, text)?;
        fs::rename(new, path)
    }

    pub fn save(&self) {
        if let Err(error) = self.write() {
            eprintln!("coral: could not save pinned apps: {error}");
        }
    }

    pub fn pinned(&self, app: &str) -> bool {
        self.pinned.iter().any(|a| a == app)
    }

    pub fn position(&self, app: &str) -> Option<usize> {
        self.pinned.iter().position(|pinned| pinned == app)
    }

    pub fn pin(&mut self, app: &str) {
        if !self.pinned(app) {
            self.running.retain(|a| a != app);
            self.pinned.push(app.into());
        }
    }

    pub fn unpin(&mut self, app: &str) {
        self.pinned.retain(|a| a != app);
        self.running.insert(0, app.into());
    }

    pub fn reorder(&mut self, app: &str, index: usize) {
        shift(&mut self.pinned, app, index);
        shift(&mut self.running, app, index);
    }

    pub fn entries(&mut self, apps: &[App]) -> Vec<Entry> {
        self.running.retain(|a| apps.iter().any(|app| &app.id == a));
        for app in apps {
            if !self.pinned.contains(&app.id) && !self.running.contains(&app.id) {
                self.running.push(app.id.clone());
            }
        }
        let entry = |id: &String, pinned| {
            let open = apps.iter().find(|app| &app.id == id);
            Entry {
                id: id.clone(),
                pinned,
                focused: open.is_some_and(|app| app.focused),
                windows: open.map_or(0, |app| app.windows),
            }
        };
        let pinned = self.pinned.iter().map(|id| entry(id, true));
        pinned
            .chain(self.running.iter().map(|id| entry(id, false)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_apps_come_first_and_stay() {
        let app = |id: &str| App {
            id: id.into(),
            focused: false,
            windows: 1,
        };
        let ids = |entries: Vec<Entry>| entries.into_iter().map(|e| e.id).collect::<Vec<_>>();
        let mut order = Order::default();
        let open = [app("a"), app("b"), app("c")];
        assert_eq!(ids(order.entries(&open)), ["a", "b", "c"]);
        order.reorder("c", 0);
        assert_eq!(ids(order.entries(&open)), ["c", "a", "b"]);
        order.pin("b");
        assert_eq!(ids(order.entries(&[app("a")])), ["b", "a"]);
        order.unpin("b");
        assert_eq!(ids(order.entries(&open)), ["b", "a", "c"]);
    }
}
