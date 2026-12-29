//! `chrome.proxy`: which proxy an extension wants. The one that was added last gets its way, as in
//! Chrome. What to do with it is in [`crate::proxy`].

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use super::manifest::Extension;
use super::{Extensions, Installed};
use crate::proxy::{Proxies, Settings, keep};

/// In the folder for extensions' data. Private windows read it, where no extensions run.
pub const FILE: &str = "proxy.json";

const PERMISSION: &str = "proxy";

#[derive(Default)]
pub struct Choices {
    proxies: Option<Proxies>,
    /// By the extension's id, as the extension has said it. None until the file has been read.
    wanted: Option<BTreeMap<String, Value>>,
    /// The id of the extension whose choice counts.
    active: Option<String>,
    /// Whether extensions have come or gone.
    pub is_stale: bool,
}

impl Choices {
    fn wanted(&mut self, folder: &Path) -> &mut BTreeMap<String, Value> {
        self.wanted.get_or_insert_with(|| {
            let file = std::fs::read(folder.join(FILE)).ok();
            let file = file.and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
            file.and_then(|mut file| serde_json::from_value(file["extensions"].take()).ok())
                .unwrap_or_default()
        })
    }

    fn active_value(&self) -> Option<&Value> {
        self.wanted.as_ref()?.get(self.active.as_ref()?)
    }
}

impl Extensions {
    /// Lets extensions choose the proxy from now on.
    pub fn set_proxies(&self, proxies: Proxies) {
        self.proxy_choices.borrow_mut().proxies = Some(proxies);
        self.use_proxy_choice(true);
    }

    /// Carries out `chrome.proxy.settings.{name}`.
    pub(super) fn call_proxy(
        &self,
        extension: &Extension,
        name: &str,
        details: &Value,
    ) -> Result<Option<Value>, String> {
        if !extension.has_permission(PERMISSION) {
            return Err("The extension does not have the permission for this.".into());
        }
        let folder = &self.storage_folder;
        match name {
            "get" => {
                self.use_proxy_choice(false);
                return Ok(Some(self.describe_proxy(extension)));
            }
            "set" | "clear" => {}
            _ => return Err(format!("There is no chrome.proxy.settings.{name}.")),
        }
        if let Some(scope) = details["scope"].as_str()
            && scope != "regular"
        {
            // Private windows do as the normal ones.
            return Err("You do not have permission to access incognito preferences.".into());
        }
        let mut choices = self.proxy_choices.borrow_mut();
        let wanted = choices.wanted(folder);
        let has_changed = if name == "set" {
            let value = without_nulls(&details["value"]);
            Settings::from_extension(&value)?;
            wanted.insert(extension.id.clone(), value.clone()) != Some(value)
        } else {
            wanted.remove(&extension.id).is_some()
        };
        drop(choices);
        if has_changed {
            self.use_proxy_choice(true);
        }
        Ok(None)
    }

    /// `ChromeSettingGetResult`.
    fn describe_proxy(&self, extension: &Extension) -> Value {
        let choices = self.proxy_choices.borrow();
        let value = choices.active_value().cloned();
        let all = self.all();
        let place = |id: &str| all.iter().position(|it| it.extension.id == id);
        let level = match &choices.active {
            Some(active) if *active == extension.id => "controlled_by_this_extension",
            Some(active) if place(active) > place(&extension.id) => {
                "controlled_by_other_extensions"
            }
            _ => "controllable_by_this_extension",
        };
        json!({
            "value": value.unwrap_or_else(|| json!({ "mode": "system" })),
            "levelOfControl": level,
        })
    }

    /// Finds out whose choice counts now. `has_changed` is for when a choice is another one.
    fn use_proxy_choice(&self, has_changed: bool) {
        let mut choices = self.proxy_choices.borrow_mut();
        if !std::mem::take(&mut choices.is_stale) && !has_changed {
            return;
        }
        let all = self.all();
        let can_choose = |it: &&std::rc::Rc<Installed>| it.extension.has_permission(PERMISSION);
        // Most have no such extension, and then there is nothing to read or write.
        let was_active = choices.active.is_some();
        if !all.iter().any(|it| can_choose(&it)) && !was_active && choices.wanted.is_none() {
            let is_kept = self.storage_folder.join(FILE).exists();
            if !is_kept || crate::is_private() {
                return;
            }
        }
        let wanted = choices.wanted(&self.storage_folder);
        let active = all.iter().rev().filter(can_choose).find_map(|it| {
            let id = &it.extension.id;
            // One that an older version has taken may be wrong for this one.
            let settings = Settings::from_extension(wanted.get(id)?).ok()?;
            Some((id.clone(), settings))
        });
        let (active, settings) = active.unzip();
        let is_other = active != choices.active;
        if !is_other && !has_changed {
            return;
        }
        choices.active = active;
        if let Some(proxies) = &choices.proxies {
            proxies.set_chosen(settings.flatten());
        }
        if !crate::is_private() {
            let all = json!({ "active": choices.active_value(), "extensions": choices.wanted });
            if let Err(error) = keep(&self.storage_folder.join(FILE), &all) {
                eprintln!("sanderling: the choice of a proxy could not be saved: {error}");
            }
        }
        drop(choices);
        for installed in all.iter().filter(can_choose) {
            let args = json!([self.describe_proxy(&installed.extension)]).to_string();
            installed.fire(self, "proxy.onChange", &args);
        }
    }

    pub(super) fn pass_on_proxies(&self) {
        self.use_proxy_choice(false);
        let proxies = self.proxy_choices.borrow().proxies.clone();
        let Some(proxies) = proxies else {
            return;
        };
        for server in proxies.take_failed() {
            let args = json!([{
                "fatal": true,
                "error": "net::ERR_PROXY_CONNECTION_FAILED",
                "details": server.to_string(),
            }]);
            for installed in self.all().iter() {
                if installed.extension.has_permission(PERMISSION) {
                    installed.fire(self, "proxy.onProxyError", &args.to_string());
                }
            }
        }
    }

    /// For an extension that has been removed.
    pub(super) fn forget_proxy(&self, id: &str) {
        let mut choices = self.proxy_choices.borrow_mut();
        if choices.wanted(&self.storage_folder).remove(id).is_some() {
            drop(choices);
            self.use_proxy_choice(true);
        }
    }
}

/// Scripts write null for what they leave out.
fn without_nulls(value: &Value) -> Value {
    match value {
        Value::Object(fields) => fields
            .iter()
            .filter(|(_, value)| !value.is_null())
            .map(|(name, value)| (name.clone(), without_nulls(value)))
            .collect(),
        other => other.clone(),
    }
}
