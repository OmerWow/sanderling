//! What a page gets when the user chooses or drops files or chooses a colour, signs in to a server, looks for
//! words or prints. One test, because a process can have only one engine.

use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    AuthenticationRequest, DevicePoint, EmbedderControl, FileDragAction, FileDragEvent, InputEvent,
    InputEventId, InputEventResult, JSValue, LoadStatus,
    MouseButton, MouseButtonAction, MouseButtonEvent, MouseMoveEvent, Preferences, RgbColor, Servo,
    ServoBuilder, SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(20);
const FIND: &str = include_str!("../src/browser/find.js");

const INPUTS: &str = r##"<body style="margin: 0"><style>input { display: block; width: 200px; height: 50px }</style>
<input type="file" id="file" required><input type="color" id="color" value="#102030">
<script>
  const events = [];
  for (const name of ["input", "change"]) {
    addEventListener(name, (event) => events.push(`${name} ${event.target.id}`));
  }
</script>"##;

/// The first square is for files, the second is a file input, and the rest wants none.
const SQUARES: &str = r#"<body style="margin: 0"><style>div, input { display: block; width: 200px; height: 50px }</style>
<div id="square"></div><input type="file" id="file">
<script>
  const events = [];
  for (const name of ["dragenter", "dragleave", "drop", "input", "change"]) {
    addEventListener(name, (event) => events.push(`${name} ${event.target.id}`));
  }
  square.ondragover = (event) => {
    event.preventDefault();
    window.known = [...event.dataTransfer.items].map((item) => `${item.kind} ${item.type}`)
      + `, ${event.dataTransfer.files.length} files`;
  };
  square.ondrop = async (event) => {
    event.preventDefault();
    const { files, items } = event.dataTransfer;
    const names = [...files].map((file) => file.name).sort().join();
    const folder = [...items].map((item) => item.webkitGetAsEntry()).find((entry) => entry.isDirectory);
    const inside = await new Promise((done) => folder.createReader().readEntries(done));
    window.got = `${names}, ${folder.name}: ${inside.map((entry) => entry.fullPath)}`;
    window.contents = await files[0].text();
  };
</script>"#;

const WORDS: &str = r#"<p>One <b>Nee</b>dle, and a
  needle   here</p><p>nee</p><p>dle</p><p style="display: none">needle</p><script>"needle"</script>
<p style="margin-top: 3000px">The last NEEDLE (a+b)</p>"#;

const PAPER: &str = r#"<style>p { width: 10px; break-inside: avoid }
@media print { p { width: 20px; page-break-before: always } }</style><p>"#;

#[derive(Default)]
struct Page {
    file: PathBuf,
    is_loaded: Cell<bool>,
    is_painted: Cell<bool>,
    /// The answers to the server, the last one first. None refuses.
    passwords: RefCell<Vec<Option<&'static str>>>,
    asked: Cell<usize>,
    prints: Cell<usize>,
    answers: RefCell<Vec<(InputEventId, InputEventResult)>>,
}

impl WebViewDelegate for Page {
    fn notify_new_frame_ready(&self, webview: WebView) {
        webview.paint();
        self.is_painted.set(self.is_loaded.get());
    }

    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        self.is_loaded.set(status == LoadStatus::Complete);
    }

    fn show_embedder_control(&self, _: WebView, control: EmbedderControl) {
        match control {
            EmbedderControl::FilePicker(mut picker) => {
                picker.select(std::slice::from_ref(&self.file));
                picker.submit();
            }
            EmbedderControl::ColorPicker(mut picker) => {
                assert_eq!(picker.current_color().map(|color| color.blue), Some(0x30));
                picker.select(Some(RgbColor {
                    red: 255,
                    green: 0,
                    blue: 16,
                }));
                picker.submit();
            }
            _ => {}
        }
    }

    fn notify_input_event_handled(&self, _: WebView, id: InputEventId, result: InputEventResult) {
        self.answers.borrow_mut().push((id, result));
    }

    fn notify_print_requested(&self, _: WebView) {
        self.prints.set(self.prints.get() + 1);
    }

    fn request_authentication(&self, _: WebView, request: AuthenticationRequest) {
        self.asked.set(self.asked.get() + 1);
        if let Some(Some(password)) = self.passwords.borrow_mut().pop() {
            request.authenticate("bob".into(), password.into());
        }
    }
}

struct Browser {
    servo: Servo,
    webview: WebView,
    page: Rc<Page>,
}

