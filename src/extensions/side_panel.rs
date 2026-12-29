//! `chrome.sidePanel`: a page of an extension beside the tabs. This knows which panels are open
//! and what their pages are. The browser asks for that with [`Extensions::side_panel`] and shows
//! them.
//!
//! As in Chrome, a panel is open for a whole window or, if the extension has a page of its own for
//! a tab, for that tab only.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use servo::WebViewId;
use url::Url;

use super::calls::Answer;
use crate::whole_file::write as write_whole;
use super::{Extensions, Installed};

/// How long after the user has done something an extension may open its panel.
const GESTURE: Duration = Duration::from_secs(5);

const FILE: &str = "side-panel.json";

/// What an extension wants for all tabs, or for one of them.
#[derive(Clone, Default)]
struct Options {
    /// None is yes.
    enabled: Option<bool>,
    path: Option<String>,
}

impl Options {
    fn describe(&self, tab: Option<u64>) -> Value {
        let mut options = json!({ "enabled": self.enabled.unwrap_or(true) });
        if let Some(path) = &self.path {
            options["path"] = json!(path);
        }
        if let Some(tab) = tab {
            options["tabId"] = json!(tab);
        }
        options
    }
}

/// What an extension has said about its panel.
pub(super) struct Settings {
    all: Options,
    /// By the number of the tab.
    tabs: HashMap<u64, Options>,
    /// Whether a click on the extension's button opens and closes it. This is kept.
    opens_on_click: bool,
    file: PathBuf,
}

impl Settings {
    /// `folder` is for the extension's data.
    pub(super) fn new(folder: &Path) -> Self {
        let file = folder.join(FILE);
        let saved = std::fs::read(&file).ok();
        let saved = saved.and_then(|text| serde_json::from_slice::<Value>(&text).ok());
        Self {
            all: Options::default(),
            tabs: HashMap::new(),
            opens_on_click: saved.is_some_and(|saved| saved["openPanelOnActionClick"] == true),
            file,
        }
    }

    pub(super) fn forget_tab(&mut self, tab: u64) {
        self.tabs.remove(&tab);
    }
}

/// The panels of a window that are open, by the ids of their extensions.
#[derive(Default)]
pub(super) struct Open {
    /// The one that shows in tabs without one of their own.
    all: Option<String>,
    /// By the number of the tab.
    tabs: HashMap<u64, String>,
}

/// Which of the pages of an extension's panels it is. Each has a state of its own.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct PanelId {
    pub extension_id: String,
    /// The number of the tab, if the page is for that tab only.
    tab: Option<u64>,
}

/// A panel to show.
pub struct SidePanel {
    pub id: PanelId,
    /// The extension's name.
    pub name: String,
    pub url: Url,
}

impl Installed {
    /// The page for a tab, and whether it is for that tab only. None if there is none, or the
    /// extension does not want to show it there.
    fn panel_path(&self, tab: Option<u64>) -> Option<(String, bool)> {
        if !self.extension.has_permission("sidePanel") {
            return None;
        }
        let settings = self.side_panel.borrow();
        let own = tab.and_then(|tab| settings.tabs.get(&tab));
        let is_enabled = own.unwrap_or(&settings.all).enabled.unwrap_or(true);
        if !is_enabled {
            return None;
        }
        if let Some(path) = own.and_then(|own| own.path.clone()) {
            return Some((path, true));
        }
        let path = settings.all.path.clone();
        let path = path.or_else(|| self.extension.side_panel.clone())?;
        Some((path, false))
    }

