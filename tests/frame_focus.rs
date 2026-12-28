//! Checks which frames can take the focus. In a file of its own, because a process can have only
//! one Servo.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    DevicePoint, InputEvent, JSValue, LoadStatus, MouseButton, MouseButtonAction, MouseButtonEvent,
    MouseMoveEvent, Preferences, RenderingContext, Servo, ServoBuilder, SoftwareRenderingContext,
    WebView, WebViewBuilder,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(10);

/// As on espn.com: a menu that closes when its link loses the focus, and the frame of the sign-in.
const MENU: &str = r##"<!DOCTYPE html>
<a id="link" href="#there" style="position: absolute; left: 20px; top: 20px; width: 100px; height: 40px">Home</a>
<input id="field" style="position: absolute; left: 20px; top: 100px">
<iframe id="frame" src="FRAME" style="position: absolute; top: 200px; STYLE"></iframe>
<script>
    const seen = [];
    let changes = 0;
    const name = target => target === window ? "window" : target.id;
    for (const type of ["focus", "blur"])
        addEventListener(type, event => { changes++; seen.push(type + " " + name(event.target)); }, true);
    link.onblur = () => link.hidden = true;
    addEventListener("click", event => seen.push("click " + name(event.target)), true);
    const says = [];
    onmessage = event => says.push(event.data);
</script>"##;

/// Holds on to the focus, as dialogs do.
const HOLDER: &str = r#"<!DOCTYPE html><div id="dialog" tabindex="-1">Sign in</div><script>
    dialog.onblur = () => setTimeout(() => dialog.focus(), 2);
    dialog.focus();
    setTimeout(() => { dialog.focus(); parent.postMessage("tried", "*"); }, 100);
</script>"#;

/// Passes on what it is told to the frame in it.
const MIDDLE: &str = r#"<!DOCTYPE html><iframe src="FIELD"></iframe><script>
    onmessage = event => (event.source === parent ? frames[0] : parent).postMessage(event.data, "*");
</script>"#;

const FIELD: &str = r#"<!DOCTYPE html><input id="inner"><script>
    onmessage = event => {
        if (event.data === "field") inner.focus();
        if (event.data === "top") top.focus();
        parent.postMessage("did " + event.data, "*");
    };
</script>"#;

fn serve() -> u16 {
    let listener = TcpListener::bind("0.0.0.0:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming() {
            thread::spawn(move || answer(stream.unwrap(), port));
        }
    });
    port
}

fn answer(mut stream: TcpStream, port: u16) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let request = lines.next().unwrap_or(Ok(String::new()))?;
    while !lines.next().unwrap_or(Ok(String::new()))?.is_empty() {}
    let path = request.split(' ').nth(1).unwrap_or_default();
    // The frames are at another site, and so in another process.
    let menu = |frame: &str, style: &str| {
        MENU.replace("FRAME", &format!("http://127.0.0.2:{port}/{frame}"))
            .replace("STYLE", style)
    };
    let page = match path {
        "/hidden" => menu("holder", "display: none"),
        "/shown" => menu("holder", ""),
        "/nested" => menu("middle", ""),
        "/holder" => HOLDER.to_owned(),
        "/middle" => MIDDLE.replace("FIELD", &format!("http://127.0.0.1:{port}/field")),
        _ => FIELD.to_owned(),
    };
    let length = page.len();
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/html\r\nContent-Length: {length}\r\n\r\n{page}"
    )
}

struct Tab<'a> {
    servo: &'a Servo,
    view: WebView,
}

