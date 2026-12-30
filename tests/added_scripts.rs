//! Checks which scripts run on a page with a strict policy, as YouTube Studio and other pages of
//! Google have it.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::thread;

use sanderling::bench;

const POLICIES: &str = "Content-Security-Policy: script-src 'nonce-abc' 'unsafe-inline' \
    'wasm-unsafe-eval' 'strict-dynamic' https: http:\r\n\
    Content-Security-Policy: require-trusted-types-for 'script'\r\n";

/// Without 'strict-dynamic', only the nonce counts.
const NONCE_ONLY: &str = "Content-Security-Policy: script-src 'nonce-abc'\r\n";

const PAGE: &str = include_str!("pages/added_scripts.html");

fn title_with(policies: &'static str) -> Option<String> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let _ = stream.read(&mut [0; 4096]);
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                 {policies}Connection: close\r\n\r\n{PAGE}",
                PAGE.len()
            );
        }
    });
    let browser = Path::new(env!("CARGO_BIN_EXE_sanderling"));
    bench::measure(browser, &url).unwrap().title
}

#[test]
fn runs_the_scripts_that_a_trusted_script_adds() {
    assert_eq!(
        title_with(POLICIES).as_deref(),
        Some("nonce plain textContent")
    );
}

#[test]
fn needs_the_nonce_without_strict_dynamic() {
    assert_eq!(title_with(NONCE_ONLY).as_deref(), Some("nonce"));
}
