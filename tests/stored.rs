//! Checks that a page sees each change of what it has stored at once, although what it has read is
//! kept for the rest of a task.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::thread;

use sanderling::bench;

const PAGE: &str = r#"<!DOCTYPE html><title>loading</title><body><script>
const failures = [];
const expect = (what, get, expected) => {
    // Twice, because the second answer is a kept one.
    for (const found of [get(), get()]) {
        if (String(found) !== String(expected)) failures.push(`${what}: ${found}`);
    }
};
const all = (storage) => {
    let found = "";
    for (let i = 0; i < storage.length; i++) {
        found += `${storage.key(i)}=${storage.getItem(storage.key(i))} `;
    }
    return found.trim();
};
function check(storage) {
    expect("empty", () => all(storage), "");
    expect("missing", () => storage.getItem("b"), null);
    storage.setItem("b", 1);
    expect("set", () => storage.getItem("b"), 1);
    expect("one", () => all(storage), "b=1");
    storage.a = "2";
    storage.é = "3";
    storage["c"] = "";
    expect("sorted", () => all(storage), "a=2 b=1 c= é=3");
    expect("names", () => Object.keys(storage), "a,b,c,é");
    expect("property", () => storage.a, 2);
    expect("has", () => "a" in storage, true);
    expect("has not", () => "z" in storage, false);
    expect("no property", () => storage.z, undefined);
    storage.b = "1";
    storage.b = "4";
    expect("changed", () => all(storage), "a=2 b=4 c= é=3");
    storage.removeItem("a");
    storage.removeItem("z");
    delete storage.c;
    expect("removed", () => all(storage), "b=4 é=3");
    expect("removed item", () => storage.getItem("a"), null);
    try {
        storage.setItem("b", "x".repeat(6 << 20));
        failures.push("no limit");
    } catch (error) {
        if (error.name !== "QuotaExceededError") failures.push(error.name);
    }
    expect("after too much", () => storage.b, 4);
    storage["\0z"] = 8;
    expect("strange name", () => JSON.stringify(Object.keys(storage)), '["\\u0000z","b","é"]');
    storage.clear();
    expect("cleared", () => all(storage), "");
    expect("cleared item", () => storage.getItem("b"), null);
    storage.setItem("b", 5);
    expect("set again", () => all(storage), "b=5");
}
addEventListener("load", async () => {
    check(localStorage);
    check(sessionStorage);

    const frame = document.createElement("iframe");
    frame.src = "/frame";
    await new Promise(done => {
        frame.onload = done;
        document.body.append(frame);
    });
    const other = frame.contentWindow.localStorage;
    expect("before the frame", () => all(localStorage), "b=5");
    expect("seen in the frame", () => all(other), "b=5");
    const told = new Promise(done => frame.contentWindow.addEventListener("storage", done));
    other.setItem("b", 6);
    other.setItem("f", 7);
    expect("set by the frame", () => all(localStorage), "b=6 f=7");
    localStorage.removeItem("f");
    expect("removed for the frame", () => all(other), "b=6");
    const event = await told;
    expect("event", () => `${event.key} ${event.oldValue} ${event.newValue}`, "f 7 null");
    document.title = failures.join(" | ") || "storage ready";
});
</script>"#;

fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let first = lines.next().unwrap_or(Ok(String::new()))?;
    for line in lines {
        if line?.is_empty() {
            break;
        }
    }
    let name = first
        .split(' ')
        .nth(1)
        .unwrap_or_default()
        .trim_start_matches('/');
    let page = if name == "page" { PAGE } else { "" };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\r\n{page}",
        page.len()
    )
}

#[test]
fn pages_see_what_they_stored_at_once() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/page", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            // Fails when the browser closes the connection early.
            thread::spawn(move || stream.and_then(answer));
        }
    });
    let browser = Path::new(env!("CARGO_BIN_EXE_sanderling"));
    let result = bench::measure(browser, &url).unwrap();
    assert_eq!(result.title.as_deref(), Some("storage ready"));
}
