//! An extension that talks to a program on this computer. The program is this file too: the browser
//! starts it with an extension's address, so there is no harness that would look for tests by that
//! name.

use std::cell::{Cell, RefCell};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use sanderling::extensions::{Extension, Extensions, Tabs};
use serde_json::{Value, json};
use servo::{
    ConsoleLogLevel, JSValue, LoadStatus, Preferences, Servo, ServoBuilder,
    SoftwareRenderingContext, StringRequest, UserContentManager, WebView, WebViewBuilder,
    WebViewDelegate, WebViewId, WorldDocumentId, WorldMessage,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(20);
const NAME: &str = "com.sanderling.test_program";
const SECOND: &str = "com.sanderling.test_program2";
/// For other extensions.
const FOREIGN: &str = "com.sanderling.test_foreign";
const MISSING: &str = "com.sanderling.test_missing";

fn main() {
    let argument = std::env::args().nth(1).unwrap_or_default();
    if argument.starts_with("chrome-extension://") {
        program();
    } else if argument == "--list" {
        println!("extensions_talk_to_programs: test");
    } else {
        extensions_talk_to_programs();
        println!("test extensions_talk_to_programs ... ok");
    }
}

// The program

fn say(message: &[u8]) {
    let mut output = std::io::stdout().lock();
    let written = output
        .write_all(&(message.len() as u32).to_ne_bytes())
        .and_then(|()| output.write_all(message))
        .and_then(|()| output.flush());
    if written.is_err() {
        // Nobody listens any more.
        std::process::exit(0);
    }
}

fn program() {
    let mut input = std::io::stdin().lock();
    let mut length = [0; 4];
    while input.read_exact(&mut length).is_ok() {
        let mut message = vec![0; u32::from_ne_bytes(length) as usize];
        input.read_exact(&mut message).unwrap();
        let message: Value = serde_json::from_slice(&message).unwrap();
        match message["do"].as_str().unwrap_or_default() {
            "describe" => say(describe().to_string().as_bytes()),
            "measure" => say(json!(message["text"].as_str().unwrap().len())
                .to_string()
                .as_bytes()),
            "exit" => return,
            "say too much" => say(&vec![b' '; (1 << 20) + 1]),
            "say nonsense" => say(br#"1},{"type":"event","name":"a","args":[]"#),
            "flood" => {
                let text = json!("x".repeat(1_000_000)).to_string();
                for _ in 0..message["count"].as_u64().unwrap() {
                    say(text.as_bytes());
                }
            }
            "stay" => {
                say(std::process::id().to_string().as_bytes());
                // Does not care that its input ends.
                thread::sleep(Duration::from_secs(60));
            }
            _ => say(message.to_string().as_bytes()),
        }
    }
}

fn describe() -> Value {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let variables: Vec<_> = std::env::vars()
        .map(|(name, _)| name)
        .filter(|name| name.starts_with("SANDERLING_"))
        .collect();
    let own_folder = std::env::current_exe().unwrap();
    let folder = std::env::current_dir().unwrap().canonicalize().unwrap();
    // The list has the one that it is read with, which is the first free number.
    let files = fs::read_dir("/proc/self/fd").map_or(0, |files| {
        files
            .flatten()
            .filter(|file| file.file_name().to_string_lossy().parse::<u32>().unwrap() > 3)
            .count()
    });
    json!({
        "arguments": arguments,
        "variables": variables,
        "in_own_folder": Some(folder) == own_folder.canonicalize().unwrap().parent().map(Path::to_owned),
        "files": files,
    })
}

// How the system knows it

struct Registered(Vec<(String, PathBuf)>);

impl Registered {
    fn new(storage: &Path, id: &str) -> Self {
        let mut all = Vec::new();
        let program = std::env::current_exe().unwrap();
        for (name, id) in [
            (NAME, id),
            (SECOND, id),
            (FOREIGN, "aaaabbbbccccddddaaaabbbbccccdddd"),
        ] {
            let folder = if cfg!(target_os = "macos") {
                let home = PathBuf::from(std::env::var_os("HOME").unwrap());
                home.join("Library/Application Support/Sanderling/NativeMessagingHosts")
            } else if cfg!(windows) {
                storage.join("programs")
            } else {
                storage.join("google-chrome/NativeMessagingHosts")
            };
            fs::create_dir_all(&folder).unwrap();
            let file = folder.join(format!("{name}.json"));
            let mut program = program.clone();
            if cfg!(windows) && name == SECOND {
                // Many are scripts, which Windows starts in another way.
                let batch = folder.join("a program & more.bat");
                fs::write(&batch, format!("@\"{}\" %*\r\n", program.display())).unwrap();
                program = batch;
            }
            let text = json!({
                "name": name,
                "description": "For a test",
                "path": program,
                "type": "stdio",
                "allowed_origins": [format!("chrome-extension://{id}/")],
            });
            fs::write(&file, text.to_string()).unwrap();
            if cfg!(windows) {
                let arguments = ["/ve", "/f", "/d", file.to_str().unwrap()];
                reg("add", name, &arguments);
            }
            all.push((name.to_owned(), file));
        }
        Self(all)
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        for (name, file) in &self.0 {
            if cfg!(windows) {
                reg("delete", name, &["/f"]);
            }
            let _ = fs::remove_file(file);
        }
    }
}

/// Changes the user's part of the Windows registry.
fn reg(what: &str, name: &str, more: &[&str]) {
    let key = format!(r"HKCU\Software\Sanderling\NativeMessagingHosts\{name}");
    let status = std::process::Command::new("reg")
        .args([what, &key])
        .args(more)
        .stdout(std::process::Stdio::null())
        .status();
    assert!(status.unwrap().success());
}

// The browser

struct Page {
    extensions: Rc<Extensions>,
    loaded: Cell<bool>,
    console: RefCell<Vec<String>>,
}

impl WebViewDelegate for Page {
    fn notify_load_status_changed(&self, webview: WebView, status: LoadStatus) {
        self.extensions.tab_load_status(&webview, status);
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

    fn show_console_message(&self, _: WebView, _: ConsoleLogLevel, message: String) {
        self.console.borrow_mut().push(message);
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
        Err("not in this test".into())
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
    fn turn(&self) {
        self.servo.spin_event_loop();
        self.page.extensions.tick();
        thread::sleep(Duration::from_millis(1));
    }

    fn wait_until(&self, what: &str, done: impl Fn() -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        while !done() {
            let is_late = Instant::now() > deadline;
            assert!(!is_late, "timed out: {what}, {:?}", self.page.console);
            self.turn();
        }
    }

    fn evaluate(&self, script: &str) -> JSValue {
        let result = Rc::new(RefCell::new(None));
        let result_in_callback = result.clone();
        self.webview.evaluate_javascript(script, move |value| {
            *result_in_callback.borrow_mut() = Some(value);
        });
        self.wait_until(script, || result.borrow().is_some());
        let result = result.borrow_mut().take().unwrap();
        result.unwrap_or_else(|error| panic!("{script}: {error:?}"))
    }

    fn open(&self, url: &str) {
        self.page.loaded.set(false);
        self.webview.load(Url::parse(url).unwrap());
        self.wait_until("page load", || self.page.loaded.get());
    }

    /// Starts asynchronous code in the page, for `answer`.
    fn start(&self, script: &str) {
        self.evaluate(&format!(
            "delete window.answer; (async () => {{ {script} }})()
                .then((value) => window.answer = String(value), (error) => window.answer = `threw ${{error}}`); 0"
        ));
    }

    fn answer(&self) -> String {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            match self.evaluate("window.answer") {
                JSValue::String(text) => return text,
                _ => assert!(
                    Instant::now() < deadline,
                    "timed out: {:?}",
                    self.page.console
                ),
            }
        }
    }

    fn text(&self, script: &str) -> String {
        self.start(script);
        self.answer()
    }

    fn json(&self, script: &str) -> Value {
        let text = self.text(script);
        serde_json::from_str(&text).unwrap_or_else(|_| panic!("{script}: {text}"))
    }

    /// Answers the only question there is, and returns its text.
    fn decide(&self, is_allowed: bool) -> String {
        let extensions = &self.page.extensions;
        self.wait_until("a question", || !extensions.questions().is_empty());
        let mut questions = extensions.questions();
        assert_eq!(questions.len(), 1, "{questions:?}");
        let (id, name, text) = questions.remove(0);
        assert_eq!(name, "Test of programs");
        extensions.answer_question(id, is_allowed);
        text
    }
}

fn is_running(process: u64) -> bool {
    fs::read_to_string(format!("/proc/{process}/stat")).is_ok()
}

fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let _ = stream.read(&mut [0; 4096]);
            let body = "<!DOCTYPE html><p>text";
            let length = body.len();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
            );
        }
    });
    url
}

