//! Checks a script that is one large function, as YouTube Studio and other pages of Google have it.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::thread;

use sanderling::bench;

const PAGE: &str = "<!DOCTYPE html><title>nothing ran</title><script src='/script.js'></script>";

/// A script in the shape that Closure Compiler gives it, with more names than 16 bits can count.
fn script() -> String {
    let count = 70_000;
    let mut script = String::from(
        "this.app = this.app || {}; (function (_) { var window = this; try { var total = 0;\n",
    );
    for i in 0..count {
        writeln!(
            script,
            "_.a{i} = function () {{ return {i} }}; total += _.a{i}();"
        )
        .unwrap();
    }
    let expected: u64 = (0..count).sum();
    write!(
        script,
        "class Late extends Array {{ get last() {{ return this[this.length - 1] }} }}\n\
         let wrong = '';\n\
         try {{ _.nowhere() }} catch (e) {{ wrong = e.name }}\n\
         document.title = [total === {expected}, Object.keys(_).length, _.a69999(), Late.of('x', 'y').last, wrong].join(' ');\n\
         }} catch (e) {{ document.title = 'failed: ' + e }} }}).call(this, this.app);"
    )
    .unwrap();
    script
}

#[test]
fn runs_a_function_with_more_names_than_16_bits_can_count() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let script = script();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = [0; 4096];
            let read = stream.read(&mut request).unwrap_or(0);
            let (kind, body) = if request[..read].starts_with(b"GET /script.js") {
                ("text/javascript", script.as_str())
            } else {
                ("text/html", PAGE)
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let browser = Path::new(env!("CARGO_BIN_EXE_sanderling"));
    assert_eq!(
        bench::measure(browser, &url).unwrap().title.as_deref(),
        Some("true 70000 69999 y TypeError")
    );
}
