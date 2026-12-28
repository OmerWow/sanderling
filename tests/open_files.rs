//! Checks pages that need more open files than the 1024 that most systems allow at first: each
//! request, picture and channel of a page takes some. As published, that ended the whole browser
//! when pages had processes of their own. All in one test, because the limit is that of the process.

#![cfg(target_os = "linux")]

use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use ipc_channel::ipc::{self, IpcSender};
use servo::{
    Opts, RenderingContext, ServoBuilder, SoftwareRenderingContext, WebView, WebViewBuilder,
    WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(60);
const USUAL_LIMIT: libc::rlim_t = 1024;

/// Asks for everything at once, like a game that starts, and counts what has come.
const PAGE: &str = "<!DOCTYPE html><title>0</title><script>
    let count = 0;
    const came = () => document.title = ++count;
    for (let i = 0; i < 1500; i++)
        fetch('/text/' + i).then(answer => answer.text()).then(came);
    for (let i = 0; i < 1500; i++) {
        const image = new Image();
        image.onload = came;
        image.src = `/image/${i}`;
        document.documentElement.append(image);
    }
</script>";

const IMAGE: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'><rect width='9' height='9'/></svg>";

fn limits() -> libc::rlimit {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: the pointer is to a structure of the right type.
    assert_eq!(
        unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) },
        0
    );
    limit
}

/// The hard limit stays, so that it can be raised again.
fn allow_open_files(count: libc::rlim_t) {
    let limit = libc::rlimit {
        rlim_cur: count,
        ..limits()
    };
    // SAFETY: as above.
    assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) }, 0);
}

/// The system throws away the files of a message for which there is no room. That must be an error
/// and not a panic, which would end the thread that reads the messages of all pages.
fn check_message_without_room() {
    let (sender, receiver) = ipc::channel::<IpcSender<u32>>().unwrap();
    let (inner_sender, _inner_receiver) = ipc::channel::<u32>().unwrap();
    sender.send(inner_sender).unwrap();
    let next = File::open("/dev/null").unwrap().as_raw_fd();
    allow_open_files(next as libc::rlim_t);
    let result = receiver.recv();
    allow_open_files(USUAL_LIMIT);
    assert!(result.is_err());
}

#[derive(Default)]
struct Page {
    title: RefCell<String>,
    has_crashed: Cell<bool>,
}

impl WebViewDelegate for Page {
    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        *self.title.borrow_mut() = title.unwrap_or_default();
    }

    fn notify_new_frame_ready(&self, webview: WebView) {
        webview.paint();
    }

    fn notify_crashed(&self, _: WebView, _: String, _: Option<String>) {
        self.has_crashed.set(true);
    }
}

fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    loop {
        let Some(request) = lines.next() else {
            return Ok(());
        };
        let request = request?;
        while !lines.next().unwrap_or(Ok(String::new()))?.is_empty() {}
        let (kind, body) = if request.starts_with("GET /text/") {
            ("text/plain", "text")
        } else if request.starts_with("GET /image/") {
            ("image/svg+xml", IMAGE)
        } else {
            ("text/html", PAGE)
        };
        let length = body.len();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {length}\r\n\r\n{body}"
        )?;
    }
}

#[test]
fn page_with_thousands_of_requests() {
    if limits().rlim_max < 8192 {
        println!("This system does not allow more open files.");
        return;
    }
    // SAFETY: no other thread is running yet that reads it.
    unsafe {
        std::env::set_var(
            "SANDERLING_CONTENT_PROGRAM",
            env!("CARGO_BIN_EXE_sanderling"),
        );
    }
    allow_open_files(USUAL_LIMIT);
    check_message_without_room();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming() {
            thread::spawn(|| answer(stream.unwrap()));
        }
    });

    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(400, 400)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .opts(Opts {
            hard_fail: false,
            ..Opts::default()
        })
        .build();
    let page = Rc::new(Page::default());
    let _view = WebViewBuilder::new(&servo, context)
        .delegate(page.clone())
        .url(Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap())
        .build();
    let start = Instant::now();
    while *page.title.borrow() != "3000" {
        assert!(!page.has_crashed.get(), "the page has crashed");
        let title = page.title.borrow().clone();
        assert!(start.elapsed() < TIMEOUT, "only {title} of 3000 have come");
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }

    // The sandbox does not let a page's process raise its limit later.
    let mut page_processes = 0;
    for thread in fs::read_dir("/proc/self/task").unwrap() {
        // The thread may have ended since.
        let Ok(children) = fs::read_to_string(thread.unwrap().path().join("children")) else {
            continue;
        };
        for process in children.split_whitespace() {
            let limits = fs::read_to_string(format!("/proc/{process}/limits")).unwrap();
            let line = limits
                .lines()
                .find(|line| line.starts_with("Max open files"))
                .unwrap();
            let limit: libc::rlim_t = line.split_whitespace().nth(3).unwrap().parse().unwrap();
            assert!(limit > USUAL_LIMIT, "{line}");
            page_processes += 1;
        }
    }
    assert!(page_processes > 0);
}
