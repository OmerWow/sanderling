//! The menu of the button at the right end of the bar: everything that the browser can do, in one
//! place, for those who do not know the keys or the menus of a right click.

use std::path::PathBuf;

use sanderling::downloads;
use winit::window::Theme;

use super::bookmark_bar::Choice;
use super::{Browser, data_folder};
use crate::address;
use crate::appearance::{Appearance, SystemTheme};
use crate::menu::Row;
use crate::settings::Settings;
use crate::strip::{self, Target};

/// The first is what None stands for in the settings.
const SEARCH_ENGINES: [(&str, Option<&str>); 6] = [
    ("Brave Search", None),
    (
        "DuckDuckGo",
        Some("https://duckduckgo.com/?q={searchTerms}"),
    ),
    (
        "Google",
        Some("https://www.google.com/search?q={searchTerms}"),
    ),
    ("Bing", Some("https://www.bing.com/search?q={searchTerms}")),
    (
        "Ecosia",
        Some("https://www.ecosia.org/search?q={searchTerms}"),
    ),
    (
        "Startpage",
        Some("https://www.startpage.com/sp/search?query={searchTerms}"),
    ),
];

impl Browser {
    pub(super) fn open_main_menu(&mut self) {
        self.close_popup();
        let has_page = self.tabs.page().is_some();
        let row = |label: &str, choice| Row::with_keys(label, choice);
        let on_page = |label: &str, choice| Row::with_keys(label, has_page.then_some(choice));
        let can_import = self.data.is_some();
        let rows = vec![
            row("New window (Ctrl+N)", Choice::NewWindow(false)),
            row("New private window (Ctrl+Shift+N)", Choice::NewWindow(true)),
            Row::separator(),
            row("Downloads (Ctrl+J)", Choice::ShowDownloads),
            Row::new("History", self.history.as_ref().map(|_| Choice::History)).with_arrow(),
            Row::new(
                "Import from Brave or Chrome…",
                can_import.then_some(Choice::Import),
            ),
            Row::separator(),
            on_page("Find on page (Ctrl+F)", Choice::Find),
            on_page("Print or save as PDF (Ctrl+P)", Choice::PrintPage),
            row("Full screen (F11)", Choice::FullScreen),
            Row::separator(),
            Row::new("Settings", Choice::Settings).with_arrow(),
            Row::new(
                "Open extensions folder",
                can_import.then_some(Choice::OpenExtensions),
            ),
            Row::new("Updates", Choice::Updates).with_arrow(),
            Row::new("Report a problem", Choice::Report).with_arrow(),
        ];
        let scale = self.window.scale_factor();
        let anchor = self.with_view(|view, _| strip::scaled(view.menu_area(), scale));
        self.panel_from = Some(Target::Menu);
        self.open_menu(rows, anchor, false);
    }

    /// The settings that a click can change.
    pub(super) fn settings_rows(&self) -> Vec<Row<Choice>> {
        let settings = &self.settings;
        let row = |label: &str, choice, is_on| Row::with_keys(label, choice).with_check(is_on);
        let has_bar = self.bookmarks.as_ref().is_some_and(|all| all.shows_bar());
        let mut rows = vec![
            Row::new("Search engine", Choice::SearchEngines).with_arrow(),
            Row::new("Light or dark mode", Choice::Appearances).with_arrow(),
            Row::separator(),
            row(
                "Block ads and trackers",
                Choice::ToggleAdBlocking,
                self.ad_blocker.is_on(),
            ),
            row(
                "Block pop-ups",
                Choice::TogglePopUpBlocking,
                self.tabs.blocks_pop_ups.get(),
            ),
            Row::separator(),
            row("Bookmarks bar (Ctrl+Shift+B)", Choice::ToggleBar, has_bar),
            row(
                "Tabs at the side (Ctrl+Shift+,)",
                Choice::ToggleVerticalTabs,
                settings.vertical_tabs,
            ),
            row(
                "Ctrl+Tab goes through tabs in order",
                Choice::ToggleTabOrder,
                settings.tabs_in_order,
            ),
        ];
        // Private windows keep neither.
        if self.session.is_some() {
            rows.push(Row::separator());
            let label = "Start with the tabs of last time";
            rows.push(row(label, Choice::ToggleReopening, settings.reopen_tabs));
            rows.push(row(
                "Keep history",
                Choice::ToggleHistory,
                self.keeps_history(),
            ));
        }
        rows
    }

    pub(super) fn search_rows(&self) -> Vec<Row<Choice>> {
        let now = self.settings.search.as_deref();
        let mut rows: Vec<_> = SEARCH_ENGINES
            .iter()
            .map(|(name, address)| {
                let choice = Choice::SearchWith(address.map(str::to_owned));
                Row::new(name, choice).with_check(*address == now)
            })
            .collect();
        // One that came with the import from another browser.
        if SEARCH_ENGINES.iter().all(|(_, address)| *address != now) {
            rows.push(Row::separator());
            rows.push(Row::new("Imported search engine", None).with_check(true));
        }
        rows
    }

    pub(super) fn appearance_rows(&self) -> Vec<Row<Choice>> {
        let now = self.settings.appearance;
        let row = |label, appearance| {
            Row::new(label, Choice::Appear(appearance)).with_check(appearance == now)
        };
        vec![
            row("Same as the system", None),
            row("Light", Some(Appearance::Light)),
            row("Dark", Some(Appearance::Dark)),
        ]
    }

    pub(super) fn appear(&mut self, appearance: Option<Appearance>) {
        self.settings.appearance = appearance;
        self.save_settings();
        self.shared.system_theme.refresh();
        self.apply_appearance();
    }

    /// Puts the frame of the window, the browser's own interface and the pages into the theme that
    /// the settings and the system say. Call this when one of them changes.
    pub(super) fn apply_appearance(&mut self) {
        let theme = show_appearance(&self.settings, &self.shared.system_theme, &self.window);
        if theme != self.theme {
            self.set_theme(theme);
        }
    }

    pub(super) fn search_with(&mut self, engine: Option<String>) {
        address::set_search(engine.clone());
        self.settings.search = engine;
        self.save_settings();
    }
}

/// Gives the frame of the window the theme that the user has chosen. Returns the one for the rest.
pub(super) fn show_appearance(
    settings: &Settings,
    system: &SystemTheme,
    window: &winit::window::Window,
) -> Theme {
    let chosen = settings.appearance.map(Appearance::theme);
    if cfg!(target_os = "linux") {
        let theme = chosen.unwrap_or_else(|| system.get(window));
        // With X11, winit takes None for dark.
        window.set_theme(Some(theme));
        return theme;
    }
    // First, because a window with a theme of its own hides the system's on macOS.
    window.set_theme(chosen);
    chosen.unwrap_or_else(|| system.get(window))
}

/// Where the user can put extensions. Next to the program on Windows, and in the data folder where
/// a package manager or the system looks after the program's own.
fn extensions_folder() -> Option<PathBuf> {
    let folder = if cfg!(unix) {
        data_folder().ok()?
    } else {
        std::env::current_exe().ok()?.parent()?.to_owned()
    };
    Some(folder.join("extensions"))
}

pub(super) fn open_extensions_folder() {
    let Some(folder) = extensions_folder() else {
        return;
    };
    if let Err(error) = std::fs::create_dir_all(&folder) {
        eprintln!("sanderling: could not make the folder for extensions: {error}");
        return;
    }
    downloads::show_folder(&folder);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_engines_take_words() {
        for (name, address) in SEARCH_ENGINES {
            let is_search = address.is_none_or(|address| address.contains(address::WORDS));
            assert!(is_search, "{name}");
        }
    }
}