    /// Carries out `chrome.sidePanel.{name}`.
    pub(super) fn call_side_panel(
        &self,
        extensions: &Extensions,
        name: &str,
        details: &Value,
    ) -> Answer {
        if !self.extension.has_permission("sidePanel") {
            return Err("The extension does not have the permission for this.".into());
        }
        let tab = match details["tabId"].as_u64() {
            Some(tab) => {
                extensions.tab(tab)?;
                Some(tab)
            }
            None => None,
        };
        match name {
            "getLayout" => Ok(Some(json!({ "side": "right" }))),
            "getPanelBehavior" => {
                let opens = self.side_panel.borrow().opens_on_click;
                Ok(Some(json!({ "openPanelOnActionClick": opens })))
            }
            "setPanelBehavior" => {
                if let Some(opens) = details["openPanelOnActionClick"].as_bool() {
                    let mut settings = self.side_panel.borrow_mut();
                    if settings.opens_on_click != opens {
                        settings.opens_on_click = opens;
                        let text = json!({ "openPanelOnActionClick": opens }).to_string();
                        write_whole(&settings.file, text.as_bytes())
                            .map_err(|error| format!("This could not be saved: {error}"))?;
                    }
                }
                Ok(None)
            }
            "getOptions" => {
                let settings = self.side_panel.borrow();
                let own = tab.and_then(|tab| settings.tabs.get(&tab));
                Ok(Some(match own {
                    Some(own) => own.describe(tab),
                    None => {
                        let mut all = settings.all.clone();
                        all.path = all.path.or_else(|| self.extension.side_panel.clone());
                        all.describe(None)
                    }
                }))
            }
            "setOptions" => {
                let path = details["path"].as_str().filter(|path| !path.is_empty());
                if path.is_some_and(|path| self.extension.url(path).is_none()) {
                    return Err("The path of a side panel must be in the extension.".into());
                }
                let mut settings = self.side_panel.borrow_mut();
                let options = match tab {
                    Some(tab) => settings.tabs.entry(tab).or_default(),
                    None => &mut settings.all,
                };
                if let Some(path) = path {
                    options.path = Some(path.to_owned());
                }
                let enabled = details["enabled"].as_bool();
                options.enabled = enabled.or(options.enabled);
                drop(settings);
                if enabled == Some(false) {
                    extensions.panel_disabled(self, tab);
                }
                Ok(None)
            }
            "open" => {
                if extensions.last_input.get().elapsed() > GESTURE {
                    return Err(
                        "`sidePanel.open()` may only be called in response to a user gesture."
                            .into(),
                    );
                }
                let window = extensions.panel_window(tab, details)?;
                if extensions.open_panel(self, window, tab) {
                    return Ok(None);
                }
                Err(match tab {
                    Some(tab) => format!("No active side panel for tabId: {tab}"),
                    None => format!("No active side panel for windowId: {window}"),
                })
            }
            "close" => {
                let window = extensions.panel_window(tab, details)?;
                extensions.close_panel(self, window, tab);
                Ok(None)
            }
            _ => Err(format!(
                "Sanderling does not support chrome.sidePanel.{name} yet."
            )),
        }
    }
}

impl Extensions {
    /// The window that a call is about.
    fn panel_window(&self, tab: Option<u64>, details: &Value) -> Result<u64, String> {
        if let Some(tab) = tab {
            return Ok(self.window_of(self.tab(tab)?.id()));
        }
        let (ids, current) = self.windows();
        match details["windowId"].as_i64() {
            None => Err("At least one of `tabId` and `windowId` must be provided".into()),
            // This is for the current window.
            Some(-2) => Ok(current),
            Some(wanted) => (ids.into_iter())
                .find(|id| i64::try_from(*id) == Ok(wanted))
                .ok_or_else(|| format!("No window with id: {wanted}.")),
        }
    }

    /// The number of the tab that shows in a window.
    fn tab_in_front(&self, window: u64) -> Option<u64> {
        let environment = self.environment()?;
        let tabs = environment.tabs.all().into_iter().map(|tab| tab.id());
        let mut tabs = tabs.filter(|tab| match environment.tabs.place(*tab) {
            Some(place) => place.window == window && place.is_active,
            None => environment.tabs.active() == Some(*tab),
        });
        tabs.next().map(|tab| self.tab_id(tab))
    }

    /// Opens a panel for a tab if it has one of its own, and otherwise for the whole window.
    /// Returns whether there is one.
    fn open_panel(&self, installed: &Installed, window: u64, tab: Option<u64>) -> bool {
        let front = self.tab_in_front(window);
        let Some((_, is_own)) = installed.panel_path(tab) else {
            return false;
        };
        let id = installed.extension.id.clone();
        let own = tab.filter(|_| is_own);
        let mut replaced = Vec::new();
        {
            let mut panels = self.panels.borrow_mut();
            let open = panels.entry(window).or_default();
            if let Some(own) = own {
                replaced.push((open.tabs.insert(own, id.clone()), Some(own)));
            } else {
                // Whatever is open for the tab would hide it.
                if let Some(front) = tab.or(front)
                    && let Some(before) = open.tabs.remove(&front)
                {
                    replaced.push((Some(before), Some(front)));
                }
                replaced.push((open.all.replace(id.clone()), None));
            }
        }
        let is_new = !replaced.contains(&(Some(id.clone()), own));
        replaced.retain(|it| *it != (Some(id.clone()), own));
        for (before, tab) in replaced {
            if let Some(before) = before.and_then(|before| self.get(&before)) {
                self.panel_event(&before, "onClosed", window, tab);
            }
        }
        if is_new {
            self.panel_event(installed, "onOpened", window, own);
        }
        true
    }

