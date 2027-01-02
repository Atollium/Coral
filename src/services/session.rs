use std::{
    env,
    os::unix::process::CommandExt,
    process::{Command, Stdio},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    LogOut,
    Restart,
    ShutDown,
    Suspend,
}

impl Action {
    pub fn name(self) -> &'static str {
        match self {
            Action::LogOut => "Log out",
            Action::Restart => "Restart",
            Action::ShutDown => "Shut down",
            Action::Suspend => "Suspend",
        }
    }

    pub fn ends_session(self) -> bool {
        self != Action::Suspend
    }

    pub fn run(self) {
        let session = session_id();
        let args = match self {
            Action::LogOut => match &session {
                Some(id) => ["loginctl", "terminate-session", id].to_vec(),
                None => return,
            },
            Action::Restart => vec!["systemctl", "reboot"],
            Action::ShutDown => vec!["systemctl", "poweroff"],
            Action::Suspend => vec!["systemctl", "suspend"],
        };
        let mut shell = Command::new("sh");
        shell.args(["-c", r#""$@" >/dev/null &"#, "sh"]);
        shell.args(args).stdin(Stdio::null());
        if let Err(error) = shell.status() {
            eprintln!("coral: could not {}: {error}", self.name().to_lowercase());
        }
    }
}

pub fn open(target: &str) -> Result<(), String> {
    let mut shell = Command::new("sh");
    let script = r#"command -v xdg-open >/dev/null && { xdg-open "$1" >/dev/null 2>&1 & }"#;
    shell
        .args(["-c", script, "sh", target])
        .stdin(Stdio::null());
    shell.process_group(0);
    match shell.status() {
        Ok(status) if status.success() => Ok(()),
        _ => Err("Could not run xdg-open".into()),
    }
}

fn session_id() -> Option<String> {
    env::var("XDG_SESSION_ID").ok().filter(|id| !id.is_empty())
}

pub fn actions() -> Vec<Action> {
    let log_out = session_id().map(|_| Action::LogOut);
    log_out
        .into_iter()
        .chain([Action::Restart, Action::ShutDown, Action::Suspend])
        .collect()
}

pub fn user() -> String {
    ["USER", "LOGNAME"]
        .iter()
        .find_map(|name| env::var(name).ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| "User".into())
}
