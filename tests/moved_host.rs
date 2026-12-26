//! Checks that a site cannot get into the local network with a page that the disk has kept since the
//! last start, while its name has moved to a device there ("DNS rebinding"). Each start is a process
//! of its own, because a process can have only one Servo.
//!
//! This changes `/etc/hosts`, and needs an address of the internet on this computer, so run it only
//! in a container: `ip addr add 8.8.4.4/32 dev lo`, then
//! `cargo test --release --test moved_host -- --ignored`.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sanderling::extensions::Extensions;
use servo::{Preferences, ServoBuilder, SoftwareRenderingContext, WebViewBuilder};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(20);
const PAGE: &str = "SANDERLING_TEST_PAGE";
const CACHE: &str = "SANDERLING_TEST_CACHE";
const TITLE: &str = "SANDERLING_TEST_TITLE";
const HOSTS: &str = "/etc/hosts";

/// Asks its host for something that is not in the cache.
const SITE: &str = "<!DOCTYPE html><script>
fetch('/data?' + Math.random()).then(answer => answer.text(), () => 'refused').then(text => document.title = text);
</script>";

type Log = Arc<Mutex<Vec<String>>>;

fn answer(mut stream: TcpStream, page: &str, data: &str, log: &Log) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let first = lines.next().unwrap_or(Ok(String::new()))?;
    let Some(path) = first.split(' ').nth(1) else {
        return Ok(());
    };
    log.lock().unwrap().push(path.to_owned());
    let body = if path == "/" { page } else { data };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/html\r\nCache-Control: max-age=3600\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

fn serve(listener: TcpListener, page: &'static str, data: &'static str) -> Log {
    let log = Log::default();
    let copy = log.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            // Fails when the browser closes the connection early.
            let _ = answer(stream.unwrap(), page, data, &log);
        }
    });
    copy
}

/// What the other processes do: open the page and close the browser.
fn open_page(page: &str, cache: &str, title: &str) {
    let extensions = Extensions::new(Path::new(cache).with_extension("data"), "en-US".to_owned());
    extensions.set_local_network(&[], &[]);
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(100, 100)).unwrap());
    let servo = ServoBuilder::default()
        .preferences(Preferences {
            network_http_proxy_uri: String::new(),
            network_https_proxy_uri: String::new(),
            network_http_disk_cache: cache.to_owned(),
            network_http_disk_cache_size: 1 << 20,
            ..Preferences::default()
        })
        .build();
    let webview = WebViewBuilder::new(&servo, context)
        .url(Url::parse(page).unwrap())
        .build();
    let deadline = Instant::now() + TIMEOUT;
    while webview.page_title().as_deref() != Some(title) {
        assert!(Instant::now() < deadline, "{title}: {:?}", webview.page_title());
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
    servo.network_manager().store_http_cache_to_disk();
}

#[test]
#[ignore = "changes /etc/hosts"]
fn a_kept_page_stays_out_of_the_local_network() {
    if let Ok(page) = std::env::var(PAGE) {
        return open_page(
            &page,
            &std::env::var(CACHE).unwrap(),
            &std::env::var(TITLE).unwrap(),
        );
    }
    let site = TcpListener::bind("8.8.4.4:0").expect("see the start of this file");
    let port = site.local_addr().unwrap().port();
    let device = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let site = serve(site, SITE, "from the site");
    let device = serve(device, "<!DOCTYPE html><title>device</title>", "secret");
    let cache = std::env::temp_dir().join(format!("sanderling-moved-{port}.sqlite3"));
    let hosts = std::fs::read_to_string(HOSTS).unwrap();
    let run = |address: &str, title: &str| {
        std::fs::write(HOSTS, format!("{hosts}\n{address} moved.example\n")).unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .arg("--ignored")
            .env(PAGE, format!("http://moved.example:{port}/"))
            .env(CACHE, &cache)
            .env(TITLE, title)
            .status();
        std::fs::write(HOSTS, &hosts).unwrap();
        assert!(status.unwrap().success(), "{title}");
    };
    let paths = |log: &Log| std::mem::take(&mut *log.lock().unwrap());

    run("8.8.4.4", "from the site");
    assert_eq!(paths(&site)[0], "/");
    // The page is still the one of the site, but its name leads to a device now.
    run("127.0.0.1", "refused");
    assert_eq!((paths(&site), paths(&device)), (vec![], vec![]));
    // A host that really moved works after another start.
    run("127.0.0.1", "device");
    assert_eq!(paths(&device)[0], "/");
}