    /// Closes an extension's panel in a window. With a tab, those of other tabs stay open, unless it
    /// is the one of the whole window.
    fn close_panel(&self, installed: &Installed, window: u64, tab: Option<u64>) {
        let id = &installed.extension.id;
        let has_own = tab.is_some_and(|tab| {
            let panels = self.panels.borrow();
            panels
                .get(&window)
                .is_some_and(|open| open.tabs.get(&tab) == Some(id))
        });
        self.close_panels(installed, window, |other| match tab {
            Some(_) if has_own => other == tab,
            Some(_) => other.is_none(),
            None => true,
        });
    }

    /// `is_wanted` gets the number of the tab, or None for the panel of the whole window.
    fn close_panels(
        &self,
        installed: &Installed,
        window: u64,
        is_wanted: impl Fn(Option<u64>) -> bool,
    ) {
        let id = &installed.extension.id;
        let mut closed = Vec::new();
        {
            let mut panels = self.panels.borrow_mut();
            let Some(open) = panels.get_mut(&window) else {
                return;
            };
            open.tabs.retain(|tab, extension| {
                let goes = extension == id && is_wanted(Some(*tab));
                if goes {
                    closed.push(Some(*tab));
                }
                !goes
            });
            if is_wanted(None) && open.all.take_if(|extension| extension == id).is_some() {
                closed.push(None);
            }
            if open.all.is_none() && open.tabs.is_empty() {
                panels.remove(&window);
            }
        }
        for tab in closed {
            self.panel_event(installed, "onClosed", window, tab);
        }
    }

    /// The extension does not want its panel in a tab any more, or in any without one of its own.
    /// Some do this to close it, and want it again right after that.
    fn panel_disabled(&self, installed: &Installed, tab: Option<u64>) {
        let windows: Vec<_> = self.panels.borrow().keys().copied().collect();
        for window in windows {
            self.close_panels(installed, window, |other| other == tab);
        }
    }

    fn panel_event(&self, installed: &Installed, name: &str, window: u64, tab: Option<u64>) {
        let path = {
            let settings = installed.side_panel.borrow();
            let own = tab.and_then(|tab| settings.tabs.get(&tab)?.path.clone());
            let path = own.or_else(|| settings.all.path.clone());
            path.or_else(|| installed.extension.side_panel.clone())
        };
        let mut info = json!({ "windowId": window, "path": path.unwrap_or_default() });
        if let Some(tab) = tab {
            info["tabId"] = json!(tab);
        }
        installed.fire(
            self,
            &format!("sidePanel.{name}"),
            &json!([info]).to_string(),
        );
    }

    /// Opens or closes the panel if that is what a click on the extension's button does.
    pub(super) fn click_opens_panel(&self, installed: &Installed) -> bool {
        if !installed.side_panel.borrow().opens_on_click {
            return false;
        }
        self.toggle_panel(installed)
    }

    /// Returns whether there is a panel for the tab in front.
    fn toggle_panel(&self, installed: &Installed) -> bool {
        let window = self.current_window();
        let tab = self.tab_in_front(window);
        if installed.panel_path(tab).is_none() {
            return false;
        }
        let id = &installed.extension.id;
        if self
            .shown_panel(window, tab)
            .is_some_and(|shown| shown.id.extension_id == *id)
        {
            self.close_shown_panel(window, tab);
        } else {
            self.open_panel(installed, window, tab);
        }
        true
    }

    /// What the window has to show.
    fn shown_panel(&self, window: u64, tab: Option<u64>) -> Option<SidePanel> {
        let panels = self.panels.borrow();
        let open = panels.get(&window)?;
        let own = tab.and_then(|tab| open.tabs.get(&tab));
        own.into_iter().chain(&open.all).find_map(|id| {
            let installed = self.get(id)?;
            let (path, is_own) = installed.panel_path(tab)?;
            Some(SidePanel {
                id: PanelId {
                    extension_id: id.clone(),
                    tab: tab.filter(|_| is_own),
                },
                name: installed.extension.name.clone(),
                url: installed.extension.url(&path)?,
            })
        })
    }

