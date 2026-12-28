//! Let an installed browser play protected titles in its own app window.
use std::path::PathBuf;
use std::process::{Command, Stdio};

use url::Url;

use super::Browser;
use super::bookmark_bar::Choice;
use crate::menu::Row;
use crate::private;
use crate::tabs::TabId;

// Construct a public address from known routes. Never forward the original query,
// fragment, credentials, or a page-supplied redirect to another browser.
fn destination(url: &Url, private: bool) -> Option<String> {
    if private
        || url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let path = url.path().trim_end_matches('/');
    match url.host_str()? {
        "netflix.com" | "www.netflix.com" => {
            let home = "https://www.netflix.com";
            if path.is_empty() {
                return Some(format!("{home}/"));
            }
            let number =
                |id: &str| (1..=12).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit());
            if path == "/browse" {
                if let Some((_, id)) = url.query_pairs().find(|(key, _)| key == "jbv") {
                    return number(&id).then(|| format!("{home}/title/{id}"));
                }
                return Some(format!("{home}/browse"));
            }
            let (route, id) = without_locale(path).strip_prefix('/')?.split_once('/')?;
            if !matches!(route, "watch" | "title") || !number(id) {
                return None;
            }
            Some(format!("{home}/{route}/{id}"))
        }
        "www.disneyplus.com" | "disneyplus.com" => {
            // The page of a title, or the film or episode itself. Older links have "video".
            let (route, id) = ["/browse/entity-", "/play/", "/video/"]
                .into_iter()
                .find_map(|route| Some((route, without_locale(path).strip_prefix(route)?)))?;
            let mut parts = id.split('-');
            for size in [8, 4, 4, 4, 12] {
                let part = parts.next()?;
                if part.len() != size || !part.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return None;
                }
            }
            parts
                .next()
                .is_none()
                .then(|| format!("https://www.disneyplus.com{route}{id}"))
        }
        _ => None,
    }
}

/// Both services put a country in front of some addresses, or a country and a language: `/gb/title/…`,
/// `/de-en/title/…`. The player does without: the service picks the one of the account.
fn without_locale(path: &str) -> &str {
    let Some((first, _)) = path.strip_prefix('/').and_then(|rest| rest.split_once('/')) else {
        return path;
    };
    let is_locale = first
        .split('-')
        .all(|part| part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()))
        && first.len() <= 5;
    if is_locale {
        &path[1 + first.len()..]
    } else {
        path
    }
}

fn player() -> Option<(&'static str, PathBuf)> {
    #[cfg(windows)]
    let candidates = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .flat_map(|root| {
            [
                ("Edge", root.join("Microsoft/Edge/Application/msedge.exe")),
                ("Chrome", root.join("Google/Chrome/Application/chrome.exe")),
            ]
        });
    #[cfg(target_os = "macos")]
    let candidates = std::iter::once(PathBuf::from("/Applications"))
        .chain(
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join("Applications")),
        )
        .flat_map(|root| {
            [
                (
                    "Chrome",
                    root.join("Google Chrome.app/Contents/MacOS/Google Chrome"),
                ),
                (
                    "Edge",
                    root.join("Microsoft Edge.app/Contents/MacOS/Microsoft Edge"),
                ),
            ]
        });
    #[cfg(not(any(windows, target_os = "macos")))]
    let candidates = [
        ("Chrome", "/usr/bin/google-chrome-stable"),
        ("Chrome", "/usr/bin/google-chrome"),
        ("Chrome", "/opt/google/chrome/google-chrome"),
        ("Edge", "/usr/bin/microsoft-edge-stable"),
    ]
    .into_iter()
    .map(|(name, path)| (name, PathBuf::from(path)));
    candidates.into_iter().find(|(_, path)| path.is_file())
}

