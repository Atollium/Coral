//! Installed apps: names, icons and how to start them, by a window's app id.

use std::{
    collections::{hash_map::Entry, HashMap},
    env, fs,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    rc::Rc,
    time::SystemTime,
};

/// The usual places for apps and icons, most important first.
fn data_dirs() -> Vec<PathBuf> {
    let var = |name: &str| env::var(name).ok().filter(|v| !v.is_empty());
    let home = var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| var("HOME").map(|h| Path::new(&h).join(".local/share")));
    let system = var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    home.into_iter().chain(env::split_paths(&system)).collect()
}

/// The icon theme chosen for GTK apps, if any.
fn theme() -> Option<String> {
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| Path::new(&h).join(".config")))?;
    let settings = fs::read_to_string(config.join("gtk-3.0/settings.ini")).ok()?;
    settings.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "gtk-icon-theme-name").then(|| value.trim().to_string())
    })
}

/// A value from the main section of a desktop entry.
fn field<'a>(entry: &'a str, name: &str) -> Option<&'a str> {
    entry
        .lines()
        .skip_while(|line| line.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == name).then(|| value.trim())
        })
}

fn locales() -> Vec<String> {
    let value = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| env::var(name).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    variants(&value)
}

fn variants(locale: &str) -> Vec<String> {
    let (base, modifier) = locale.split_once('@').unwrap_or((locale, ""));
    let base = base.split('.').next().unwrap_or_default();
    let language = base.split('_').next().unwrap_or_default();
    let mut found = Vec::new();
    for name in [base, language] {
        if !modifier.is_empty() {
            found.push(format!("{name}@{modifier}"));
        }
        found.push(name.to_string());
    }
    found.dedup();
    found
}

fn localized<'a>(entry: &'a str, name: &str, locales: &[String]) -> Option<&'a str> {
    locales
        .iter()
        .find_map(|locale| field(entry, &format!("{name}[{locale}]")))
        .or_else(|| field(entry, name))
}

/// The desktop entry of an app. Window ids do not always match file names, so
/// this also tries `StartupWMClass` and the last part of dotted names.
fn entry(dirs: &[PathBuf], app: &str) -> Option<String> {
    let apps = || dirs.iter().map(|dir| dir.join("applications"));
    for name in [app.to_string(), app.to_lowercase()] {
        let found = apps().find_map(|d| fs::read_to_string(d.join(format!("{name}.desktop"))).ok());
        if found.is_some() {
            return found;
        }
    }
    apps()
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flatten()
        .filter_map(Result::ok)
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|e| e == "desktop"))
        .find_map(|path| {
            let text = fs::read_to_string(&path).ok()?;
            let stem = path.file_stem()?.to_str()?;
            let short = stem.rsplit('.').next()?;
            let matches = short.eq_ignore_ascii_case(app)
                || field(&text, "StartupWMClass").is_some_and(|c| c.eq_ignore_ascii_case(app));
            matches.then_some(text)
        })
}

// shortcut: looks in the common folder layouts and does not read index.theme,
// so icons a theme inherits from a third theme are missed.
fn themed(dirs: &[PathBuf], theme: Option<&str>, name: &str) -> Option<PathBuf> {
    // Sizes that scale down cleanly to 24 or 48 come first.
    const SIZES: [u32; 10] = [48, 64, 72, 96, 128, 256, 32, 24, 22, 16];
    let themes = theme.into_iter().chain(["hicolor"]);
    for theme in themes {
        for dir in dirs.iter().map(|d| d.join("icons").join(theme)) {
            let svg = ["scalable/apps", "apps/scalable"]
                .iter()
                .map(|sub| dir.join(sub).join(format!("{name}.svg")));
            let sized = SIZES.iter().flat_map(|s| {
                let dir = &dir;
                [format!("{s}x{s}/apps"), format!("apps/{s}")]
                    .into_iter()
                    .flat_map(move |sub| {
                        ["svg", "png"].map(|ext| dir.join(&sub).join(format!("{name}.{ext}")))
                    })
            });
            if let Some(found) = svg.chain(sized).find(|path| path.is_file()) {
                return Some(found);
            }
        }
    }
    dirs.iter()
        .flat_map(|d| ["svg", "png"].map(|ext| d.join("pixmaps").join(format!("{name}.{ext}"))))
        .find(|path| path.is_file())
}

fn find(dirs: &[PathBuf], theme: Option<&str>, app: &str) -> Option<PathBuf> {
    // The app id comes from another program. Keep it from naming other folders.
    if app.is_empty() || app.contains('/') {
        return None;
    }
    let entry = entry(dirs, app);
    let name = entry
        .as_deref()
        .and_then(|e| field(e, "Icon"))
        .unwrap_or(app);
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|path| path.is_file());
    }
    themed(dirs, theme, name)
}