    /// The user has closed the panel that shows. No other comes up in its place.
    fn close_shown_panel(&self, window: u64, tab: Option<u64>) {
        let ids: Vec<_> = {
            let panels = self.panels.borrow();
            let Some(open) = panels.get(&window) else {
                return;
            };
            let own = tab.and_then(|tab| Some((open.tabs.get(&tab)?.clone(), Some(tab))));
            let all = open.all.clone().map(|id| (id, None));
            own.into_iter().chain(all).collect()
        };
        for (id, tab) in ids {
            if let Some(installed) = self.get(&id) {
                self.close_panel(&installed, window, tab);
            }
        }
    }

    /// The panel to show next to a tab, by the number of the window. `tab` is None for an empty tab.
    /// This costs next to nothing while none is open.
    pub fn side_panel(&self, window: u64, tab: Option<WebViewId>) -> Option<SidePanel> {
        if !self.panels.borrow().contains_key(&window) {
            return None;
        }
        self.shown_panel(window, tab.map(|tab| self.tab_id(tab)))
    }

    /// Whether the page of a panel has to stay, also while another tab is in front.
    pub fn is_panel_open(&self, window: u64, panel: &PanelId) -> bool {
        self.panels.borrow().get(&window).is_some_and(|open| {
            let id = Some(&panel.extension_id);
            // The one for the whole window can have another page for some tabs.
            let is_for_tab = panel.tab.is_some_and(|tab| {
                open.tabs.get(&tab) == id || open.all.as_ref() == id && self.has_tab(tab)
            });
            is_for_tab || panel.tab.is_none() && open.all.as_ref() == id
        })
    }

    fn has_tab(&self, id: u64) -> bool {
        self.tab_ids.borrow().values().any(|tab| *tab == id)
    }

    /// The user has closed the panel, or its page has.
    pub fn close_side_panel(&self, window: u64, tab: Option<WebViewId>) {
        self.close_shown_panel(window, tab.map(|tab| self.tab_id(tab)));
    }

    /// The page of a panel has closed itself.
    pub fn close_page_of_panel(&self, window: u64, panel: &PanelId) {
        if let Some(installed) = self.get(&panel.extension_id) {
            self.close_panel(&installed, window, panel.tab);
        }
    }

    /// For the menu of an extension's button: whether its panel shows. None if it has none for the
    /// tab in front.
    pub fn shows_side_panel(&self, extension_id: &str) -> Option<bool> {
        let installed = self.get(extension_id)?;
        let window = self.current_window();
        let tab = self.tab_in_front(window);
        installed.panel_path(tab)?;
        let shown = self.shown_panel(window, tab);
        Some(shown.is_some_and(|shown| shown.id.extension_id == extension_id))
    }

    pub fn toggle_side_panel(&self, extension_id: &str) {
        if let Some(installed) = self.get(extension_id) {
            self.used_tab(&installed.extension);
            self.toggle_panel(&installed);
        }
    }

    pub fn window_closed(&self, window: u64) {
        self.panels.borrow_mut().remove(&window);
    }

    pub(super) fn forget_panels_of(&self, extension_id: &str) {
        let mut panels = self.panels.borrow_mut();
        panels.retain(|_, open| {
            open.all.take_if(|id| id == extension_id);
            open.tabs.retain(|_, id| id != extension_id);
            open.all.is_some() || !open.tabs.is_empty()
        });
    }

    pub(super) fn forget_panels_in(&self, tab: u64) {
        for open in self.panels.borrow_mut().values_mut() {
            open.tabs.remove(&tab);
        }
        for installed in self.all().iter() {
            installed.side_panel.borrow_mut().forget_tab(tab);
        }
    }

    /// The extension's open panels, for `chrome.runtime.getContexts`.
    pub(super) fn panel_contexts(&self, installed: &Installed) -> Value {
        let id = &installed.extension.id;
        let panels = self.panels.borrow();
        let mut contexts = Vec::new();
        for (window, open) in panels.iter() {
            let tabs = open.tabs.iter().filter(|(_, extension)| *extension == id);
            let all = open.all.iter().filter(|extension| *extension == id);
            for tab in tabs.map(|(tab, _)| Some(*tab)).chain(all.map(|_| None)) {
                // One that is only shown in some tabs is there all the same.
                let path = installed.panel_path(tab);
                let path = path.or_else(|| installed.panel_path(self.tab_in_front(*window)));
                let Some(url) = path.and_then(|(path, _)| installed.extension.url(&path)) else {
                    continue;
                };
                contexts.push(json!({ "url": url, "windowId": window, "tab": tab }));
            }
        }
        json!(contexts)
    }
}
