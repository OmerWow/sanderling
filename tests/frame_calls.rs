//! Checks that a function runs in the page it was made in when a frame calls it, and the other way
//! round, with the variables and modules that it has there, also after the frame is gone.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::thread;
use std::time::Duration;

use sanderling::bench;
use url::Url;

/// How long the page takes to load at least: longer than its script takes.
const LATE: Duration = Duration::from_secs(3);

#[test]
fn a_function_runs_in_its_own_page() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            thread::spawn(move || {
                let mut request = [0; 4096];
                let length = stream.read(&mut request).unwrap_or(0);
                let is_page = request[..length].starts_with(b"GET / ");
                let (status, body): (_, &[u8]) = if is_page {
                    ("200 OK", include_bytes!("pages/frame_calls.html"))
                } else {
                    thread::sleep(LATE);
                    ("404 Not Found", b"")
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(body);
            });
        }
    });

    let browser = Path::new(env!("CARGO_BIN_EXE_sanderling"));
    let result = bench::measure(browser, &url).unwrap();
    assert_eq!(result.title.as_deref(), Some("frame calls ready"));
}

#[test]
fn a_function_keeps_its_frame() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pages/frame_functions.html");
    let url = Url::from_file_path(page).unwrap();
    let browser = Path::new(env!("CARGO_BIN_EXE_sanderling"));
    let result = bench::measure(browser, url.as_str()).unwrap();
    assert_eq!(result.title.as_deref(), Some("frame functions ready"));
}
