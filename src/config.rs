use std::{env, fs, io::ErrorKind, path::PathBuf};

use serde::Deserialize;

use crate::ui::theme::Accent;

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub accent: Accent,
    pub theme: Appearance,
    pub bar: Position,
    pub clock: Hours,
    pub reduced_motion: bool,
}

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    #[default]
    Bottom,
    Top,
}

#[derive(Debug, Default, Deserialize, PartialEq)]
pub enum Hours {
    #[default]
    #[serde(rename = "24-hour")]
    TwentyFour,
    #[serde(rename = "12-hour")]
    Twelve,
}

fn file() -> Option<PathBuf> {
    let directory = env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(directory.join("coral/config.toml"))
}

impl Config {
    pub fn load() -> Self {
        let Some(path) = file() else {
            return Self::default();
        };
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Self::default(),
            Err(error) => {
                eprintln!("coral: could not read {}: {error}", path.display());
                return Self::default();
            }
        };
        toml::from_str(&text).unwrap_or_else(|error| {
            eprintln!("coral: ignoring {}: {error}", path.display());
            Self::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_keys_keep_their_defaults() {
        let config: Config = toml::from_str("accent = \"pink\"\nclock = \"12-hour\"").unwrap();
        let expected = Config {
            accent: Accent::Pink,
            clock: Hours::Twelve,
            ..Config::default()
        };
        assert_eq!(config, expected);
        assert!(toml::from_str::<Config>("acent = \"pink\"").is_err());
    }
}