impl Browser {
    fn wait_until(&self, done: impl Fn() -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        while !done() {
            assert!(Instant::now() < deadline, "timed out");
            self.servo.spin_event_loop();
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn open(&self, url: Url) {
        self.page.is_loaded.set(false);
        self.webview.load(url);
        self.wait_until(|| self.page.is_loaded.get());
    }

    fn evaluate(&self, script: &str) -> JSValue {
        let answer = Rc::new(RefCell::new(None));
        let slot = answer.clone();
        self.webview.evaluate_javascript(script, move |result| {
            *slot.borrow_mut() = Some(result);
        });
        self.wait_until(|| answer.borrow().is_some());
        answer.take().unwrap().unwrap()
    }

    fn text(&self, script: &str) -> String {
        match self.evaluate(&format!("String({script})")) {
            JSValue::String(text) => text,
            other => panic!("{other:?}"),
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

    fn click(&self, x: f32, y: f32) {
        let point = DevicePoint::new(x, y).into();
        self.webview
            .notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(point)));
        for action in [MouseButtonAction::Down, MouseButtonAction::Up] {
            let event = MouseButtonEvent::new(action, MouseButton::Primary, point);
            self.webview
                .notify_input_event(InputEvent::MouseButton(event));
        }
    }

    /// Whether the page would take the files there.
    fn drag(&self, action: FileDragAction, y: f32, types: &[&str]) -> bool {
        let point = (action != FileDragAction::Leave).then(|| DevicePoint::new(20.0, y).into());
        let event = InputEvent::FileDrag(FileDragEvent {
            action,
            point,
            screen_point: None,
            types: types.iter().map(ToString::to_string).collect(),
        });
        self.is_taken(self.webview.notify_input_event(event))
    }

    fn drop_files(&self, y: f32, files: &[PathBuf]) -> bool {
        let types = vec![String::new(); files.len()];
        let point = DevicePoint::new(20.0, y).into();
        self.is_taken(self.webview.drop_files(files.to_vec(), point, None, types))
    }

    fn is_taken(&self, id: InputEventId) -> bool {
        let find = || {
            let answers = self.page.answers.borrow();
            answers.iter().find(|(answered, _)| *answered == id).map(|(_, result)| *result)
        };
        self.wait_until(|| find().is_some());
        find().unwrap().contains(InputEventResult::Consumed)
    }

    fn find(&self, words: &str, action: &str) -> String {
        self.text(&format!("({FIND})({words:?}, {action:?})"))
    }
}

/// Answers with `Welcome` to bob with the password `right`.
fn answer(stream: TcpStream) {
    let mut reader = BufReader::new(stream);
    loop {
        let mut request = String::new();
        while !request.ends_with("\r\n\r\n") {
            if reader.read_line(&mut request).unwrap_or(0) == 0 {
                return;
            }
        }
        // bob:right in base64.
        let is_bob = request.contains("Ym9iOnJpZ2h0");
        let (status, body) = if is_bob {
            ("200 OK", "Welcome")
        } else {
            (
                "401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"",
                "No",
            )
        };
        let answer = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nCache-Control: no-store\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        if reader.get_mut().write_all(answer.as_bytes()).is_err() {
            return;
        }
    }
}

fn html(text: &str) -> Url {
    let mut url = Url::parse("data:text/html,").unwrap();
    let text: String = url::form_urlencoded::byte_serialize(text.as_bytes()).collect();
    url.set_path(&format!("text/html,{}", text.replace('+', "%20")));
    url
}

#[test]
fn choosing() {
    let file = std::env::temp_dir().join(format!("sanderling-chosen-{}.txt", std::process::id()));
    std::fs::write(&file, "hello").unwrap();
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(400, 400)).unwrap());
    let servo = ServoBuilder::default()
        .preferences(Preferences {
            dom_entries_api_enabled: true,
            ..Preferences::default()
        })
        .build();
    let page = Rc::new(Page {
        file: file.clone(),
        ..Page::default()
    });
    let webview = WebViewBuilder::new(&servo, context.clone())
        .delegate(page.clone())
        .url(html(INPUTS))
        .build();
    webview.show();
    let browser = Browser {
        servo,
        webview,
        page,
    };
    let page = &browser.page;
    browser.wait_until(|| page.is_loaded.get());
    // A click finds only what has been painted.
    browser.webview.evaluate_javascript("document.body.style.color = 'navy'", |_| {});
    browser.wait_until(|| page.is_painted.get());

    assert_eq!(browser.text("file.validity.valueMissing"), "true");
    browser.click(20.0, 20.0);
    browser.wait_for("events", "input file,change file");
    assert_eq!(browser.text("file.files[0].size"), "5");
    assert_eq!(browser.text("file.validity.valueMissing"), "false");
    browser.evaluate("file.files[0].text().then((text) => window.contents = text); 0");
    browser.wait_for("window.contents", "hello");
    browser.evaluate("events.length = 0");
    browser.click(20.0, 70.0);
    browser.wait_for("events", "input color,change color");
    assert_eq!(browser.text("color.value"), "#ff0010");

