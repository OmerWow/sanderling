//! Checks that a script for a tab whose first page is still on its way waits for that page, and
//! fails if the page never comes.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    JSValue, JavaScriptEvaluationError, LoadStatus, RenderingContext, Servo, ServoBuilder,
    SoftwareRenderingContext, WebView, WebViewBuilder,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(60);

type Answer = Result<JSValue, JavaScriptEvaluationError>;
type Answers = Rc<RefCell<Vec<Answer>>>;

/// Pages come after 0.3 seconds, and those with "never" in their address not at all.
fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    let mut first = String::new();
    let mut reader = BufReader::new(stream.try_clone()?);
    reader.read_line(&mut first)?;
    let mut lines = reader.lines();
    while !lines.next().unwrap_or(Ok(String::new()))?.is_empty() {}
    if first.contains("never") {
        thread::sleep(TIMEOUT);
        return Ok(());
    }
    thread::sleep(Duration::from_millis(300));
    let page = "<!DOCTYPE html><title>here</title>";
    let length = page.len();
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/html\r\nContent-Length: {length}\r\n\r\n{page}"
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

fn run(view: &WebView, script: &str) -> Answers {
    let answers = Answers::default();
    add(view, script, &answers);
    answers
}

fn add(view: &WebView, script: &str, answers: &Answers) {
    let answers = answers.clone();
    view.evaluate_javascript(script, move |answer| answers.borrow_mut().push(answer));
}

fn text(text: &str) -> Answer {
    Ok(JSValue::String(text.to_owned()))
}

#[test]
fn early_scripts_wait_for_the_first_page() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming() {
            // Fails when the browser has closed the connection.
            thread::spawn(move || answer(stream.unwrap()));
        }
    });
    let address = |path: &str| Url::parse(&format!("http://127.0.0.1:{port}/{path}")).unwrap();
    let context: Rc<dyn RenderingContext> =
        Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(300, 200)).unwrap());
    let servo = ServoBuilder::default().build();
    let open = |path: &str| {
        WebViewBuilder::new(&servo, context.clone())
            .url(address(path))
            .build()
    };

    // They run in the page that was asked for, in their order.
    let view = open("page");
    let answers = run(&view, "window.first = location.pathname");
    add(&view, "window.first + ' second'", &answers);
    wait_until(&servo, "the page", || answers.borrow().len() == 2);
    assert_eq!(answers.take(), [text("/page"), text("/page second")]);
    wait_until(&servo, "the load", || {
        view.load_status() == LoadStatus::Complete
    });

    // The tab goes elsewhere before its first page is there.
    let view = open("never");
    let answers = run(&view, "location.pathname");
    view.load(address("other"));
    wait_until(&servo, "the other page", || answers.borrow().len() == 1);
    assert_eq!(answers.take(), [text("/other")]);

    // The tab is closed.
    let view = open("never");
    let answers = run(&view, "location.pathname");
    let asked = Instant::now();
    drop(view);
    wait_until(&servo, "the closed tab", || answers.borrow().len() == 1);
    assert!(answers.take()[0].is_err());
    assert!(
        asked.elapsed() < Duration::from_secs(4),
        "{:?}",
        asked.elapsed()
    );

    // The server does not answer.
    let view = open("never");
    let answers = run(&view, "location.pathname");
    let asked = Instant::now();
    wait_until(&servo, "giving up", || answers.borrow().len() == 1);
    assert_eq!(
        answers.take(),
        [Err(JavaScriptEvaluationError::WebViewNotReady)]
    );
    assert!(
        asked.elapsed() > Duration::from_secs(4),
        "{:?}",
        asked.elapsed()
    );
}