fn player_command(path: PathBuf, target: &str) -> Command {
    let mut command = Command::new(path);
    command
        .arg(format!("--app={target}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

impl Browser {
    fn player_target(&self) -> Option<(TabId, String)> {
        if self.is_address_focused && self.is_address_edited {
            return None;
        }
        Some((
            self.tabs.id_at(self.tabs.active_index())?,
            destination(&self.tabs.url()?, private::is_private())?,
        ))
    }

    pub(super) fn offer_player(&self, rows: &mut Vec<Row<Choice>>) {
        let Some((tab, target)) = self.player_target() else {
            return;
        };
        let row = match player() {
            Some((name, _)) => Row::new(
                &format!("Watch in {name} player window"),
                Choice::Watch(tab, target),
            ),
            None => Row::new("Playback needs Chrome or Edge", None),
        };
        rows.insert(0, Row::separator());
        rows.insert(0, row);
    }

    pub(super) fn watch(&mut self, tab: TabId, target: String) {
        // A menu may outlive its page.
        if self.player_target() != Some((tab, target.clone())) {
            return;
        }
        if let Some((_, path)) = player() {
            if let Ok(child) = player_command(path, &target).spawn() {
                #[cfg(unix)]
                std::thread::spawn(move || {
                    let mut child = child;
                    child.wait()
                });
                #[cfg(not(unix))]
                drop(child);
                return;
            }
        }
        let scale = self.window.scale_factor();
        let anchor = self.with_view(|view, _| crate::strip::scaled(view.menu_area(), scale));
        self.open_menu(
            vec![Row::new("Could not open the player window", None)],
            anchor,
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn target(input: &str) -> Option<String> {
        destination(&Url::parse(input).unwrap(), false)
    }

    #[test]
    fn private_windows_never_offer_playback() {
        let url = Url::parse("https://www.netflix.com/watch/123").unwrap();
        assert_eq!(destination(&url, true), None);
    }

    #[test]
    fn app_window_uses_a_single_argument() {
        let url = target("https://www.netflix.com/title/123?src=x#more").unwrap();
        for executable in [
            "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/usr/bin/google-chrome-stable",
        ] {
            let command = player_command(executable.into(), &url);
            assert_eq!(command.get_program(), executable);
            assert!(
                command
                    .get_args()
                    .eq(["--app=https://www.netflix.com/title/123"])
            );
        }
    }

    #[test]
    fn public_title_only() {
        for (input, expected) in [
            (
                "https://netflix.com/watch/123?token=secret#more",
                "https://www.netflix.com/watch/123",
            ),
            (
                "https://www.netflix.com/gb/title/123/",
                "https://www.netflix.com/title/123",
            ),
            (
                "https://www.netflix.com/de-en/title/123",
                "https://www.netflix.com/title/123",
            ),
            (
                "https://www.netflix.com/browse?x=test&jbv=123",
                "https://www.netflix.com/title/123",
            ),
            (
                "https://www.netflix.com/browse",
                "https://www.netflix.com/browse",
            ),
            (
                "https://www.disneyplus.com/play/12345678-1234-1234-abcd-123456789abc?src=ad",
                "https://www.disneyplus.com/play/12345678-1234-1234-abcd-123456789abc",
            ),
            (
                "https://www.disneyplus.com/en-gb/play/12345678-1234-1234-abcd-123456789abc",
                "https://www.disneyplus.com/play/12345678-1234-1234-abcd-123456789abc",
            ),
            (
                "https://www.disneyplus.com/browse/entity-12345678-1234-1234-abcd-123456789abc?x=y",
                "https://www.disneyplus.com/browse/entity-12345678-1234-1234-abcd-123456789abc",
            ),
            (
                "https://www.disneyplus.com/video/12345678-1234-1234-abcd-123456789abc",
                "https://www.disneyplus.com/video/12345678-1234-1234-abcd-123456789abc",
            ),
        ] {
            assert_eq!(target(input).as_deref(), Some(expected));
        }
    }

    #[test]
    fn unrelated_or_private_links() {
        for input in [
            "http://netflix.com/watch/123",
            "https://netflix.com.example.org/watch/123",
            "https://user@netflix.com/watch/123",
            "https://netflix.com:8443/watch/123",
            "https://netflix.com/login/watch/456",
            "https://netflix.com/login",
            "https://netflix.com/watch/a%20b",
            "https://netflix.com/browse?jbv=123%2F456",
            "https://disneyplus.com/play/short",
            "https://netflix.com/de-en-xx/title/123",
            "https://netflix.com/gb/gb/title/123",
            "https://netflix.com//title/123",
            "https://disneyplus.com/browse/page-12345678-1234-1234-abcd-123456789abc",
            "https://disneyplus.com/account/play/12345678-1234-1234-abcd-123456789abc",
        ] {
            assert_eq!(target(input), None, "{input}");
        }
    }
}
