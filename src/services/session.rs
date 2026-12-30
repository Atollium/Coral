//! The user's session, and ending or pausing it through systemd.

use std::{
    env,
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

    /// Whether it closes what is open, so it is asked about first.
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
        // Not waited for, so the shell never stalls on it. Errors still print.
        let mut shell = Command::new("sh");
        shell.args(["-c", r#""$@" >/dev/null &"#, "sh"]);
        shell.args(args).stdin(Stdio::null());
        if let Err(error) = shell.status() {
            eprintln!("coral: could not {}: {error}", self.name().to_lowercase());
        }
    }
}

fn session_id() -> Option<String> {
    env::var("XDG_SESSION_ID").ok().filter(|id| !id.is_empty())
}

/// What can be done here. Logging out needs to know the session.
pub fn actions() -> Vec<Action> {
    let log_out = session_id().map(|_| Action::LogOut);
    log_out
        .into_iter()
        // Suspend is last, where a second click cannot land on a question.
        .chain([Action::Restart, Action::ShutDown, Action::Suspend])
        .collect()
}

pub fn user() -> String {
    ["USER", "LOGNAME"]
        .iter()
        .find_map(|name| env::var(name).ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| "User".into())
}
