//! Whether links from other programs open here, and how to get there. On macOS nothing is known yet.
//!
//! Asking the system can take a moment, so a thread does it, and the page with the settings shows
//! what it has found.

use std::sync::{Mutex, PoisonError};
use std::thread;

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Yes,
    No,
    /// Only a copy that was installed can be the default one.
    NotInstalled,
}

#[derive(Default)]
struct Known {
    state: Option<State>,
    is_asking: bool,
}

static KNOWN: Mutex<Known> = Mutex::new(Known {
    state: None,
    is_asking: false,
});

/// None if it is not known, or not yet.
pub fn state() -> Option<State> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner).state
}

/// Finds out again. `changed` is called on another thread if the answer is a new one.
pub fn refresh(changed: impl FnOnce() + Send + 'static) {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if std::mem::replace(&mut known.is_asking, true) {
        return;
    }
    drop(known);
    thread::spawn(move || {
        let state = system::ask();
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        known.is_asking = false;
        let is_new = known.state != state;
        known.state = state;
        drop(known);
        if is_new {
            changed();
        }
    });
}

/// Makes this the default browser, or opens the settings of the system where the user does that.
pub fn become_default() -> Result<(), String> {
    system::become_default()
}

#[cfg(windows)]
mod system {
    use sanderling_updater::default_browser as windows;

    use super::State;
    use crate::updates;

    pub fn ask() -> Option<State> {
        Some(match updates::launcher() {
            None => State::NotInstalled,
            Some(_) if windows::is_default() => State::Yes,
            Some(_) => State::No,
        })
    }

    pub fn become_default() -> Result<(), String> {
        let launcher = updates::launcher().ok_or("This copy of Sanderling is not installed.")?;
        // Those who have installed an earlier version are not on the list yet.
        windows::register(&launcher)
            .and_then(|()| windows::open_windows_settings())
            .map_err(|error| format!("Windows did not open its settings: {error}"))
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    use super::State;

    /// The name of `packaging/linux/sanderling.desktop`.
    const ENTRY: &str = "sanderling.desktop";

    pub fn ask() -> Option<State> {
        let output = Command::new("xdg-settings")
            .args(["get", "default-web-browser"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|output| output.status.success())?;
        let is_default = String::from_utf8_lossy(&output.stdout).trim() == ENTRY;
        Some(match (is_default, is_installed()) {
            (true, _) => State::Yes,
            (false, true) => State::No,
            (false, false) => State::NotInstalled,
        })
    }

    pub fn become_default() -> Result<(), String> {
        let status = Command::new("xdg-settings")
            .args(["set", "default-web-browser", ENTRY])
            .stdin(Stdio::null())
            .status();
        match status {
            Ok(status) if status.success() => {
                // That was for links. Web pages in files are up to their type, and if this does not
                // work, the rest still does.
                let _ = Command::new("xdg-mime")
                    .args(["default", ENTRY, "text/html", "application/xhtml+xml"])
                    .stdin(Stdio::null())
                    .status();
                Ok(())
            }
            _ => Err("The system did not take Sanderling as the default browser.".into()),
        }
    }

    /// Whether the desktop knows how to start the browser.
    fn is_installed() -> bool {
        let home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| {
            Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share"))
        });
        let shared = std::env::var_os("XDG_DATA_DIRS")
            .filter(|folders| !folders.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        home.into_iter()
            .chain(std::env::split_paths(&shared))
            .any(|folder| folder.join("applications").join(ENTRY).is_file())
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod system {
    use super::State;

    pub fn ask() -> Option<State> {
        None
    }

    pub fn become_default() -> Result<(), String> {
        Err("Choose Sanderling in the settings of the system.".into())
    }
}