fn extensions_talk_to_programs() {
    let storage = std::env::temp_dir().join(format!("sanderling-programs-{}", std::process::id()));
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/companion");
    let extension = Extension::load(&folder, "en-US").unwrap();
    assert_eq!(extension.unsupported, Vec::<String>::new());
    let id = extension.id.clone();
    // SAFETY: there are no other threads yet.
    unsafe {
        std::env::set_var("SANDERLING_SECRET", "1");
        if cfg!(target_os = "linux") {
            std::env::set_var("XDG_CONFIG_HOME", &storage);
        }
    }
    let _registered = Registered::new(&storage, &id);
    // One that a library could have left open for every new program.
    #[cfg(target_os = "linux")]
    let _open = {
        use std::os::fd::AsRawFd;
        let file = fs::File::open("/dev/null").unwrap();
        // SAFETY: the file is open.
        assert_eq!(
            unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETFD, 0) },
            0
        );
        file
    };

    sanderling_crypto::provider().install_default().unwrap();
    let extensions = Rc::new(Extensions::new(storage.join("data"), "en-US".into()));
    extensions.add(extension).unwrap();
    let rendering_context =
        Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(300, 300)).unwrap());
    let mut preferences = Preferences::default();
    preferences.network_http_proxy_uri = String::new();
    let servo = ServoBuilder::default()
        .preferences(preferences)
        .protocol_registry(extensions.protocols())
        .build();
    let content = Rc::new(UserContentManager::new(&servo));
    extensions.install(&content).unwrap();
    let page = Rc::new(Page {
        extensions: extensions.clone(),
        loaded: Cell::new(false),
        console: RefCell::default(),
    });
    let webview = WebViewBuilder::new(&servo, rendering_context.clone())
        .user_content_manager(content.clone())
        .delegate(page.clone())
        .url(Url::parse("about:blank").unwrap())
        .build();
    let tabs = Rc::new(OneTab(webview.clone()));
    extensions.start(&servo, rendering_context, content, tabs);
    let browser = Browser {
        servo,
        webview,
        page,
    };
    browser.wait_until("first page", || browser.page.loaded.get());
    let own_page = format!("chrome-extension://{id}/page.html");
    browser.open(&own_page);

    // Programs that are not there or not for this extension: nobody is asked.
    let missing = "failed: Specified native messaging host not found.";
    let forbidden = "failed: Access to the specified native messaging host is forbidden.";
    let ask = |name: &str| browser.text(&format!("return ask('{name}', {{}})"));
    assert_eq!(ask(MISSING), missing);
    assert_eq!(ask(FOREIGN), forbidden);
    let invalid = "failed: Invalid native messaging host name specified.";
    assert_eq!(ask("../a"), invalid);
    let closed = browser.json(&format!("return talk('{MISSING}', [1], 1)"));
    assert_eq!(
        closed,
        json!(["closed: Specified native messaging host not found."])
    );
    assert!(extensions.questions().is_empty());

    // Nothing starts before the user allows it. What was said until then is not lost.
    browser.start(&format!(
        "return talk('{NAME}', [{{ do: 'describe' }}, 'é', 2], 3)"
    ));
    browser.wait_until("a question", || !extensions.questions().is_empty());
    let number = extensions.questions()[0].0;
    assert!(!extensions.is_question_calm(number));
    for _ in 0..200 {
        browser.turn();
    }
    assert_eq!(browser.evaluate("window.answer"), JSValue::Undefined);
    let text = browser.decide(true);
    let program = std::env::current_exe().unwrap();
    assert!(text.contains(program.to_str().unwrap()), "{text}");
    assert!(text.contains("not signed by its maker"), "{text}");
    let mut arguments = vec![format!("chrome-extension://{id}/")];
    if cfg!(windows) {
        arguments.push("--parent-window=0".into());
    }
    let heard: Value = serde_json::from_str(&browser.answer()).unwrap();
    let described = json!({
        "arguments": arguments, "variables": [], "in_own_folder": true, "files": 0,
    });
    assert_eq!(heard, json!([described, "é", 2]));

    // The other way, without another question, and at once.
    let started = Instant::now();
    assert_eq!(ask(NAME), "{}");
    println!("one message and its answer: {:?}", started.elapsed());
    assert_eq!(
        browser.text(&format!(
            "return (await Promise.all([1, 2, 3].map((n) => ask('{NAME}', n)))).join()"
        )),
        "1,2,3"
    );
    let with_callback = format!(
        "return new Promise((done) => chrome.runtime.sendNativeMessage('{NAME}', [5], (answer) => done(JSON.stringify([answer, String(chrome.runtime.lastError)]))))"
    );
    assert_eq!(browser.json(&with_callback), json!([[5], "undefined"]));

    // A program that ends, says what it must not, or is given too much.
    let exited = json!(["closed: Native host has exited."]);
    let broken = json!(["closed: Error when communicating with the native messaging host."]);
    let talk = |message: &str| browser.json(&format!("return talk('{NAME}', [{message}], 1000)"));
    assert_eq!(talk("{ do: 'exit' }"), exited);
    assert_eq!(talk("{ do: 'say too much' }"), broken);
    assert_eq!(talk("{ do: 'say nonsense' }"), broken);
    assert_eq!(talk("'x'.repeat(64 << 20)"), broken);
    let large = format!("return ask('{NAME}', {{ do: 'measure', text: 'x'.repeat(5e6) }})");
    assert_eq!(browser.text(&large), "5000000");

    // More than may wait at once arrives all the same, in order.
    let flood = format!(
        "return new Promise((done) => {{
             const port = chrome.runtime.connectNative('{NAME}');
             let count = 0;
             port.onMessage.addListener((text) => {{
                 if (text === 'last') done(`${{count}}`); else count += text.length / 1e6;
             }});
             port.postMessage({{ do: 'flood', count: 60 }});
             port.postMessage('last');
         }})"
    );
    assert_eq!(browser.text(&flood), "60");

    // A refusal holds, without another question.
    browser.start(&format!("return ask('{SECOND}', 1)"));
    browser.decide(false);
    assert_eq!(browser.answer(), forbidden);
    assert_eq!(ask(SECOND), forbidden);
    assert!(extensions.questions().is_empty());
    let programs = || extensions.list()[0]["programs"].as_array().unwrap().len();
    assert_eq!(programs(), 2);
    // Not kept, because nobody knows who made this extension.
    assert!(
        !storage
            .join("data")
            .join(&id)
            .join("companions.json")
            .exists()
    );

    // Programs end with their page, also those that do not want to.
    if cfg!(target_os = "linux") {
        let process = browser.json(&format!(
            "window.kept = chrome.runtime.connectNative('{NAME}');
             kept.postMessage({{ do: 'stay' }});
             return new Promise((done) => kept.onMessage.addListener(done))"
        ));
        let process = process.as_u64().unwrap();
        assert!(is_running(process));
        browser.open("about:blank");
        browser.wait_until("the program's end", || !is_running(process));
        browser.open(&own_page);
    }

    // A worker stays awake for its program.
    extensions.set_idle_limit(Duration::from_millis(200));
    browser.wait_until("sleep", || !extensions.is_awake(&id));
    let hold = format!("return chrome.runtime.sendMessage({{ hold: '{NAME}' }})");
    assert_eq!(browser.text(&hold), "true");
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until {
        browser.turn();
    }
    assert!(extensions.is_awake(&id));
    assert_eq!(
        browser.text("return chrome.runtime.sendMessage({})"),
        "true"
    );
    browser.wait_until("sleep", || !extensions.is_awake(&id));

    // The user can take the decisions back.
    extensions.forget_programs(&id).unwrap();
    assert_eq!(programs(), 0);
    browser.start(&format!("return ask('{SECOND}', 1)"));
    browser.decide(true);
    assert_eq!(browser.answer(), "1");

    // Scripts in web pages have no part in this.
    browser.open(&serve());
    assert_eq!(
        browser.text("return document.documentElement.dataset.has"),
        "undefined,undefined"
    );

    extensions.stop();
    drop(browser);
    fs::remove_dir_all(storage).unwrap();
}
