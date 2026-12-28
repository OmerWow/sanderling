//! Checks the widths of tables with `table-layout: fixed` in parents that are as wide as their
//! content against those of Chrome. The calendar of HubSpot's booking pages was one column wide.

use std::path::Path;

use sanderling::bench;
use url::Url;

#[test]
fn fixed_tables_are_as_wide_as_in_chrome() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pages/fixed_tables.html");
    let url = Url::from_file_path(page).unwrap();
    let browser = Path::new(env!("CARGO_BIN_EXE_sanderling"));
    let result = bench::measure(browser, url.as_str()).unwrap();
    assert_eq!(result.title.as_deref(), Some("tables ready"));
}