pub struct App {
    pub name: String,
    pub description: String,
    pub id: String,
    pub terms: String,
    /// The `Categories` of the desktop entry, separated by `;`.
    pub categories: String,
    icon: String,
    entry: String,
}

fn listed(entry: &str, desktops: &str) -> bool {
    let is = |name: &str, value: &str| field(entry, name) == Some(value);
    let names = |name: &str| {
        field(entry, name).map(|list| {
            list.split(';')
                .any(|item| !item.is_empty() && desktops.split(':').any(|d| d == item))
        })
    };
    is("Type", "Application")
        && !is("NoDisplay", "true")
        && !is("Hidden", "true")
        && field(entry, "Exec").is_some()
        && names("OnlyShowIn") != Some(false)
        && names("NotShowIn") != Some(true)
}

/// How many folders deep apps are looked for.
const DEPTH: u8 = 3;

fn scan(dir: &Path, prefix: &str, depth: u8, found: &mut HashMap<String, String>) {
    for file in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = file.path();
        let name = file.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if path.is_dir() {
            if depth > 0 {
                scan(&path, &format!("{prefix}{name}-"), depth - 1, found);
            }
        } else if let Some(stem) = name.strip_suffix(".desktop") {
            let id = format!("{prefix}{stem}");
            if let Entry::Vacant(slot) = found.entry(id) {
                if let Ok(text) = fs::read_to_string(&path) {
                    slot.insert(text);
                }
            }
        }
    }
}

fn collect(dirs: &[PathBuf], desktops: &str) -> Vec<App> {
    let mut found = HashMap::new();
    for dir in dirs {
        scan(&dir.join("applications"), "", DEPTH, &mut found);
    }
    let locales = locales();
    let mut apps: Vec<App> = found
        .into_iter()
        .filter(|(_, entry)| listed(entry, desktops))
        .map(|(id, entry)| {
            let get = |name: &str| localized(&entry, name, &locales).unwrap_or_default();
            let description = match get("GenericName") {
                "" => get("Comment"),
                generic => generic,
            };
            let original = |name: &str| field(&entry, name).unwrap_or_default();
            App {
                name: get("Name").to_string(),
                description: description.to_string(),
                terms: [
                    original("Name"),
                    original("GenericName"),
                    original("Keywords"),
                    get("GenericName"),
                    get("Keywords"),
                ]
                .join(" ")
                .to_lowercase(),
                categories: original("Categories").to_string(),
                icon: original("Icon").to_string(),
                id,
                entry,
            }
        })
        .filter(|app| !app.name.is_empty())
        .collect();
    apps.sort_by_cached_key(|app| (app.name.to_lowercase(), app.id.clone()));
    apps
}

/// Where each applications folder leads and when it last changed. The path
/// matters on NixOS, where store files all carry the same time.
type Stamp = Vec<(PathBuf, Option<SystemTime>)>;

fn stamp(dir: &Path, depth: u8, found: &mut Stamp) {
    let Ok(real) = fs::canonicalize(dir) else {
        return;
    };
    let changed = fs::metadata(&real).and_then(|m| m.modified()).ok();
    found.push((real, changed));
    for file in fs::read_dir(dir).into_iter().flatten().flatten() {
        if depth > 0 && file.path().is_dir() {
            stamp(&file.path(), depth - 1, found);
        }
    }
}

/// Every listed app, read again only after an applications folder changed.
#[derive(Default)]
pub struct Catalog {
    stamp: Stamp,
    apps: Rc<[App]>,
}

impl Catalog {
    pub fn apps(&mut self) -> Rc<[App]> {
        self.read(&data_dirs())
    }

    fn read(&mut self, dirs: &[PathBuf]) -> Rc<[App]> {
        let mut now = Stamp::new();
        for dir in dirs {
            stamp(&dir.join("applications"), DEPTH, &mut now);
        }
        if now != self.stamp {
            let desktops = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
            self.apps = collect(dirs, &desktops).into();
            self.stamp = now;
        }
        self.apps.clone()
    }
}

impl App {
    pub fn pin_id(&self) -> &str {
        field(&self.entry, "StartupWMClass")
            .filter(|class| !class.is_empty() && !class.contains('/'))
            .unwrap_or(&self.id)
    }

    pub fn icon(&self) -> Option<PathBuf> {
        resolve(&data_dirs(), theme().as_deref(), &self.icon)
    }

    pub fn launch(&self) {
        describe(&self.entry, &self.name, None).launch();
    }
}

fn resolve(dirs: &[PathBuf], theme: Option<&str>, name: &str) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|path| path.is_file());
    }
    if name.is_empty() || name.contains('/') {
        return None;
    }
    themed(dirs, theme, name)
}

