//! Checks that going somewhere else, also back, works while a slow server has not answered yet, or
//! answers at that moment. All in one test, because a process can have only one Servo.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    LoadStatus, Preferences, RenderingContext, Servo, ServoBuilder, SoftwareRenderingContext, WebView,
    WebViewBuilder, WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(10);

/// Waits for a picture that never comes.
const HALF: &str = r#"<p id="text">Text</p><img src="/slow"><script>
onload = () => document.title = "loaded";
</script>"#;

/// The title is the path. `slow` never gets an answer.
const LINKS: &str = r#"<a id="slow" href="/slow">a</a><a id="other" href="/other">b</a>"#;

/// Goes on counting in its title, which shows that it still runs.
const COUNTING: &str = r#"<script>
let count = 0;
setInterval(() => document.title = `${location.pathname} ${count++}`, 20);
</script>"#;

/// Asks for a page that takes a while, and is busy when the answer comes. So the answer is only
/// looked at when the page has already been left another way.
const BUSY: &str = r#"<script>
setTimeout(() => {
    location.href = "/late";
    setTimeout(() => {
        document.title = "busy";
        const start = Date.now();
        while (Date.now() - start < 500);
    }, 50);
}, 100);
</script>"#;

/// The same in a frame, which is sent somewhere else while the answer for it waits. That place
/// takes longer, and until then the first page in the frame has to go on.
const FRAMES: &str = r#"<iframe src="/ticking"></iframe><script>
const frame = document.querySelector("iframe");
let ticks = 0;
let isSent = false;
onmessage = event => {
    if (event.data === "tick" && ++ticks === 5) {
        frame.src = "/late";
        setTimeout(() => {
            const start = Date.now();
            while (Date.now() - start < 500);
            frame.src = "/later";
            setTimeout(() => { ticks = 10; isSent = true; }, 300);
        }, 50);
    } else if (event.data === "later") {
        document.title = isSent && ticks > 15 ? "went on" : `stopped after ${ticks}`;
    }
};
</script>"#;

#[derive(Default)]
struct Page {
    titles: RefCell<Vec<String>>,
}

impl WebViewDelegate for Page {
    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        self.titles.borrow_mut().extend(title);
    }
}

fn serve() -> Url {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            thread::spawn(move || answer(stream.unwrap()));
        }
    });
    Url::parse(&url).unwrap()
}

/// Fails when the browser has closed the connection, which is part of the test.
fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let first = lines.next().unwrap_or(Ok(String::new()))?;
    let path = first.split(' ').nth(1).unwrap_or_default().to_owned();
    if path == "/slow" {
        thread::sleep(3 * TIMEOUT);
    }
    let content = match path.as_str() {
        "/counting" => COUNTING,
        "/busy" => BUSY,
        "/half" => HALF,
        "/frames" => FRAMES,
        "/ticking" => "<script>setInterval(() => parent.postMessage('tick', '*'), 20)</script>",
        "/late" => {
            thread::sleep(Duration::from_millis(250));
            COUNTING
        },
        "/later" => {
            thread::sleep(Duration::from_millis(1500));
            "<script>parent.postMessage('later', '*')</script>"
        },
        _ => LINKS,
    };
    let page = format!("<!DOCTYPE html><title>{path}</title>{content}");
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{page}",
        page.len()
    )
}

