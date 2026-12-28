//! Adds extensions from files while the browser runs, switches them off and on, and removes them.
//! All in one test, because a process can have only one Servo.

use std::cell::Cell;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use sanderling::extensions::{Extensions, Tabs};
use serde_json::Value;
use servo::{
    EventLoopWaker, JSValue, LoadStatus, Preferences, RenderingContext, Servo, ServoBuilder,
    SoftwareRenderingContext, StringRequest, UserContentManager, WebView, WebViewBuilder,
    WebViewDelegate, WebViewId, WorldDocumentId, WorldMessage,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(20);

struct Page {
    extensions: Rc<Extensions>,
    loaded: Cell<bool>,
}

impl WebViewDelegate for Page {
    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        self.loaded.set(status == LoadStatus::Complete);
    }

    fn handle_world_message(
        &self,
        webview: WebView,
        message: WorldMessage,
        request: StringRequest,
    ) {
        self.extensions.handle(&webview, message, request);
    }

    fn handle_world_document_closed(&self, _: WebView, document: WorldDocumentId) {
        self.extensions.document_closed(document);
    }
}

struct OneTab(WebView);

impl Tabs for OneTab {
    fn all(&self) -> Vec<WebView> {
        vec![self.0.clone()]
    }

    fn active(&self) -> Option<WebViewId> {
        Some(self.0.id())
    }

    fn open(&self, _: Url, _: bool) -> Result<WebView, String> {
        Err("not in this test".into())
    }

    fn activate(&self, _: WebViewId) -> Result<(), String> {
        Ok(())
    }

    fn close(&self, _: WebViewId) -> Result<(), String> {
        panic!("a window keeps its last tab")
    }

    fn open_popup(&self, _: &str) -> Result<(), String> {
        Err("not in this test".into())
    }
}

struct Browser {
    servo: Servo,
    webview: WebView,
    page: Rc<Page>,
}

