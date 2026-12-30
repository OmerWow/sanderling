//! Checks what the newest JavaScript has where it depends on the browser: modules, realms of frames and time zones.

use std::path::Path;

use sanderling::bench;
use url::Url;

#[test]
fn pages_have_the_newest_language() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pages/language.html");
    let url = Url::from_file_path(page).unwrap();
    let browser = Path::new(env!("CARGO_BIN_EXE_sanderling"));
    let result = bench::measure(browser, url.as_str()).unwrap();
    assert_eq!(result.title.as_deref(), Some("language ready"));
}
