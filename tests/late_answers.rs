//! Checks what happens when a page asks for another address before the browser has said whether it
//! may go to the last one: each answer counts for its own address, and the newest allowed one wins.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    LoadStatus, NavigationRequest, Preferences, RenderingContext, Servo, ServoBuilder,
    SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(20);

/// Keeps the questions of the page, to answer them later.
#[derive(Default)]
struct Page {
    questions: RefCell<Vec<NavigationRequest>>,
}

impl WebViewDelegate for Page {
    fn request_navigation(&self, _: WebView, request: NavigationRequest) {
        self.questions.borrow_mut().push(request);
    }
}

fn answer(mut stream: TcpStream, asked: &Mutex<Vec<String>>) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let Some(first) = lines.next().transpose()? else {
        return Ok(());
    };
    let path = first.split(' ').nth(1).unwrap_or_default().to_owned();
    while !lines.next().unwrap_or(Ok(String::new()))?.is_empty() {}
    asked.lock().unwrap().push(path);
    let page = "<!DOCTYPE html><title>page</title>";
    let length = page.len();
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/html\r\nContent-Length: {length}\r\n\r\n{page}"
    )
}

struct Browser {
    servo: Servo,
    context: Rc<dyn RenderingContext>,
    site: Url,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Browser {
    fn wait_until(&self, what: &str, done: impl Fn() -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        while !done() {
            assert!(Instant::now() < deadline, "timed out: {what}");
            self.servo.spin_event_loop();
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// Long enough for a page to come that should not.
    fn wait_a_little(&self) {
        let end = Instant::now() + Duration::from_millis(300);
        while Instant::now() < end {
            self.servo.spin_event_loop();
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn at(&self, path: &str) -> Url {
        self.site.join(path).unwrap()
    }

    /// Opens a page that asks for each of these addresses, and gives the questions in this order.
    fn open(&self, paths: &[&str]) -> (WebView, Rc<Page>, Vec<NavigationRequest>) {
        let page = Rc::new(Page::default());
        let view = WebViewBuilder::new(&self.servo, self.context.clone())
            .delegate(page.clone())
            .url(self.at("start"))
            .build();
        self.wait_until("the start", || view.load_status() == LoadStatus::Complete);
        for (index, path) in paths.iter().enumerate() {
            view.evaluate_javascript(format!("location.href = '{path}'; 0"), |_| {});
            self.wait_until(path, || page.questions.borrow().len() > index);
        }
        let questions = page.questions.take();
        let urls: Vec<_> = questions
            .iter()
            .map(|question| question.url.path())
            .collect();
        assert_eq!(urls, paths);
        (view, page, questions)
    }

    /// The tab ends up there, and stays.
    fn arrives(&self, view: &WebView, path: &str) {
        let url = self.at(path);
        self.wait_until(path, || view.url().as_ref() == Some(&url));
        self.wait_a_little();
        assert_eq!(view.url(), Some(url));
    }

    fn was_asked(&self, path: &str) -> bool {
        self.asked.lock().unwrap().iter().any(|asked| asked == path)
    }
}

#[test]
fn each_answer_counts_for_its_own_address() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let site = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let log = log.clone();
            thread::spawn(move || answer(stream.unwrap(), &log));
        }
    });
    let browser = Browser {
        servo: ServoBuilder::default()
            .preferences(Preferences {
                network_http_proxy_uri: String::new(),
                ..Preferences::default()
            })
            .build(),
        context: Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(300, 200)).unwrap()),
        site,
        asked,
    };

    // The second is not lost, and wins.
    let (view, _page, questions) = browser.open(&["/a1", "/a2"]);
    for question in questions {
        question.allow();
    }
    browser.arrives(&view, "/a2");

    // A yes to the first is none to the second, which may still be refused.
    let (view, _page, mut questions) = browser.open(&["/b1", "/b2"]);
    questions.remove(0).allow();
    browser.arrives(&view, "/b1");
    questions.remove(0).deny();
    browser.arrives(&view, "/b1");
    assert!(!browser.was_asked("/b2"));

    // The same if it is refused first. The first address is still good then.
    let (view, _page, mut questions) = browser.open(&["/c1", "/c2"]);
    questions.remove(1).deny();
    browser.wait_a_little();
    assert!(!browser.was_asked("/c1") && !browser.was_asked("/c2"));
    questions.remove(0).allow();
    browser.arrives(&view, "/c1");
    assert!(!browser.was_asked("/c2"));

    // A no to the first is none to the second.
    let (view, _page, mut questions) = browser.open(&["/d1", "/d2"]);
    questions.remove(0).deny();
    questions.remove(0).allow();
    browser.arrives(&view, "/d2");
    assert!(!browser.was_asked("/d1"));

    // The answers come in the wrong order: a late yes does not go back to the first.
    let (view, _page, mut questions) = browser.open(&["/e1", "/e2"]);
    questions.remove(1).allow();
    questions.remove(0).allow();
    browser.arrives(&view, "/e2");
    assert!(!browser.was_asked("/e1"));

    // What the user does in the meantime is newer: going elsewhere, and stopping.
    let (view, _page, mut questions) = browser.open(&["/f1"]);
    view.load(browser.at("/typed"));
    questions.remove(0).allow();
    browser.arrives(&view, "/typed");
    assert!(!browser.was_asked("/f1"));
    let (view, _page, mut questions) = browser.open(&["/g1"]);
    view.stop_loading();
    questions.remove(0).allow();
    browser.arrives(&view, "/start");
    assert!(!browser.was_asked("/g1"));

    // A page that asks without end loses the oldest questions, whose answers do nothing.
    let paths: Vec<_> = (0..12).map(|number| format!("/h{number}")).collect();
    let paths: Vec<_> = paths.iter().map(String::as_str).collect();
    let (view, _page, mut questions) = browser.open(&paths);
    questions.remove(0).allow();
    browser.arrives(&view, "/start");
    questions.pop().unwrap().allow();
    browser.arrives(&view, "/h11");
    for question in questions {
        question.allow();
    }
    browser.arrives(&view, "/h11");
    let asked = browser.asked.lock().unwrap();
    assert_eq!(
        asked.iter().filter(|path| path.starts_with("/h")).count(),
        1
    );
}
