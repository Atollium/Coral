use std::time::{Duration, Instant};

use super::windows::App;

pub const LIMIT: Duration = Duration::from_secs(20);

struct Launch {
    app: String,
    windows: usize,
    since: Instant,
}

#[derive(Default)]
pub struct Launches(Vec<Launch>);

fn open_windows(apps: &[App], id: &str) -> usize {
    apps.iter()
        .find(|app| app.id == id)
        .map_or(0, |app| app.windows)
}

impl Launches {
    pub fn start(&mut self, app: &str, windows: usize) {
        self.0.retain(|launch| launch.app != app);
        self.0.push(Launch {
            app: app.into(),
            windows,
            since: Instant::now(),
        });
    }

    pub fn settle(&mut self, apps: &[App]) {
        self.0.retain_mut(|launch| {
            let open = open_windows(apps, &launch.app);
            let arrived = open > launch.windows;
            launch.windows = launch.windows.min(open);
            !arrived && launch.since.elapsed() < LIMIT
        });
    }

    pub fn pending(&self, app: &str) -> bool {
        self.0.iter().any(|launch| launch.app == app)
    }

    pub fn add_placeholders(&self, apps: &mut Vec<App>) {
        for launch in &self.0 {
            if !apps.iter().any(|app| app.id == launch.app) {
                apps.push(App {
                    id: launch.app.clone(),
                    focused: false,
                    windows: 0,
                });
            }
        }
    }
}
