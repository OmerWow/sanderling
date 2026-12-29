//! Moves an extension with one of everything that can be saved from profiles of a real Chromium,
//! see `moving/make.sh`. All in one test, because a process can have only one Servo.

use std::cell::Cell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use sanderling::extensions::{Extensions, Tabs};
use serde_json::{Value, json};
use servo::{
    EventLoopWaker, JSValue, LoadStatus, Preferences, RenderingContext, Servo, ServoBuilder,
    SoftwareRenderingContext, StringRequest, UserContentManager, WebView, WebViewBuilder,
    WebViewDelegate, WebViewId, WorldDocumentId, WorldMessage,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(60);
const ID: &str = "dnmgpdiihkbblfhkhhmahoajmmlchkcn";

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
            taken.set(result.take().or(taken.take()));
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

    /// Waits for a move to end.
    fn moved(&self) -> Result<u64, String> {
        let moved = Cell::new(None);
        self.wait_until("the move", || {
            let ended = self.page.extensions.take_moved().pop();
            let is_done = ended.is_some();
            if is_done {
                moved.set(ended);
            }
            is_done
        });
        let moved = moved.take().unwrap();
        assert_eq!(moved.id, ID);
        moved.result
    }

    /// Asks a page of the extension what is wrong.
    fn check(&self) {
        self.open(&Url::parse("about:blank").unwrap());
        let url = format!("chrome-extension://{ID}/page.html#check");
        self.open(&Url::parse(&url).unwrap());
        let start = Instant::now();
        loop {
            let result = self.text("window.result ?? ''");
            if !result.is_empty() {
                assert_eq!(result, "all is there");
                return;
            }
            assert!(start.elapsed() < TIMEOUT, "no answer");
        }
    }

    /// What `chrome.runtime.onInstalled` said to the extension.
    fn reason(&self) -> String {
        self.text(
            "chrome.storage.local.get('installed').then((it) => { window.reason = it.installed; });\
             ''",
        );
        let start = Instant::now();
        loop {
            let reason = self.text("window.reason ?? ''");
            if !reason.is_empty() {
                return reason;
            }
            assert!(start.elapsed() < TIMEOUT, "no answer");
        }
    }
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let (from, to) = (entry.as_ref().unwrap().path(), to.join(entry?.file_name()));
        if from.is_dir() {
            copy(&from, &to)?;
        } else {
            fs::copy(from, to)?;
        }
    }
    Ok(())
}

/// Everything below the folder, with the size of files.
fn files(folder: &Path) -> Vec<(PathBuf, u64)> {
    let mut all = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            all.extend(files(&path));
        } else {
            let size = path.metadata().unwrap().len();
            all.push((path, size));
        }
    }
    all.sort();
    all
}

/// Makes a profile with the extension in it.
fn profile(folder: &Path, kind: &str) -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/moving");
    let profile = folder.join(kind);
    copy(&here.join(kind), &profile).unwrap();
    let program = profile.join("Extensions").join(ID).join("1.2.0_0");
    copy(&here.join("extension"), &program).unwrap();
    profile
}

/// Changes what the other browser says about the extension.
fn change(profile: &Path, name: &str, value: Value) {
    let path = profile.join("Preferences");
    let mut settings: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    settings["extensions"]["settings"][ID][name] = value;
    fs::write(path, settings.to_string()).unwrap();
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
fn extensions_keep_all_they_have_saved() {
    sanderling_crypto::provider().install_default().unwrap();
    let folder = std::env::temp_dir().join(format!("sanderling-moving-{}", std::process::id()));
    let leveldb = profile(&folder, "leveldb");
    let sqlite = profile(&folder, "sqlite");
    let before = (files(&leveldb), files(&sqlite));
    let new = || {
        let extensions = Extensions::new(folder.join("extensions"), "en-US".into());
        extensions.load_installed(Vec::new());
        Rc::new(extensions)
    };

    // As if the browser were closed in the middle of the move.
    let extensions = new();
    let mover = extensions.mover();
    let found = mover.list(&leveldb).unwrap();
    let [only] = found.as_slice() else {
        panic!("{} extensions", found.len());
    };
    assert_eq!(
        (only.name.as_str(), only.version.as_str()),
        ("Mover test", "1.2.0")
    );
    assert!(only.can_move && only.notes.is_empty() && only.icon.is_some());
    let prepared = mover.prepare(&leveldb, ID).unwrap();
    extensions.begin_move(prepared, "Brave", &|_| true).unwrap();
    assert!(extensions.is_there(ID) && extensions.ids().is_empty());
    assert!(extensions.turn_on(ID).is_err());
    drop(extensions);

    let extensions = new();
    assert!(extensions.ids().is_empty());
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(300, 300)).unwrap());
    context.make_current().unwrap();
    let preferences = Preferences {
        dom_indexeddb_enabled: true,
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
    let sites = servo.site_data_manager();
    let forget = |id: &str| sites.forget(&servo::Sites::Extension(id.into()));
    let browser = Browser {
        servo: servo.clone(),
        webview,
        page,
    };
    assert_eq!(browser.moved(), Ok(0));
    assert_eq!(extensions.ids(), [ID]);
    assert_eq!(extensions.list()[0]["source"], "Moved from Brave");
    browser.check();
    // It has its data, so it is not new.
    assert_eq!(browser.reason(), "update");
    assert!(!folder.join("extensions").join(ID).join("moving").exists());

    // In place of that one, from the other format. The page has changed what is there now.
    let prepared = mover.prepare(&sqlite, ID).unwrap();
    extensions.begin_move(prepared, "Chrome", &forget).unwrap();
    assert_eq!(browser.moved(), Ok(0));
    assert_eq!(extensions.list()[0]["source"], "Moved from Chrome");
    browser.check();
    assert_eq!(files(&folder.join("extensions/programs")).len(), 6);

    // The other browser keeps all it had.
    assert_eq!(before, (files(&leveldb), files(&sqlite)));

    // One that the user has switched off stays off.
    change(&sqlite, "disable_reasons", json!([1]));
    assert!(mover.list(&sqlite).unwrap()[0].notes[0].contains("switched off"));
    let prepared = mover.prepare(&sqlite, ID).unwrap();
    extensions.begin_move(prepared, "Chrome", &forget).unwrap();
    assert_eq!(browser.moved(), Ok(0));
    assert!(extensions.ids().is_empty() && extensions.is_there(ID));
    extensions.turn_on(ID).unwrap();
    browser.check();

    // The other browser says that it is harmful.
    change(&sqlite, "blacklist_state", json!(1));
    assert!(!mover.list(&sqlite).unwrap()[0].can_move);
    assert!(mover.prepare(&sqlite, ID).is_err());

    extensions.stop();
    drop(browser);
    let _ = fs::remove_dir_all(folder);
}
