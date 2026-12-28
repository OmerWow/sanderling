//! Checks that the parts of a film do not stay in memory once the page has them, but other files do.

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

const TIMEOUT: Duration = Duration::from_secs(20);
const MIB: usize = 1 << 20;
const PAGE: &str = "<script>
  (async () => {
    for (const kind of ['text', 'video']) {
      for (let part = 0; part < 10; part++) {
        await (await fetch(`/${kind}/${part}`)).arrayBuffer();
      }
    }
    document.title = 'done';
  })();
</script>";

/// Ten files of text with 1 MiB each, and ten parts of a film with 4 MiB.
fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let first = lines.next().unwrap_or(Ok(String::new()))?;
    let (kind, body) = match first.split(' ').nth(1) {
        Some("/") => ("text/html", PAGE.as_bytes().to_vec()),
        Some(path) if path.starts_with("/text") => ("text/plain", vec![b'x'; MIB]),
        Some(_) => ("video/mp4", vec![0; 4 * MIB]),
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
fn film_parts_leave_the_memory() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(|| answer(stream));
        }
    });
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(100, 100)).unwrap());
    let servo = ServoBuilder::default()
        .preferences(Preferences {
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
    // The text, and at most two rounds of 8 MiB of the film.
    assert!((10 * MIB..27 * MIB).contains(&kept), "{} MiB", kept / MIB);
}
