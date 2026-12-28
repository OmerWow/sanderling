//! Checks how long a tab keeps the page that it has left: going back is instant at first, later the
//! page is loaded again and scrolled to where it was, and what was typed is never lost.

use std::cell::{Cell, RefCell};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    Code, DevicePoint, InputEvent, InputEventId, InputEventResult, Key, KeyState, KeyboardEvent,
    Location, Modifiers, MouseButton, MouseButtonAction, MouseButtonEvent, Preferences, Servo,
    ServoBuilder, SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(20);
const KEEP_FOR: Duration = Duration::from_secs(3);

/// Tells in its title when it is there, how far it is scrolled, and what was typed in it. The frame
/// is from another site. The text matters: the page before shows, and gets the clicks, until there
/// is some.
const LONG: &str = r#"<!DOCTYPE html><style>body { margin: 0 } input, iframe { position: absolute;
left: 0; width: 200px; height: 50px; border: 0; padding: 0 } iframe { top: 100px }</style>
<input><div style="padding: 200px 0 5000px">Text</div><script>
const frame = document.createElement("iframe");
frame.src = `http://localhost:${location.port}/frame`;
document.body.append(frame);
let typed = "";
const tell = () => document.title =
    `${location.pathname} at ${scrollY} with "${document.querySelector("input").value}${typed}"`;
onmessage = event => { typed = event.data; tell(); };
oninput = onscroll = tell;
onpageshow = () => setTimeout(tell, 100);
</script>"#;

const FRAME: &str = r#"<!DOCTYPE html><style>body, input { margin: 0; width: 200px; height: 50px }
</style><input oninput="parent.postMessage(value, '*')">Text"#;

const NEXT: &str = "<!DOCTYPE html><title>next</title>";

type Requests = Arc<Mutex<Vec<String>>>;

#[derive(Default)]
struct Page {
    title: RefCell<Option<String>>,
    handled_inputs: Cell<usize>,
    gone: Cell<usize>,
}

impl WebViewDelegate for Page {
    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        self.title.replace(title);
    }

    fn notify_new_frame_ready(&self, webview: WebView) {
        webview.paint();
    }

    fn notify_input_event_handled(&self, _: WebView, _: InputEventId, _: InputEventResult) {
        self.handled_inputs.set(self.handled_inputs.get() + 1);
    }

    fn notify_left_pages_gone(&self, _: WebView) {
        self.gone.set(self.gone.get() + 1);
    }
}

struct Browser {
    servo: Servo,
    webview: WebView,
    page: Rc<Page>,
    url: Url,
    requests: Requests,
}

impl Browser {
    fn wait_until(&self, what: &str, is_done: impl Fn() -> bool) {
        let start = Instant::now();
        while !is_done() {
            let title = self.page.title.borrow();
            assert!(start.elapsed() < TIMEOUT, "timed out: {what}, {title:?}");
            drop(title);
            self.servo.spin_event_loop();
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn wait_for(&self, title: &str) {
        self.wait_until(title, || self.page.title.borrow().as_deref() == Some(title));
    }

    fn wait(&self, time: Duration) {
        let start = Instant::now();
        self.wait_until("some time", || start.elapsed() > time);
    }

    fn open(&self, path: &str) {
        self.webview.load(self.url.join(path).unwrap());
    }

    fn count(&self, path: &str) -> usize {
        let requests = self.requests.lock().unwrap();
        requests.iter().filter(|request| *request == path).count()
    }

    fn send(&self, event: InputEvent) {
        let handled = self.page.handled_inputs.get();
        self.webview.notify_input_event(event);
        self.wait_until("the input", || self.page.handled_inputs.get() > handled);
    }

    fn type_at(&self, y: f32, letter: &str) {
        for action in [MouseButtonAction::Down, MouseButtonAction::Up] {
            let point = DevicePoint::new(20., y).into();
            let event = MouseButtonEvent::new(action, MouseButton::Primary, point);
            self.send(InputEvent::MouseButton(event));
        }
        // Until the frame has the focus.
        self.wait(Duration::from_millis(300));
        for state in [KeyState::Down, KeyState::Up] {
            self.send(InputEvent::Keyboard(KeyboardEvent::new_without_event(
                state,
                Key::Character(letter.into()),
                Code::Unidentified,
                Location::Standard,
                Modifiers::empty(),
                false,
                false,
            )));
        }
    }
}

#[test]
fn left_pages_are_kept_for_a_while() {
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(400, 400)).unwrap());
    let servo = ServoBuilder::default()
        .preferences(Preferences {
            // As in the browser.
            session_history_max_length: 1,
            ..Preferences::default()
        })
        .build();
    servo.keep_left_pages_for(KEEP_FOR);
    let page = Rc::new(Page::default());
    let (url, requests) = serve();
    let webview = WebViewBuilder::new(&servo, context)
        .url(url.join("/read").unwrap())
        .delegate(page.clone())
        .build();
    webview.show();
    webview.set_focused(true);
    let browser = Browser {
        servo,
        webview,
        page,
        url,
        requests,
    };
    browser.wait_for(r#"/read at 0 with """#);
    browser.webview.evaluate_javascript("scrollTo(0, 1500)", |_| {});
    browser.wait_for(r#"/read at 1500 with """#);

    // At once, it is still there.
    browser.open("/next");
    browser.wait_for("next");
    browser.webview.go_back(1);
    browser.wait_for(r#"/read at 1500 with """#);
    assert_eq!(browser.count("/read"), 1);
    // Its time does not go on while the page is open. The page after it goes.
    browser.wait_until("the next page is let go of", || browser.page.gone.get() == 1);
    browser.wait(Duration::from_secs(1));
    assert_eq!(browser.page.gone.get(), 1);

    // Later, it is loaded again.
    browser.webview.go_forward(1);
    browser.wait_for("next");
    let left_at = Instant::now();
    browser.wait_until("the page is let go of", || browser.page.gone.get() == 2);
    assert!(left_at.elapsed() > KEEP_FOR - Duration::from_secs(1));
    browser.webview.go_back(1);
    browser.wait_for(r#"/read at 1500 with """#);
    assert_eq!(browser.count("/read"), 2);

    // Unless something was typed, also in a frame.
    for (path, y) in [("/write", 25.), ("/write-in-frame", 125.)] {
        browser.open(path);
        browser.wait_for(&format!(r#"{path} at 0 with """#));
        browser.wait(Duration::from_millis(300));
        browser.type_at(y, "x");
        browser.wait_for(&format!(r#"{path} at 0 with "x""#));
        let gone = browser.page.gone.get();
        browser.open("/next");
        browser.wait_for("next");
        browser.wait(KEEP_FOR + Duration::from_secs(1));
        assert_eq!(browser.page.gone.get(), gone, "{path}");
        browser.webview.go_back(1);
        browser.wait_for(&format!(r#"{path} at 0 with "x""#));
        assert_eq!(browser.count(path), 1);
    }
}

fn serve() -> (Url, Requests) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let requests = Requests::default();
    let seen = requests.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let seen = seen.clone();
            thread::spawn(move || answer(stream.unwrap(), &seen));
        }
    });
    (Url::parse(&url).unwrap(), requests)
}

fn answer(mut stream: TcpStream, requests: &Requests) {
    let mut request = [0; 4096];
    let length = stream.read(&mut request).unwrap_or(0);
    let request = String::from_utf8_lossy(&request[..length]);
    let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
    let body = match path.as_str() {
        "/frame" => FRAME,
        "/next" => NEXT,
        _ => LONG,
    };
    requests.lock().unwrap().push(path);
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}
