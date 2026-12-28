//! Checks that files leave the memory for the disk when nobody has asked for them in a while.
//! That takes one to two times half a minute.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    GenericCallback, Preferences, ServoBuilder, SoftwareRenderingContext, WebViewBuilder,
};
use servo::profile_traits::mem::MemoryReportResult;
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(100);
const MIB: usize = 1 << 20;
const PAGE: &str = "<script>
  (async () => {
    for (let part = 0; part < 20; part++) await (await fetch(`/${part}`)).arrayBuffer();
    document.title = 'done';
  })();
</script>";

/// Twenty files with 1 MiB each.
fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let first = lines.next().unwrap_or(Ok(String::new()))?;
    let (kind, body) = match first.split(' ').nth(1) {
        Some("/") => ("text/html", PAGE.as_bytes().to_vec()),
        Some(_) => ("text/plain", vec![b'x'; MIB]),
        None => return Ok(()),
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: {kind}\r\nCache-Control: max-age=3600\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)
}

#[test]
fn idle_files_leave_the_memory() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(|| answer(stream));
        }
    });
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(100, 100)).unwrap());
    let folder = std::env::temp_dir().join(format!("sanderling-idle-files-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let servo = ServoBuilder::default()
        .preferences(Preferences {
            network_http_disk_cache: folder.join("cache.sqlite3").to_str().unwrap().into(),
            network_http_proxy_uri: String::new(),
            network_https_proxy_uri: String::new(),
            ..Preferences::default()
        })
        .build();
    let webview = WebViewBuilder::new(&servo, context).url(url).build();
    let deadline = Instant::now() + TIMEOUT;
    let wait = |what: &str, is_done: &dyn Fn() -> bool| {
        while !is_done() {
            assert!(Instant::now() < deadline, "timed out: {what}");
            servo.spin_event_loop();
            thread::sleep(Duration::from_millis(1));
        }
    };
    wait("the page", &|| webview.page_title().as_deref() == Some("done"));

    let kept = || {
        let kept = Arc::new(Mutex::new(None));
        let slot = kept.clone();
        let callback = GenericCallback::new(move |result| {
            let Ok(result) = result else { return };
            let result: MemoryReportResult = result;
            let size = (result.results.iter())
                .flat_map(|process| &process.reports)
                .filter(|report| report.path.first().is_some_and(|name| name == "memory-cache"))
                .map(|report| report.size)
                .sum::<usize>();
            *slot.lock().unwrap() = Some(size);
        })
        .unwrap();
        servo.create_memory_report(callback);
        wait("the report", &|| kept.lock().unwrap().is_some());
        let kept = kept.lock().unwrap().unwrap();
        kept
    };
    let at_first = kept();
    assert!(at_first >= 20 * MIB, "{} MiB", at_first / MIB);
    loop {
        let now = kept();
        if now <= 13 * MIB {
            assert!(now >= 10 * MIB, "{} MiB", now / MIB);
            break;
        }
        let next = Instant::now() + Duration::from_secs(2);
        wait("less memory", &|| Instant::now() > next);
    }
    let _ = std::fs::remove_dir_all(folder);
}
