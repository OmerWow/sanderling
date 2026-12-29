//! Checks grids that use the columns or rows of the grid around them (`subgrid`) against what
//! Chromium does. In lists of gemini.google.com, the bullets were on top of the text.

use std::path::Path;

use sanderling::bench;
use url::Url;

#[test]
fn subgrids_are_laid_out_as_in_chromium() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pages/subgrid.html");
    let url = Url::from_file_path(page).unwrap();
    let browser = Path::new(env!("CARGO_BIN_EXE_sanderling"));
    let result = bench::measure(browser, url.as_str()).unwrap();
    assert_eq!(result.title.as_deref(), Some("subgrid ready"));
}
