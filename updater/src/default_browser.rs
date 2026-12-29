//! What Windows has to know so that the browser can be the default one. All of it is only for the
//! user who has installed it. Which one is the default is up to the user, in the settings of Windows:
//! no program can change that by itself.

use std::path::Path;

use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::Win32::UI::Shell::{
    ASSOCF_IS_PROTOCOL, ASSOCSTR_PROGID, AssocQueryStringW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
    SHChangeNotify, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{Error, HSTRING, PCWSTR, PWSTR, Result, w};

use crate::{NAME, OPEN};
use crate::windows::APP_ID;

/// What Windows calls everything that the browser opens.
const KIND: &str = "SanderlingHTML";
const KIND_KEY: &str = r"Software\Classes\SanderlingHTML";
const CLIENT_KEY: &str = r"Software\Clients\StartMenuInternet\Sanderling";
const APPLICATIONS_KEY: &str = r"Software\RegisteredApplications";

/// What the user has chosen, by scheme.
const CHOICES_KEY: &str =
    r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations";

const SCHEMES: [&str; 2] = ["http", "https"];
const ENDINGS: [&str; 5] = [".htm", ".html", ".shtml", ".xht", ".xhtml"];

/// Puts the browser on the list from which the user chooses the default one.
pub fn register(launcher: &Path) -> Result<()> {
    let program = format!("\"{}\"", launcher.display());
    let open = format!("{program} {OPEN} \"%1\"");
    let icon = format!("{},0", launcher.display());
    let capabilities = format!(r"{CLIENT_KEY}\Capabilities");

    // Links and files.
    set(KIND_KEY, "", "Sanderling Document")?;
    set(KIND_KEY, "URL Protocol", "")?;
    set(KIND_KEY, "AppUserModelId", APP_ID)?;
    set(&format!(r"{KIND_KEY}\DefaultIcon"), "", &icon)?;
    set(&format!(r"{KIND_KEY}\shell\open\command"), "", &open)?;
    let application = format!(r"{KIND_KEY}\Application");
    set(&application, "AppUserModelId", APP_ID)?;
    set(&application, "ApplicationIcon", &icon)?;
    set(&application, "ApplicationName", NAME)?;
    set(&application, "ApplicationCompany", NAME)?;

    // The browser itself.
    set(CLIENT_KEY, "", NAME)?;
    set(&format!(r"{CLIENT_KEY}\DefaultIcon"), "", &icon)?;
    set(&format!(r"{CLIENT_KEY}\shell\open\command"), "", &program)?;
    set(&capabilities, "ApplicationName", NAME)?;
    set(&capabilities, "ApplicationIcon", &icon)?;
    set(
        &capabilities,
        "ApplicationDescription",
        "A fast browser with its own engines, written in Rust.",
    )?;
    set(&format!(r"{capabilities}\StartMenu"), "StartMenuInternet", NAME)?;
    for scheme in SCHEMES {
        set(&format!(r"{capabilities}\URLAssociations"), scheme, KIND)?;
    }
    for ending in ENDINGS {
        set(&format!(r"{capabilities}\FileAssociations"), ending, KIND)?;
        // For "Open with".
        let programs = format!(r"Software\Classes\{ending}\OpenWithProgids");
        set(&programs, KIND, "")?;
    }
    // Last, because Windows looks at the rest from here.
    set(APPLICATIONS_KEY, NAME, &capabilities)?;
    tell_windows();
    Ok(())
}

/// Takes everything out again. Windows asks the user for another browser with the next link.
pub fn unregister() {
    // SAFETY: these take texts only.
    unsafe {
        let _ = RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(APPLICATIONS_KEY),
            &HSTRING::from(NAME),
        );
        for ending in ENDINGS {
            let programs = format!(r"Software\Classes\{ending}\OpenWithProgids");
            let _ = RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(programs),
                &HSTRING::from(KIND),
            );
        }
        for key in [CLIENT_KEY, KIND_KEY] {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key));
        }
    }
    tell_windows();
}

/// Whether links from other programs open here.
pub fn is_default() -> bool {
    SCHEMES.iter().all(|scheme| kind_for(scheme).as_deref() == Some(KIND))
}

/// What opens addresses of this kind now.
fn kind_for(scheme: &str) -> Option<String> {
    let mut text = [0; 260];
    let mut length = text.len() as u32;
    // SAFETY: the place is as long as it says.
    let result = unsafe {
        AssocQueryStringW(
            ASSOCF_IS_PROTOCOL,
            ASSOCSTR_PROGID,
            &HSTRING::from(scheme),
            PCWSTR::null(),
            Some(PWSTR(text.as_mut_ptr())),
            &mut length,
        )
    };
    if result.is_err() {
        // What it looks at, for when it has no answer.
        let choice = format!(r"{CHOICES_KEY}\{scheme}\UserChoice");
        return get(&choice, "ProgId");
    }
    let length = text.iter().position(|letter| *letter == 0)?;
    Some(String::from_utf16_lossy(&text[..length]))
}

/// Opens the settings of Windows where the user makes the browser the default one. Older versions
/// show those for all programs.
pub fn open_windows_settings() -> Result<()> {
    let address = HSTRING::from(format!(
        "ms-settings:defaultapps?registeredAppUser={NAME}"
    ));
    // SAFETY: the texts live until the call is over.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &address,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Anything above this is no error.
    match result.0 as usize > 32 {
        true => Ok(()),
        false => Err(Error::from_thread()),
    }
}

fn set(key: &str, name: &str, value: &str) -> Result<()> {
    let value: Vec<u16> = value.encode_utf16().chain([0]).collect();
    // SAFETY: the length is that of the value, in bytes.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            REG_SZ.0,
            Some(value.as_ptr().cast()),
            size_of_val(value.as_slice()) as u32,
        )
    }
    .ok()
}

fn tell_windows() {
    // SAFETY: says that something has changed, and takes no pointers for that.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// Whether the browser is on the list.
pub fn is_registered() -> bool {
    get(APPLICATIONS_KEY, NAME).is_some()
}

fn get(key: &str, name: &str) -> Option<String> {
    let mut text = [0u16; 260];
    let mut length = size_of_val(&text) as u32;
    // SAFETY: the place is as long as it says, in bytes.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut length),
        )
    };
    result.ok().ok()?;
    let end = text.iter().position(|letter| *letter == 0)?;
    Some(String::from_utf16_lossy(&text[..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Changes the registry of whoever runs it, so only where that does not matter, such as in Wine.
    #[test]
    #[ignore = "changes the registry"]
    fn comes_and_goes() {
        assert!(!is_registered() && !is_default());
        register(Path::new(r"C:\Some folder\sanderling.exe")).unwrap();
        assert!(is_registered());
        let open = format!(r"{KIND_KEY}\shell\open\command");
        assert_eq!(
            get(&open, "").as_deref(),
            Some(r#""C:\Some folder\sanderling.exe" --open "%1""#)
        );
        // Being on the list is not being chosen.
        assert!(!is_default(), "{:?}", kind_for("https"));
        unregister();
        assert!(!is_registered() && get(&open, "").is_none());
    }

    /// The same, and Windows itself does not let programs do what this does.
    #[test]
    #[ignore = "only for Wine, and changes the registry"]
    fn notices_the_choice() {
        for scheme in SCHEMES {
            assert!(!is_default());
            set(&format!(r"{CHOICES_KEY}\{scheme}\UserChoice"), "ProgId", KIND).unwrap();
        }
        assert!(is_default());
        let key = HSTRING::from(CHOICES_KEY);
        // SAFETY: takes texts only.
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &key) };
    }
}
