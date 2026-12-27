//! Checks IndexedDB, on a page that needs a web server because files have no origin.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;

use sanderling::bench;
use serde_json::{Value, json};

#[test]
fn keeps_records_in_databases() {
    let url = serve();
    let browser = Path::new(env!("CARGO_BIN_EXE_sanderling"));
    // It has no folder, so the databases are in memory, as in private windows.
    let result = bench::measure(browser, &url).unwrap();
    assert_eq!(result.title.as_deref(), Some("database ready"));

    // This one has a folder of its own.
    let text = read_at_the_end(browser, &url);
    // Not `eprintln`, which only a test that fails shows. Says how slow the disk is.
    let _ = writeln!(std::io::stderr(), "{text}");
    assert!(text.contains("database ready"), "{text}");
}

/// Reads the page once it has come to its end. `--read` gives up after a few seconds, and a slow
/// disk needs longer.
fn read_at_the_end(browser: &Path, url: &str) -> String {
    let mut child = Command::new(browser)
        .arg("--mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut answers = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut ask = |method: &str, params: Value| -> String {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        writeln!(input, "{request}").unwrap();
        answers.next().expect("the browser ended").unwrap()
    };
    ask(
        "initialize",
        json!({ "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } }),
    );
    let mut call = |name: &str, arguments: Value| {
        ask("tools/call", json!({ "name": name, "arguments": arguments }))
    };
    call("open", json!({ "url": url }));
    // If the page hangs, it says at what.
    call("wait", json!({ "text": "The end", "seconds": 60 }));
    let text = call("read", json!({}));
    drop(input);
    child.wait().unwrap();
    text
}

fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            thread::spawn(move || {
                let _ = stream.read(&mut [0; 4096]);
                let body = include_bytes!("pages/database.html");
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(body);
            });
        }
    });
    url
}
