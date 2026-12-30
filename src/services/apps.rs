//! Installed apps: finds the icon file for a window's app id.

use std::{
    env, fs,
    path::{Path, PathBuf},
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

/// The SVG or PNG icon of an app, if one is installed.
pub fn icon(app: &str) -> Option<PathBuf> {
    find(&data_dirs(), theme().as_deref(), app)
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
}
