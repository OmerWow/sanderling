//! Checks that a page which is left takes its unfinished requests and its databases with it.
#![cfg(target_os = "linux")]

use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    Opts, Preferences, RenderingContext, Servo, ServoBuilder, SoftwareRenderingContext, WebView,
    WebViewBuilder, WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(60);

/// Leaves for the next page while two requests are under way.
const PAGE: &str = r#"<!DOCTYPE html><script>
    const number = Number(location.search.slice(1)) || 0;
    const request = indexedDB.open("of page " + number, 1);
    request.onupgradeneeded = () => request.result.createObjectStore("things");
    request.onsuccess = () => {
        document.title = "page " + number;
        if (number % 20 === 19) return;
        fetch("/slow?a" + number);
        fetch("/slow?b" + number);
        setTimeout(() => location.href = "/?" + (number + 1), 20);
    };
</script>"#;

#[derive(Default)]
struct Page {
    title: RefCell<String>,
}

impl WebViewDelegate for Page {
    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        *self.title.borrow_mut() = title.unwrap_or_default();
    }
}

fn serve() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming() {
            // Fails when the browser has closed the connection.
            thread::spawn(move || answer(stream.unwrap()));
        }
    });
    port
}

fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    let mut first = String::new();
    let mut reader = BufReader::new(stream.try_clone()?);
    reader.read_line(&mut first)?;
    let mut lines = reader.lines();
    while !lines.next().unwrap_or(Ok(String::new()))?.is_empty() {}
    if first.contains("/slow") {
        thread::sleep(Duration::from_millis(200));
    }
    let length = PAGE.len();
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/html\r\nContent-Length: {length}\r\n\r\n{PAGE}"
    )
}

fn wait_until(servo: &Servo, what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + TIMEOUT;
    while !done() {
        assert!(Instant::now() < deadline, "timed out: {what}");
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
}

/// How many sockets this process has open, and the files of which databases.
fn open_files() -> (usize, usize) {
    let files: Vec<String> = fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter_map(|file| fs::read_link(file.ok()?.path()).ok())
        .map(|file| file.to_string_lossy().into_owned())
        .collect();
    let sockets = files.iter().filter(|file| file.starts_with("socket:"));
    let databases: HashSet<_> = files
        .iter()
        .filter(|file| file.ends_with("indexeddb.sqlite"))
        .collect();
    (sockets.count(), databases.len())
}

#[test]
fn nothing_of_left_pages_stays_open() {
    // SAFETY: no other thread is running yet that reads it.
    unsafe {
        std::env::set_var(
            "SANDERLING_CONTENT_PROGRAM",
            env!("CARGO_BIN_EXE_sanderling"),
        );
    }
    let folder = std::env::temp_dir().join(format!("sanderling-left-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let port = serve();
    servo::KEEPS_SPARE_PROCESS.store(true, Ordering::Relaxed);
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(300, 200)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .opts(Opts {
            config_dir: Some(folder.clone()),
            ..Opts::default()
        })
        .preferences(Preferences {
            network_http_proxy_uri: String::new(),
            network_https_proxy_uri: String::new(),
            dom_indexeddb_enabled: true,
            ..Preferences::default()
        })
        .build();
    let page = Rc::new(Page::default());
    let view = WebViewBuilder::new(&servo, context)
        .delegate(page.clone())
        .url(Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap())
        .build();

    let after = |number: u32| {
        wait_until(&servo, "the last page", || {
            *page.title.borrow() == format!("page {number}")
        });
        // The slow answers of the pages before come in the meantime.
        let start = Instant::now();
        wait_until(&servo, "the answers", || {
            start.elapsed() > Duration::from_secs(1)
        });
        open_files()
    };
    let (sockets_before, _) = after(19);
    view.load(Url::parse(&format!("http://127.0.0.1:{port}/?20")).unwrap());
    let (sockets, databases) = after(39);
    assert!(
        sockets < sockets_before + 15,
        "{sockets_before} sockets after 20 pages, {sockets} after 40"
    );
    // The page itself, the one kept for Back, and some that nobody uses.
    assert!(databases >= 1 && databases <= 12, "{databases} databases are open");

    let _ = fs::remove_dir_all(folder);
}