    // Files from another program. The page learns only what they are while they are over it.
    browser.open(html(SQUARES));
    browser.webview.evaluate_javascript("document.body.style.color = 'navy'", |_| {});
    page.is_painted.set(false);
    browser.wait_until(|| page.is_painted.get());
    let types = ["text/plain", ""];
    assert!(browser.drag(FileDragAction::Over, 20.0, &types));
    assert_eq!(browser.text("known"), "file text/plain,file , 0 files");
    assert!(browser.drag(FileDragAction::Over, 70.0, &types));
    assert!(!browser.drag(FileDragAction::Over, 200.0, &types));
    browser.drag(FileDragAction::Leave, 0.0, &[]);
    // The last one is the root element.
    assert_eq!(
        browser.text("events.splice(0)"),
        "dragenter square,dragenter file,dragleave square,dragenter ,dragleave file,dragleave "
    );
    let folder = file.with_extension("folder");
    std::fs::create_dir_all(folder.join("deep")).unwrap();
    std::fs::write(folder.join("deep/b.txt"), "b").unwrap();
    std::fs::write(folder.join("a.txt"), "a").unwrap();
    assert!(browser.drop_files(20.0, &[file.clone(), folder.clone()]));
    browser.wait_for("window.contents", "hello");
    let name_of = |path: &PathBuf| path.file_name().unwrap().to_str().unwrap().to_owned();
    let name = name_of(&folder);
    let got = browser.text("got");
    assert!(
        got == format!("a.txt,b.txt,{}, {name}: /{name}/a.txt,/{name}/deep", name_of(&file))
            || got == format!("a.txt,b.txt,{}, {name}: /{name}/deep,/{name}/a.txt", name_of(&file)),
        "{got}"
    );
    assert!(browser.webview.take_dropped_files().is_empty());
    // A file input takes them by itself, and only one if it is for one.
    browser.evaluate("events.length = 0");
    assert!(browser.drop_files(70.0, &[file.clone()]));
    browser.wait_for("events.slice(-2)", "input file,change file");
    assert_eq!(browser.text("file.files[0].name"), name_of(&file));
    // Where the page does not want them, the browser gets them back.
    assert!(!browser.drop_files(200.0, &[file.clone()]));
    assert_eq!(browser.webview.take_dropped_files(), [file.clone()]);
    std::fs::remove_dir_all(folder).unwrap();
    std::fs::remove_file(file).unwrap();

    // Words that go over elements and lines, but not over paragraphs, and none that are hidden.
    browser.open(html(WORDS));
    assert_eq!(browser.find("needle", "new"), "1,3");
    assert_eq!(browser.find("needle", "next"), "2,3");
    assert_eq!(browser.text("scrollY"), "0");
    assert_eq!(browser.find("needle", "next"), "3,3");
    assert_ne!(browser.text("scrollY"), "0");
    assert_eq!(browser.find("needle", "next"), "1,3");
    assert_eq!(browser.find("needle", "previous"), "3,3");
    // What is typed next goes on from there.
    assert_eq!(browser.find("needle (a+b", "new"), "1,1");
    assert_eq!(browser.find("nothing", "new"), "0,0");
    assert_eq!(browser.find("needle here", "new"), "1,1");
    assert_eq!(
        browser.text("document.documentElement.childElementCount"),
        "3"
    );
    browser.find("", "close");
    assert_eq!(
        browser.text("document.documentElement.childElementCount"),
        "2"
    );
    assert_eq!(
        browser.text("getSelection().toString().startsWith('needle')"),
        "true"
    );

    // Only a page for paper gets the styles for print.
    let style = "(({ width, breakBefore, breakInside }) => [width, breakBefore, breakInside, \
                 matchMedia('print').matches])(getComputedStyle(document.querySelector('p')))";
    browser.open(html(PAPER));
    assert_eq!(browser.text(style), "10px,auto,avoid,false");
    browser.evaluate("window.print(); 0");
    browser.wait_until(|| page.prints.get() == 1);
    let paper = Browser {
        servo: browser.servo.clone(),
        webview: WebViewBuilder::new(&browser.servo, context)
            .delegate(page.clone())
            .url(html(PAPER))
            .for_paper()
            .build(),
        page: page.clone(),
    };
    page.is_loaded.set(false);
    paper.wait_until(|| page.is_loaded.get());
    assert_eq!(paper.text(style), "20px,page,avoid,true");
    drop(paper);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let site = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(|| answer(stream));
        }
    });
    let body = "document.body.textContent";
    // No answer shows what the server says.
    browser.open(site.clone());
    assert_eq!((browser.text(body).as_str(), page.asked.get()), ("No", 1));
    *page.passwords.borrow_mut() = vec![Some("right"), Some("wrong")];
    browser.open(site.join("a").unwrap());
    assert_eq!(
        (browser.text(body).as_str(), page.asked.get()),
        ("Welcome", 3)
    );
    // The page does not learn the password, and is not asked for it again.
    assert_eq!(
        browser.text("location.pathname + document.URL.includes('right')"),
        "/afalse"
    );
    browser.open(site.join("b").unwrap());
    assert_eq!(
        (browser.text(body).as_str(), page.asked.get()),
        ("Welcome", 3)
    );
}