fn wait_for(servo: &Servo, page: &Page, title: &str) {
    let deadline = Instant::now() + TIMEOUT;
    while page.titles.borrow().last().is_none_or(|last| last != title) {
        assert!(Instant::now() < deadline, "{title}: {:?}", page.titles);
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
}

/// Long enough for a request to be on its way.
fn wait_a_little(servo: &Servo) {
    wait_milliseconds(servo, 300);
}

fn wait_milliseconds(servo: &Servo, milliseconds: u64) {
    let end = Instant::now() + Duration::from_millis(milliseconds);
    while Instant::now() < end {
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn the_latest_navigation_wins() {
    let site = serve();
    let at = |path: &str| site.join(path).unwrap();
    let rendering_context =
        Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(500, 500)).unwrap());
    rendering_context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .preferences(Preferences {
            network_http_proxy_uri: String::new(),
            network_https_proxy_uri: String::new(),
            ..Preferences::default()
        })
        .build();
    let page = Rc::new(Page::default());
    let webview = WebViewBuilder::new(&servo, rendering_context)
        .delegate(page.clone())
        .url(at("start"))
        .build();

    // Links.
    wait_for(&servo, &page, "/start");
    webview.evaluate_javascript("slow.click()", |_| {});
    wait_a_little(&servo);
    webview.evaluate_javascript("other.click()", |_| {});
    wait_for(&servo, &page, "/other");

    // An address that is typed in.
    webview.evaluate_javascript("slow.click()", |_| {});
    wait_a_little(&servo);
    webview.load(at("typed"));
    wait_for(&servo, &page, "/typed");
    webview.load(at("slow"));
    wait_a_little(&servo);
    webview.load(at("again"));
    wait_for(&servo, &page, "/again");
    // The page can have said its title before the browser hears of the new address.
    let deadline = Instant::now() + TIMEOUT;
    while webview.url() != Some(at("again")) {
        assert!(Instant::now() < deadline, "{:?}", webview.url());
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
    assert!(webview.can_go_back());

    // The user stops waiting, and the page that is there goes on.
    webview.load(at("counting"));
    wait_for(&servo, &page, "/counting 3");
    webview.load(at("late"));
    wait_milliseconds(&servo, 50);
    webview.stop_loading();
    page.titles.borrow_mut().clear();
    wait_milliseconds(&servo, 1000);
    let titles = page.titles.take();
    assert!(
        titles.len() > 3 && titles.iter().all(|title| title.starts_with("/counting")),
        "after stopping: {titles:?}"
    );
    assert_eq!(webview.url(), Some(at("counting")));
    // Of a page that is half there, what is there stays.
    webview.load(at("half"));
    wait_for(&servo, &page, "/half");
    wait_a_little(&servo);
    assert_ne!(webview.load_status(), LoadStatus::Complete);
    webview.stop_loading();
    let deadline = Instant::now() + TIMEOUT;
    while webview.load_status() != LoadStatus::Stopped {
        assert!(Instant::now() < deadline, "it goes on loading");
        wait_milliseconds(&servo, 10);
    }
    webview.evaluate_javascript("document.title = text.textContent", |_| {});
    wait_for(&servo, &page, "Text");
    webview.reload();
    wait_for(&servo, &page, "/half");

    // Several at once: the last one counts.
    for path in ["one", "two", "three"] {
        webview.load(at(path));
    }
    wait_for(&servo, &page, "/three");
    wait_a_little(&servo);
    wait_for(&servo, &page, "/three");

    // Going back just before and just after the answer for another page comes. The page that
    // was gone back to has to stay, and to run.
    for milliseconds in [20, 350] {
        webview.load(at("counting"));
        wait_for(&servo, &page, "/counting 3");
        webview.load(at("busy"));
        wait_for(&servo, &page, "busy");
        wait_milliseconds(&servo, milliseconds);
        webview.go_back(1);
        wait_milliseconds(&servo, 1500);
        page.titles.borrow_mut().clear();
        wait_a_little(&servo);
        // On a slow computer it counts slowly.
        let deadline = Instant::now() + TIMEOUT;
        while page.titles.borrow().len() <= 3 && Instant::now() < deadline {
            wait_milliseconds(&servo, 20);
        }
        let titles = page.titles.borrow();
        assert!(
            titles.len() > 3 && titles.iter().all(|title| title.starts_with("/counting")),
            "after {milliseconds} ms: {titles:?}"
        );
        assert_eq!(webview.url(), Some(at("counting")));
    }

    webview.load(at("frames"));
    wait_for(&servo, &page, "went on");
}