impl Tab<'_> {
    fn open(servo: &Servo, context: Rc<SoftwareRenderingContext>, url: String) -> Tab<'_> {
        let view = WebViewBuilder::new(servo, context)
            .url(Url::parse(&url).unwrap())
            .build();
        let tab = Tab { servo, view };
        tab.wait_until("the whole page", || {
            tab.view.load_status() == LoadStatus::Complete
        });
        tab
    }

    fn wait_until(&self, what: &str, done: impl Fn() -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        while !done() {
            assert!(Instant::now() < deadline, "timed out: {what}");
            self.servo.spin_event_loop();
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn wait(&self, time: Duration) {
        let end = Instant::now() + time;
        while Instant::now() < end {
            self.servo.spin_event_loop();
            self.view.paint();
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn text(&self, script: &str) -> String {
        let answer = Rc::new(RefCell::new(None));
        let result = answer.clone();
        (self.view).evaluate_javascript(format!("String({script})"), move |value| {
            *result.borrow_mut() = Some(value);
        });
        self.wait_until(script, || answer.borrow().is_some());
        match answer.take().unwrap() {
            Ok(JSValue::String(text)) => text,
            other => panic!("{script}: {other:?}"),
        }
    }

    fn wait_for(&self, script: &str, wanted: &str) {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let text = self.text(script);
            if text == wanted {
                return;
            }
            assert!(Instant::now() < deadline, "{script} is {text}");
        }
    }

    fn mouse(&self, action: MouseButtonAction) {
        let point = DevicePoint::new(50.0, 40.0).into();
        (self.view).notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(point)));
        (self.view).notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
            action,
            MouseButton::Primary,
            point,
        )));
    }

    /// Has the frame in the frame do something.
    fn tell(&self, what: &str) {
        self.text(&format!(
            "(says.length = 0, seen.length = 0, frames[0].postMessage('{what}', '*'))"
        ));
        self.wait_for("says", &format!("did {what}"));
        // The news of it goes from process to process.
        self.wait(Duration::from_millis(200));
    }
}

const FOCUSED: &str = "document.activeElement.id";

#[test]
fn frames_take_the_focus_as_in_other_browsers() {
    // SAFETY: no other thread is running yet that reads it.
    unsafe {
        std::env::set_var(
            "SANDERLING_CONTENT_PROGRAM",
            env!("CARGO_BIN_EXE_sanderling"),
        );
    }
    let port = serve();
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(400, 400)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .preferences(Preferences {
            network_http_proxy_uri: String::new(),
            network_https_proxy_uri: String::new(),
            ..Preferences::default()
        })
        .build();
    let open = |path: &str| {
        let url = format!("http://127.0.0.1:{port}/{path}");
        let tab = Tab::open(&servo, context.clone(), url);
        tab.view.show();
        tab
    };

    // A frame that is not rendered cannot take it, and does not try for ever.
    let tab = open("hidden");
    tab.wait_for("says", "tried");
    tab.wait(Duration::from_millis(300));
    assert_eq!(tab.text("changes"), "0", "{}", tab.text("seen"));
    tab.mouse(MouseButtonAction::Down);
    tab.wait(Duration::from_millis(300));
    tab.mouse(MouseButtonAction::Up);
    tab.wait_for("seen", "focus link,click link");
    assert_eq!(tab.text(FOCUSED), "link");
    // It loses the focus when it is hidden.
    tab.text("(field.focus(), frame.style.display = 'block', frames[0].focus())");
    tab.wait_for(FOCUSED, "frame");
    tab.text("frame.style.display = 'none'");
    tab.wait_for(FOCUSED, "");
    tab.wait(Duration::from_millis(100));
    tab.text("changes = 0");
    tab.wait(Duration::from_millis(300));
    assert_eq!(tab.text("changes"), "0", "{}", tab.text("seen"));
    drop(tab);

    // Others can.
    let tab = open("shown");
    tab.wait_for(FOCUSED, "frame");
    drop(tab);

    // The page knows its own frame, not the one inside it.
    let tab = open("nested");
    tab.text("field.focus()");
    tab.tell("field");
    assert_eq!(tab.text(FOCUSED), "frame");
    // What has the focus in a window keeps it when a frame gives the focus to the window.
    tab.text("field.focus()");
    tab.tell("top");
    assert_eq!(tab.text(FOCUSED), "field");
    assert_eq!(tab.text("seen"), "");
}
