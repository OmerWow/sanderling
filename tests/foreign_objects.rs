//! Checks HTML inside an inline `<svg>`, in `<foreignObject>`. The labels of diagrams are there, and
//! those of Mermaid on GitHub were missing. All in one test, because a process can have only one
//! Servo.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    JSValue, LoadStatus, Preferences, RenderingContext, Servo, ServoBuilder,
    SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(20);

/// Scripts with what they give, in this order. Chromium gives the same.
const CHECKS: &[(&str, &str)] = &[
    // The transform of the group and `viewBox` count.
    ("place(inner)", "30 20 40 40"),
    ("place(object)", "30 20 40 40"),
    ("space(group)", "5 5 20 20"),
    ("at(50, 40)", "inner"),
    // A label has a size before its element has one, and is not wrapped then.
    (
        "near(text.getBoundingClientRect().width, span.offsetWidth)",
        "true",
    ),
    ("text.offsetHeight", "20"),
    ("fit()", "true"),
    // Percentages refer to the drawing around it.
    (
        "place(document.querySelectorAll('switch div')[0])",
        "0 200 100 50",
    ),
    (
        "place(document.querySelectorAll('svg svg div')[0])",
        "125 250 25 50",
    ),
    // Changes of attributes and styles around it, before anything is drawn.
    (
        "group.setAttribute('transform', 'translate(20, 5)'), place(inner)",
        "50 20 40 40",
    ),
    ("object.setAttribute('x', 0), place(inner)", "40 20 40 40"),
    (
        "first.setAttribute('viewBox', '0 0 200 100'), place(inner)",
        "20 10 20 20",
    ),
    (
        "first.setAttribute('viewBox', '0 0 100 50'), place(inner)",
        "40 20 40 40",
    ),
    ("place(late)", "0 0 0 0"),
    (
        "around.classList.remove('hidden'), place(late)",
        "0 300 20 20",
    ),
    ("styled.classList.add('moved'), place(late)", "40 300 20 20"),
    // What is in it can change and go.
    ("text.textContent = '', text.offsetWidth", "0"),
    (
        "text.textContent = 'Some label', near(text.offsetWidth, span.offsetWidth)",
        "true",
    ),
    ("space(own)", "0 0 100 60"),
    (
        "own.width.baseVal.value + ' ' + own",
        "100 [object SVGForeignObjectElement]",
    ),
    // The `<style>` of a drawing counts for the page.
    ("getComputedStyle(line).margin", "0px"),
    (
        "rules.sheet.cssRules.length + ' ' + (rules.sheet.ownerNode === rules)",
        "2 true",
    ),
    (
        "rules.sheet.insertRule('#line { margin: 3px }', 2), getComputedStyle(line).margin",
        "0px",
    ),
    (
        "rules.sheet.insertRule('#fifth #line { margin: 3px }', 3), getComputedStyle(line).margin",
        "3px",
    ),
    (
        "rules.media = 'print', getComputedStyle(line).marginTop",
        "20px",
    ),
    ("rules.media = '', getComputedStyle(line).margin", "3px"),
    (
        "rules.textContent = '#line { margin: 5px }', getComputedStyle(line).margin",
        "5px",
    ),
    ("rules.remove(), getComputedStyle(line).marginTop", "20px"),
    // Unlike the one of HTML, it has no such event.
    ("loads", "html loaded"),
    // The order in the page counts, not that in which they came.
    ("order(['d', 'b', 'a', 'c', 'e'])", "a b c d e, last e"),
    ("a.remove(), e.remove(), order(['bb'])", "b bb c d, last d"),
];

#[derive(Default)]
struct Page {
    is_loaded: Cell<bool>,
}

impl WebViewDelegate for Page {
    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        if status == LoadStatus::Complete {
            self.is_loaded.set(true);
        }
    }

    fn notify_new_frame_ready(&self, webview: WebView) {
        webview.paint();
    }
}

fn wait_until(servo: &Servo, what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < TIMEOUT, "timed out: {what}");
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn diagrams_have_labels() {
    // The same as in src/browser.rs.
    stylo_static_prefs::set_pref!("layout.css.svg-properties.enabled", true);
    stylo_static_prefs::set_pref!("layout.css.transform-box.enabled", true);
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(400, 500)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .preferences(Preferences::default())
        .build();
    let page = Rc::new(Page::default());
    let webview = WebViewBuilder::new(&servo, context.clone())
        .delegate(page.clone())
        .build();
    wait_until(&servo, "the empty page it starts with", || {
        page.is_loaded.get()
    });
    page.is_loaded.set(false);
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pages/foreign_objects.html");
    webview.load(Url::from_file_path(file).unwrap());
    wait_until(&servo, "page load", || page.is_loaded.get());

    let run = |script: &str| {
        let result = Rc::new(RefCell::new(None));
        let answer = result.clone();
        webview.evaluate_javascript(format!("String(({script}))"), move |value| {
            *answer.borrow_mut() = Some(value);
        });
        wait_until(&servo, script, || result.borrow().is_some());
        match result.take().unwrap() {
            Ok(JSValue::String(text)) => text,
            other => format!("{other:?}"),
        }
    };
    let color = |x, y| {
        // From the bottom, as in OpenGL.
        let area = servo::DeviceIntRect::from_origin_and_size(
            servo::DeviceIntPoint::new(x, 499 - y),
            servo::DeviceIntSize::new(1, 1),
        );
        let [red, green, blue, _] = context.read_to_image(area).unwrap().get_pixel(0, 0).0;
        [red, green, blue]
    };
    const GREEN: [u8; 3] = [0, 128, 0];
    const YELLOW: [u8; 3] = [255, 255, 0];
    const WHITE: [u8; 3] = [255; 3];

    wait_until(&servo, "HTML over a drawing", || color(50, 40) == GREEN);
    assert_eq!(color(90, 40), YELLOW, "beside it is the drawing");
    assert_eq!(color(262, 28), GREEN, "text with the drawing's own style");
    assert_eq!(color(280, 38), WHITE, "text is there only once");

    let wrong: Vec<_> = CHECKS
        .iter()
        .map(|(script, expected)| (script, run(script), expected))
        .filter(|(_, result, expected)| result != *expected)
        .collect();
    assert!(wrong.is_empty(), "script, result, expected: {wrong:#?}");

    wait_until(&servo, "it moves", || {
        color(75, 40) == GREEN && color(35, 40) == YELLOW
    });
    wait_until(&servo, "it comes into sight", || color(50, 310) == GREEN);
    assert_eq!(color(25, 225), GREEN);
    assert_eq!(color(75, 225), WHITE, "too wide and cut off");
    assert_eq!(color(140, 275), GREEN, "in an inner svg");
    assert_eq!(color(110, 275), WHITE);
    assert_eq!(color(180, 280), WHITE, "not what is for other software");

    run("around.setAttribute('opacity', 0.5)");
    wait_until(&servo, "it is half transparent", || {
        color(50, 310)[0].abs_diff(128) < 3
    });
    run("object.remove()");
    wait_until(&servo, "it is gone", || color(75, 40) == YELLOW);
    run("around.classList.add('hidden')");
    wait_until(&servo, "it is hidden", || color(50, 310) == WHITE);
}
