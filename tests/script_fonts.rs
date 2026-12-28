//! Checks the fonts that scripts add to a page. In a file of its own, because a process can have only
//! one Servo.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    JSValue, Preferences, RenderingContext, Servo, ServoBuilder, SoftwareRenderingContext, WebView,
    WebViewBuilder, WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(60);
const PAGE: &[u8] = include_bytes!("script_fonts.html");
const FONT: &[u8] = include_bytes!("acid/acid3/font.ttf");

struct Page;

impl WebViewDelegate for Page {
    fn notify_new_frame_ready(&self, webview: WebView) {
        webview.paint();
    }
}

fn serve() -> Url {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming() {
            thread::spawn(move || answer(stream.unwrap()));
        }
    });
    Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap()
}

fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let request = lines.next().unwrap_or(Ok(String::new()))?;
    while !lines.next().unwrap_or(Ok(String::new()))?.is_empty() {}
    let path = request.split([' ', '?']).nth(1).unwrap_or_default();
    let (status, kind, body) = match path {
        "/" => ("200 OK", "text/html", PAGE),
        "/font.ttf" => ("200 OK", "font/ttf", FONT),
        _ => ("404 Not Found", "text/plain", &b""[..]),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

fn evaluate(servo: &Servo, webview: &WebView, script: &str) -> JSValue {
    let result = Rc::new(RefCell::new(None));
    let slot = result.clone();
    webview.evaluate_javascript(script, move |value| *slot.borrow_mut() = Some(value));
    while result.borrow().is_none() {
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
    let value = result.borrow_mut().take().unwrap();
    value.unwrap_or(JSValue::Undefined)
}

#[test]
fn fonts_of_scripts_are_loaded_for_text() {
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(800, 600)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .preferences(Preferences {
            network_http_proxy_uri: String::new(),
            network_https_proxy_uri: String::new(),
            dom_fontface_enabled: true,
            ..Preferences::default()
        })
        .build();
    let webview = WebViewBuilder::new(&servo, context)
        .delegate(Rc::new(Page))
        .url(serve())
        .build();
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let result = evaluate(
            &servo,
            &webview,
            "typeof result === 'string' ? result : ''",
        );
        if result != JSValue::String(String::new()) && result != JSValue::Undefined {
            assert_eq!(result, JSValue::String("ok".into()));
            return;
        }
        assert!(Instant::now() < deadline, "the page did not finish");
        thread::sleep(Duration::from_millis(20));
    }
}