impl Browser {
    fn wait_until(&self, what: &str, is_done: impl Fn() -> bool) {
        let start = Instant::now();
        while !is_done() {
            assert!(start.elapsed() < TIMEOUT, "waited too long for: {what}");
            self.servo.spin_event_loop();
            self.page.extensions.tick();
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn open(&self, url: &Url) {
        self.page.loaded.set(false);
        self.webview.load(url.clone());
        // The page before can still say that it is complete.
        self.wait_until("the page", || {
            self.page.loaded.get() && self.webview.url().as_ref() == Some(url)
        });
    }

    fn text(&self, script: &str) -> String {
        let result = Rc::new(Cell::new(None));
        let sender = result.clone();
        self.webview
            .evaluate_javascript(script, move |value| sender.set(Some(value)));
        let taken = Cell::new(None);
        self.wait_until(script, || {
            taken.set(result.take());
            let value = taken.take();
            let is_there = value.is_some();
            taken.set(value);
            is_there
        });
        match taken.take() {
            Some(Ok(JSValue::String(text))) => text,
            other => panic!("{script}: {other:?}"),
        }
    }

    /// What the page looks like: the version from the content script, whether its style is there,
    /// and whether the address that it blocks can be read.
    fn state(&self) -> String {
        self.text(
            "delete window.state; fetch('/blocked').then(() => 'open', () => 'blocked')\
             .then((it) => { window.state = it; }); ''",
        );
        let mut state = String::new();
        let start = Instant::now();
        while state.is_empty() {
            assert!(start.elapsed() < TIMEOUT);
            state = self.text("window.state ?? ''");
        }
        let version = self.text("document.documentElement.dataset.version ?? 'none'");
        let color = self.text("getComputedStyle(document.querySelector('p')).color");
        let styled = if color == "rgb(1, 2, 3)" {
            "styled"
        } else {
            "plain"
        };
        format!("{version} {styled} {state}")
    }

    /// Asks the worker through the content script.
    fn ask(&self) -> String {
        self.text(
            "delete document.documentElement.dataset.answer; dispatchEvent(new Event('ask')); ''",
        );
        let start = Instant::now();
        loop {
            let answer = self.text("document.documentElement.dataset.answer ?? ''");
            if !answer.is_empty() {
                return answer;
            }
            assert!(start.elapsed() < TIMEOUT, "no answer");
        }
    }

    fn install(&self, name: &str) -> Result<(String, String), String> {
        let extensions = &self.page.extensions;
        let candidate = extensions.opener().open(&file(name))?;
        let question = extensions.install_question(&candidate)?;
        extensions.add_candidate(candidate)?;
        Ok((question.title, question.message))
    }

    fn error(&self, name: &str) -> String {
        self.install(name).expect_err(name)
    }
}

fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/installing")
        .join(name)
}

fn serve() -> Url {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            thread::spawn(move || {
                let mut request = [0; 4096];
                let _ = stream.read(&mut request);
                let body = "<!DOCTYPE html><title>Page</title><p>text</p>";
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                     Cache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    Url::parse(&format!("http://{address}/")).unwrap()
}

/// How many versions of extensions have files.
fn programs(folder: &Path) -> usize {
    fs::read_dir(folder.join("programs")).map_or(0, Iterator::count)
}

/// Whether each extension in the list for the next start is on.
fn saved(folder: &Path) -> Vec<bool> {
    let list = fs::read(folder.join("installed.json")).unwrap();
    let list: Value = serde_json::from_slice(&list).unwrap();
    let records = list["extensions"].as_object().unwrap().values();
    records.map(|it| it["is_on"].as_bool().unwrap()).collect()
}

fn names(list: &Value) -> Vec<String> {
    let items = list.as_array().unwrap().iter();
    items
        .map(|item| {
            let is_on = if item["is_on"] == true { "on" } else { "off" };
            assert_eq!(item["error"], Value::Null);
            format!(
                "{} {} {is_on}",
                item["name"].as_str().unwrap(),
                item["version"].as_str().unwrap()
            )
        })
        .collect()
}

#[derive(Clone)]
struct NoWaker;

impl EventLoopWaker for NoWaker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(NoWaker)
    }

    fn wake(&self) {}
}

#[test]
fn extensions_come_and_go() {
    sanderling_crypto::provider().install_default().unwrap();
    let folder = std::env::temp_dir().join(format!("sanderling-installing-{}", std::process::id()));
    let new = || {
        let extensions = Extensions::new(folder.clone(), "en-US".into());
        extensions.load_installed(Vec::new());
        Rc::new(extensions)
    };
    let extensions = new();

    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(300, 300)).unwrap());
    context.make_current().unwrap();
    let preferences = Preferences {
        network_http_proxy_uri: String::new(),
        network_https_proxy_uri: String::new(),
        ..Preferences::default()
    };
    let servo = ServoBuilder::default()
        .preferences(preferences)
        .event_loop_waker(Box::new(NoWaker))
        .protocol_registry(extensions.protocols())
        .build();
    let content = Rc::new(UserContentManager::new(&servo));
    extensions.install(&content).unwrap();
    let page = Rc::new(Page {
        extensions: extensions.clone(),
        loaded: Cell::new(false),
    });
    let webview = WebViewBuilder::new(&servo, context.clone())
        .user_content_manager(content.clone())
        .delegate(page.clone())
        .url(Url::parse("about:blank").unwrap())
        .build();
    extensions.start(&servo, context, content, Rc::new(OneTab(webview.clone())));
    let browser = Browser {
        servo,
        webview,
        page,
    };
    browser.wait_until("the empty page", || browser.page.loaded.get());
    let site = serve();
    browser.open(&site);
    assert_eq!(browser.state(), "none plain open");

    // Files that cannot be added leave nothing behind.
    fs::create_dir_all(&folder).unwrap();
    let good = fs::read(file("tool-1.0.crx")).unwrap();
    for index in [20, 400, good.len() / 2, good.len() - 30] {
        let mut bad = good.clone();
        bad[index] ^= 1;
        let path = folder.join("bad.crx");
        fs::write(&path, bad).unwrap();
        assert!(
            extensions.opener().open(&path).is_err(),
            "changed at {index}"
        );
    }
    assert!(browser.error("pack.py").contains("not an extension"));
    assert_eq!(programs(&folder), 0);

    let (title, message) = browser.install("tool-1.0.crx").unwrap();
    assert_eq!(title, "Add Small tool?");
    assert_eq!(
        message,
        "It can:\n• read and change everything on 127.0.0.1\n• read and change your bookmarks\n\
         • block content on any page"
    );
    let id = extensions.ids().pop().unwrap();
    assert_eq!(extensions.shortcuts().len(), 1);
    // A page that is open does not change, except that the rules count for it too.
    assert_eq!(browser.state(), "none plain blocked");
    browser.open(&site);
    assert_eq!(browser.state(), "1.0 styled blocked");
    assert_eq!(browser.ask(), "install");

    extensions.turn_off(&id).unwrap();
    assert!(extensions.ids().is_empty() && extensions.shortcuts().is_empty());
    assert_eq!(names(&extensions.list()), ["Small tool 1.0 off"]);
    // Its script is still in the page, and learns that nobody is there.
    assert!(browser.ask().starts_with("error: "), "{}", browser.ask());
    browser.open(&site);
    assert_eq!(browser.state(), "none plain open");
    assert_eq!(saved(&folder), [false]);

    extensions.turn_on(&id).unwrap();
    browser.open(&site);
    assert_eq!(browser.state(), "1.0 styled blocked");
    assert_eq!(browser.ask(), "install");

    // A new version, while a page of the old one is open.
    let options = extensions.about(&id).unwrap().1.unwrap();
    browser.open(&options);
    assert_eq!(browser.text("document.title"), "Options");
    let (title, _) = browser.install("tool-1.1.crx").unwrap();
    assert_eq!(title, "Replace Small tool with version 1.1?");
    browser.wait_until("the options to close", || {
        browser
            .webview
            .url()
            .is_some_and(|url| url.as_str() == "about:blank")
    });
    assert_eq!(programs(&folder), 1);
    browser.open(&site);
    assert_eq!(browser.state(), "1.1 styled blocked");
    assert_eq!(browser.ask(), "install,update from 1.0");

    // One that is not signed does not get the data of one that is.
    assert!(browser.error("same-id.zip").contains("not signed"));
    let (title, message) = browser.install("tool.zip").unwrap();
    assert_eq!(title, "Add Other tool?");
    assert!(message.contains("The file is not signed"), "{message}");
    assert_eq!(
        names(&extensions.list()),
        ["Other tool 2.0 on", "Small tool 1.1 on"]
    );
    assert_eq!(saved(&folder), [true, true]);

    let other = extensions.ids().into_iter().find(|it| *it != id).unwrap();
    for id in [&id, &other] {
        extensions.remove(id, &|_| true).unwrap();
        assert!(!folder.join(id).exists());
    }
    assert_eq!(programs(&folder), 0);
    browser.open(&site);
    assert_eq!(browser.state(), "none plain open");
    assert!(names(&extensions.list()).is_empty() && saved(&folder).is_empty());

    // Nothing of what it knew before is there.
    browser.install("tool-1.1.crx").unwrap();
    browser.open(&site);
    assert_eq!(browser.ask(), "install");

    extensions.stop();
    drop(browser);
    drop(extensions);

    // The next time that the browser starts.
    let again = new();
    assert_eq!(again.ids(), [id]);
    assert_eq!(names(&again.list()), ["Small tool 1.1 on"]);
    let _ = fs::remove_dir_all(folder);
}
