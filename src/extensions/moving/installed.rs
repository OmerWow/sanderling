//! Finds the extensions of a profile of Chrome or Brave in the settings that these keep.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::library::is_id;
use super::super::manifest::{Access, Extension};
use super::Error;

/// Where an extension is from, as numbers in the settings. The others belong to the browser.
const FROM_STORE: i64 = 1;
const FROM_OTHER_PROGRAMS: [i64; 3] = [2, 3, 6];
const UNPACKED: i64 = 4;
const FROM_POLICIES: [i64; 2] = [7, 9];
const FROM_COMMAND_LINE: i64 = 8;

/// Why an extension is off: the user has switched it off.
const BY_USER: i64 = 1;
/// The browser does not run extensions of this kind any more.
const TOO_OLD: i64 = 1 << 23;
/// The mark of extensions that turned out to be malicious.
const MALWARE: i64 = 1;

/// An extension in another browser.
pub struct Installed {
    pub id: String,
    /// Its files, with the manifest.
    pub folder: PathBuf,
    /// Whether the other browser has checked that the files are from the owner of the id.
    pub is_signed: bool,
    pub is_on: bool,
    /// Whether the user has switched it off, and not the browser.
    pub is_off_by_user: bool,
    pub is_too_old: bool,
    pub is_malware: bool,
    /// Whether it may only use some of the sites that it asks for.
    pub is_limited: bool,
    /// What it may do there now.
    pub access: Access,
    /// The files with rules for requests that are in use, counted from 1. None if it has never
    /// changed them.
    pub rule_files: Option<Vec<usize>>,
    /// Rules from those files that are switched off.
    pub disabled_rules: Vec<(usize, Value)>,
    pub shows_count: bool,
}

/// All extensions that the user has in a profile, without the browser's own ones.
pub fn find(profile: &Path) -> Result<Vec<Installed>, Error> {
    // Which of them has the list depends on the system.
    let settings: Vec<_> = ["Secure Preferences", "Preferences"]
        .into_iter()
        .map(|name| super::read_json(&profile.join(name)))
        .collect::<Result<_, _>>()?;
    let mut found: Vec<Installed> = Vec::new();
    for settings in &settings {
        let all = settings["extensions"]["settings"].as_object();
        for (id, about) in all.into_iter().flatten() {
            if is_id(id)
                && !found.iter().any(|it| it.id == *id)
                && let Some(installed) = Installed::read(profile, id, about)
            {
                found.push(installed);
            }
        }
    }
    Ok(found)
}

impl Installed {
    fn read(profile: &Path, id: &str, about: &Value) -> Option<Self> {
        let place = about["location"].as_i64()?;
        let is_unpacked = matches!(place, UNPACKED | FROM_COMMAND_LINE);
        let is_users = is_unpacked
            || place == FROM_STORE
            || FROM_OTHER_PROGRAMS.contains(&place)
            || FROM_POLICIES.contains(&place);
        if !is_users || about["was_installed_by_default"] == true {
            return None;
        }
        let folder = match about["path"].as_str() {
            Some(path) if is_unpacked => PathBuf::from(path),
            path => program(&profile.join("Extensions"), id, path)?,
        };
        let reasons = match &about["disable_reasons"] {
            Value::Array(reasons) => reasons.iter().filter_map(Value::as_i64).collect(),
            // Older versions add them up.
            Value::Number(sum) => {
                let sum = sum.as_i64().unwrap_or_default();
                (0..63)
                    .map(|bit| 1 << bit)
                    .filter(|it| sum & it != 0)
                    .collect()
            }
            _ => Vec::new(),
        };
        let access = &about["active_permissions"];
        let mut origins = strings(&access["explicit_host"]);
        origins.extend(strings(&access["scriptable_host"]));
        let numbers = |value: &Value| -> Option<Vec<usize>> {
            let numbers = value.as_array()?.iter().filter_map(Value::as_u64);
            numbers.map(|number| usize::try_from(number).ok()).collect()
        };
        let disabled = &about["dnr_static_ruleset"]["dnr_disabled_static_rule_ids"];
        let disabled = disabled.as_object().into_iter().flatten();
        Some(Self {
            id: id.to_owned(),
            folder,
            is_signed: !is_unpacked,
            is_on: reasons.is_empty() && about["state"].as_i64() != Some(0),
            is_off_by_user: reasons.contains(&BY_USER)
                || reasons.is_empty() && about["state"].as_i64() == Some(0),
            is_too_old: reasons.contains(&TOO_OLD),
            is_malware: about["blacklist_state"].as_i64() == Some(MALWARE)
                || about["omaha_blocklist_state"].as_i64() == Some(MALWARE),
            is_limited: about["withholding_permissions"] == true,
            access: Access {
                permissions: strings(&access["api"]),
                origins,
            },
            rule_files: numbers(&about["dnr_enabled_ruleset_ids"]),
            disabled_rules: disabled
                .filter_map(|(file, rules)| Some((file.parse().ok()?, rules.clone())))
                .collect(),
            shows_count: about["dnr_use_action_count_as_badge_text"] == true,
        })
    }

    /// What `rulesets.rs` keeps about the rules for requests. None if the extension has none.
    pub fn rules(&self, profile: &Path, extension: &Extension) -> Result<Option<Value>, Error> {
        let added = profile.join("DNR Extension Rules").join(&self.id);
        let mut added = super::read_json(&added.join("rules.json"))?;
        if !added.is_array() {
            added = json!([]);
        }
        if self.rule_files.is_none() && added == json!([]) && self.disabled_rules.is_empty() {
            return Ok(None);
        }
        let name = |number: usize| extension.rule_files.get(number.checked_sub(1)?);
        let enabled: Vec<_> = match &self.rule_files {
            Some(numbers) => numbers.iter().filter_map(|&number| name(number)).collect(),
            None => extension
                .rule_files
                .iter()
                .filter(|file| file.enabled)
                .collect(),
        };
        let mut enabled: Vec<_> = enabled.into_iter().map(|file| &file.id).collect();
        enabled.sort();
        let disabled = self.disabled_rules.iter();
        let disabled: serde_json::Map<_, _> = disabled
            .filter_map(|(number, rules)| Some((name(*number)?.id.clone(), rules.clone())))
            .collect();
        Ok(Some(json!({
            "version": extension.version,
            "enabled": enabled,
            "disabled": disabled,
            "dynamic": added,
            "shows_count": self.shows_count,
        })))
    }
}

/// The folder of the version that is in use, or else of the newest one. `path` comes from a file,
/// and must not lead out of the folder for programs.
fn program(programs: &Path, id: &str, path: Option<&str>) -> Option<PathBuf> {
    let folder = programs.join(id);
    let version = path.and_then(|path| path.strip_prefix(id)?.strip_prefix(['/', '\\']));
    let is_name =
        |name: &&str| !name.contains(['/', '\\', ':']) && !matches!(*name, "" | "." | "..");
    if let Some(version) = version.filter(is_name)
        && folder.join(version).join("manifest.json").is_file()
    {
        return Some(folder.join(version));
    }
    let versions = fs::read_dir(&folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path());
    versions
        .filter(|path| path.join("manifest.json").is_file())
        .max_by_key(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let numbers = name.split(['.', '_']).map(|part| part.parse().unwrap_or(0));
            numbers.collect::<Vec<u64>>()
        })
}

fn strings(list: &Value) -> Vec<String> {
    let list = list.as_array().into_iter().flatten();
    list.filter_map(|item| item.as_str().map(str::to_owned))
        .collect()
}
