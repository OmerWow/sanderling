//! Checks where lines go that are too long for the space next to a float, as in Gmail's list of
//! messages, where the dash before the preview floats.

use std::path::Path;

use sanderling::bench;
use url::Url;

#[test]
fn lines_that_cannot_wrap_stay_next_to_floats() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pages/lines_beside_floats.html");
    let url = Url::from_file_path(page).unwrap();
    let browser = Path::new(env!("CARGO_BIN_EXE_sanderling"));
    let result = bench::measure(browser, url.as_str()).unwrap();
    assert_eq!(result.title.as_deref(), Some("lines ready"));
}
