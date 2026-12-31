//! Checks that pages which nobody has seen for a while make do with little memory, and go on as if
//! nothing had happened: their code is compiled again when they need it. All in one test, because a
//! process can have only one Servo.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    JSValue, LoadStatus, RenderingContext, Servo, ServoBuilder, SoftwareRenderingContext, WebView,
    WebViewBuilder, WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(60);

/// Much code, some of which ran so often that it has machine code, and some of which waits in the
/// middle. `check` calls all of it.
const PAGE: &str = r#"<!DOCTYPE html><meta charset=utf-8><canvas id=box width=20 height=20></canvas><script>
const made = [];
for (let i = 0; i < 3000; i++)
  made.push(new Function("times", `let sum = ${i}; for (let k = 0; k < times; k++) sum += (k * ${i}) % 7; return sum`));
const all = () => made.reduce((sum, one, i) => sum + one(10 + i % 5), 0);
class Counter {
  #count = 0;
  static of(...args) { return new this(...args); }
  constructor(step = 1) { this.step = step; }
  get count() { return this.#count; }
  turn() { this.#count += this.step; return this; }
}
const counter = Counter.of(3);
const often = (n) => { let sum = 0; for (let i = 0; i < n; i++) sum += counter.turn().step; return sum; };
function* numbers() { let n = 0; try { while (true) n += yield n; } finally { ended = true; } }
var ended = false;
const waits = numbers();
waits.next();
let at = 0;
let answer, answered;
const asked = new Promise((resolve) => answer = resolve);
(async (add) => { try { answered = await asked + add; } catch (error) { answered = String(error); } })(5);
box.getContext("2d").fillRect(5, 5, 10, 10);
const expected = all();
for (let i = 0; i < 2000; i++) often(20);
let ticks = 0;
setInterval(() => { ticks++; often(3); }, 100);
var check = () => {
  const before = counter.count;
  const wrong = [];
  if (all() !== expected) wrong.push("functions");
  if (often(100) !== 300 || counter.count !== before + 300) wrong.push("machine code");
  if (waits.next(4).value !== (at += 4) || waits.next(3).value !== (at += 3)) wrong.push("generator");
  if (box.getContext("2d").getImageData(10, 10, 1, 1).data[3] !== 255) wrong.push("canvas");
  if (new Function("return typeof check")() !== "function") wrong.push("new code");
  answer(37);
  return wrong.join() || "fine";
};
</script>"#;

#[derive(Default)]
struct Page {
    has_loaded: Cell<bool>,
}

impl WebViewDelegate for Page {
    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        self.has_loaded.set(status == LoadStatus::Complete);
    }

    fn notify_new_frame_ready(&self, view: WebView) {
        view.paint();
    }
}

fn wait_until(servo: &Servo, what: &str, mut is_done: impl FnMut() -> bool) {
    let deadline = Instant::now() + TIMEOUT;
    while !is_done() {
        assert!(Instant::now() < deadline, "timed out: {what}");
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
}

fn ask(servo: &Servo, view: &WebView, script: &str) -> JSValue {
    let answer = Rc::new(RefCell::new(None));
    let place = answer.clone();
    view.evaluate_javascript(script, move |value| *place.borrow_mut() = Some(value));
    wait_until(servo, script, || answer.borrow().is_some());
    answer.take().unwrap().unwrap()
}

fn text(servo: &Servo, view: &WebView, script: &str) -> String {
    let JSValue::String(text) = ask(servo, view, script) else {
        panic!("{script} gave no text");
    };
    text
}

#[test]
fn hidden_pages_rest_and_go_on() {
    let servo = ServoBuilder::default().build();
    let context = SoftwareRenderingContext::new(PhysicalSize::new(300, 200)).unwrap();
    context.make_current().unwrap();
    let encoded: String = url::form_urlencoded::byte_serialize(PAGE.as_bytes()).collect();
    let url = Url::parse(&format!("data:text/html,{}", encoded.replace('+', "%20"))).unwrap();
    let page = Rc::new(Page::default());
    let view = WebViewBuilder::new(&servo, Rc::new(context))
        .delegate(page.clone())
        .url(url)
        .build();
    wait_until(&servo, "loading", || page.has_loaded.get());

    view.hide();
    // A page rests after ten seconds.
    let hidden = Instant::now();
    wait_until(&servo, "a rest", || hidden.elapsed() > Duration::from_secs(12));
    // Its timers go on, though not as often.
    let ticks = |view| match ask(&servo, view, "ticks") {
        JSValue::Number(ticks) => ticks,
        other => panic!("{other:?}"),
    };
    let first = ticks(&view);
    wait_until(&servo, "timers", || ticks(&view) > first);
    assert_eq!(text(&servo, &view, "check()"), "fine", "while hidden");
    wait_until(&servo, "the async function", || {
        ask(&servo, &view, "answered") == JSValue::Number(42.0)
    });

    view.show();
    assert_eq!(text(&servo, &view, "check()"), "fine", "shown again");
    ask(&servo, &view, "waits.return(); 1");
    assert_eq!(ask(&servo, &view, "ended"), JSValue::Boolean(true));
}
