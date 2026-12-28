//! Checks pictures that a page offers in several sizes while the window changes its size. In a file of
//! its own, because a process can have only one Servo.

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
const PAGE: &[u8] = include_bytes!("picture_sizes.html");
const FRAME: &str = r#"<!DOCTYPE html><img srcset="picture.png?NAME 200w">"#;

struct Page;

impl WebViewDelegate for Page {
    fn notify_new_frame_ready(&self, webview: WebView) {
        webview.paint();
    }
}

fn red_picture() -> Vec<u8> {
    let mut file = Vec::new();
    let picture = image::RgbImage::from_pixel(200, 100, image::Rgb([255, 0, 0]));
    picture
        .write_to(
            &mut std::io::Cursor::new(&mut file),
            image::ImageFormat::Png,
        )
        .unwrap();
    file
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
    let address = request.split(' ').nth(1).unwrap_or_default();
    let (path, name) = address.split_once('?').unwrap_or((address, ""));
    let (kind, body) = match path {
        "/" => ("text/html", PAGE.to_vec()),
        "/frame" => ("text/html", FRAME.replace("NAME", name).into_bytes()),
        _ => ("image/png", red_picture()),
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    if kind == "image/png" {
        let (head, rest) = body.split_at(body.len() / 2);
        thread::sleep(Duration::from_millis(100));
        stream.write_all(head)?;
        thread::sleep(Duration::from_millis(200));
        return stream.write_all(rest);
    }
    stream.write_all(&body)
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
fn pictures_stay_when_the_window_changes() {
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(800, 600)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .preferences(Preferences {
            network_http_proxy_uri: String::new(),
            network_https_proxy_uri: String::new(),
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