fn describe(entry: &str, fallback: &str, icon: Option<PathBuf>) -> Info {
    Info {
        name: localized(entry, "Name", &locales())
            .unwrap_or(fallback)
            .to_string(),
        icon,
        exec: field(entry, "Exec").map(command).unwrap_or_default(),
        terminal: field(entry, "Terminal") == Some("true"),
        dir: field(entry, "Path")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from),
    }
}

/// What the desktop entry says about an app.
pub struct Info {
    pub name: String,
    /// The SVG or PNG icon, if one is installed.
    pub icon: Option<PathBuf>,
    /// The command that starts it. Empty if it cannot be started.
    exec: Vec<String>,
    terminal: bool,
    dir: Option<PathBuf>,
}

/// Splits an `Exec` value into arguments, without the file and URL codes.
fn command(exec: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut arg = String::new();
    let (mut quoted, mut started) = (false, false);
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => (quoted, started) = (!quoted, true),
            '\\' if quoted => arg.extend(chars.next()),
            // `%%` is a percent sign. Other codes name files we do not have.
            '%' => arg.extend(chars.next().filter(|&c| c == '%')),
            c if c.is_whitespace() && !quoted => {
                if started || !arg.is_empty() {
                    args.push(std::mem::take(&mut arg));
                }
                started = false;
            }
            c => arg.push(c),
        }
    }
    if started || !arg.is_empty() {
        args.push(arg);
    }
    args
}

pub fn info(app: &str) -> Info {
    let dirs = data_dirs();
    let entry = (!app.contains('/'))
        .then(|| entry(&dirs, app))
        .flatten()
        .unwrap_or_default();
    describe(&entry, app, find(&dirs, theme().as_deref(), app))
}

impl Info {
    pub fn can_launch(&self) -> bool {
        !self.exec.is_empty()
    }

    /// Starts the app, detached from Coral.
    pub fn launch(&self) {
        if !self.can_launch() {
            return;
        }
        // The shell exits at once, so the app is not our child to wait for.
        // Arguments are passed as they are, never read as shell code.
        let mut shell = Command::new("sh");
        shell.args(["-c", r#""$@" >/dev/null 2>&1 &"#, "sh"]);
        if self.terminal {
            // shortcut: `$TERMINAL` or foot; use the config file once it exists.
            shell.arg(env::var("TERMINAL").unwrap_or_else(|_| "foot".into()));
            shell.arg("-e");
        }
        shell.args(&self.exec).stdin(Stdio::null());
        // Its own group, so Ctrl+C on Coral does not reach the app.
        shell.process_group(0);
        if let Some(dir) = &self.dir {
            shell.current_dir(dir);
        }
        if let Err(error) = shell.status() {
            eprintln!("coral: could not start {}: {error}", self.name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_icons_through_desktop_entries() {
        let dir = env::temp_dir().join(format!("coral-apps-{}", std::process::id()));
        let apps = dir.join("applications");
        let icons = dir.join("icons/hicolor/48x48/apps");
        fs::create_dir_all(&apps).unwrap();
        fs::create_dir_all(&icons).unwrap();
        fs::write(
            apps.join("org.example.Editor.desktop"),
            "[Desktop Entry]\nIcon=pencil\nStartupWMClass=Ed\n[Desktop Action x]\nIcon=no\n",
        )
        .unwrap();
        fs::write(icons.join("pencil.png"), "").unwrap();

        let dirs = [dir.clone()];
        for app in ["org.example.Editor", "editor", "ed"] {
            assert_eq!(
                find(&dirs, None, app),
                Some(icons.join("pencil.png")),
                "{app}"
            );
        }
        assert_eq!(find(&dirs, None, "nothing"), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_exec_lines() {
        assert_eq!(command("foot %U"), ["foot"]);
        assert_eq!(
            command(r#""/opt/My App/run" --x="a b" 100%% """#),
            ["/opt/My App/run", "--x=a b", "100%", ""]
        );
    }

    #[test]
    fn lists_only_apps_meant_to_be_shown() {
        let base = "[Desktop Entry]\nType=Application\nName=A\nExec=a\n";
        assert!(listed(base, "labwc"));
        assert!(!listed(&format!("{base}NoDisplay=true\n"), "labwc"));
        assert!(!listed(&format!("{base}OnlyShowIn=GNOME;\n"), "labwc"));
        assert!(listed(
            &format!("{base}OnlyShowIn=GNOME;labwc;\n"),
            "wlroots:labwc"
        ));
        assert!(!listed(&format!("{base}NotShowIn=labwc;\n"), "labwc"));
    }

    #[test]
    fn prefers_translated_names() {
        let entry = "[Desktop Entry]\nName=Files\nName[de]=Dateien\n";
        let german = variants("de_DE.UTF-8");
        assert_eq!(german, ["de_DE", "de"]);
        assert_eq!(localized(entry, "Name", &german), Some("Dateien"));
        assert_eq!(localized(entry, "Name", &variants("fr_FR")), Some("Files"));
    }
}
