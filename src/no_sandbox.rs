//! What the user and agents are told when the sandbox does not work here. No page opens then.

use crate::{browser, settings};

pub const HEADING: &str = "Web pages cannot open safely here";

/// Why the engine could not lock in the process of a page, if that is what went wrong last.
pub fn reason() -> Option<String> {
    servo::NO_SANDBOX.lock().ok()?.clone()
}

pub fn lines(reason: &str) -> [String; 4] {
    let settings = browser::data_folder()
        .map(|folder| folder.join(settings::FILE).display().to_string())
        .unwrap_or_else(|_| settings::FILE.into());
    [
        "Pages run in a sandbox, so that a harmful one cannot reach your files.".into(),
        format!("This system did not allow it: {reason}."),
        "To open pages without it, which is less safe, close Sanderling and put".into(),
        format!("\"sandbox\": false into {settings}"),
    ]
}
