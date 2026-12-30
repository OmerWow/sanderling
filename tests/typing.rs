//! A page that needs longer for each key than the next one takes to come has to hear of other things
//! in between. Editors and React send messages to themselves for much of their work. One test, because
//! a process can have only one engine.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    Code, InputEvent, JSValue, Key, KeyState, KeyboardEvent, LoadStatus, Location, Modifiers,
    RenderingContext, Servo, ServoBuilder, SoftwareRenderingContext, WebView, WebViewBuilder,
    WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Default)]
struct Page {
    is_loaded: Cell<bool>,
}

impl WebViewDelegate for Page {
    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        self.is_loaded.set(status == LoadStatus::Complete);
    }

    fn notify_new_frame_ready(&self, webview: WebView) {
        webview.paint();
    }
}

fn wait_until(servo: &Servo, what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + TIMEOUT;
    while !done() {
        assert!(Instant::now() < deadline, "timed out: {what}");
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
}

const KEYS: usize = 30;

/// Notes after how many keys each message arrives that was sent for one.
const PAGE: &str = "<body><script>
    let keys = 0;
    const arrivals = [];
    const channel = new MessageChannel();
    channel.port1.onmessage = event => arrivals.push(keys - event.data);
    addEventListener('keydown', () => {
        channel.port2.postMessage(++keys);
        const start = performance.now();
        while (performance.now() - start < 60);
    });
</script>";

/// Sends itself many messages, of which the first takes longer than messages wait for input.
const FLOOD: &str = "
    var took = 0;
    var got = 0;
    var start = performance.now();
    onmessage = () => {
        if (++got == 1) {
            const start = performance.now();
            while (performance.now() - start < 150);
        }
        if (got == 80000) took = performance.now() - start;
    };
    for (let i = 0; i < 80000; i++) postMessage(i, '*');
    0";

#[test]
fn messages_arrive_while_typing() {
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(400, 400)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default().build();
    let page = Rc::new(Page::default());
    let address = Url::parse(&format!("data:text/html,{PAGE}")).unwrap();
    let webview = WebViewBuilder::new(&servo, context)
        .delegate(page.clone())
        .url(address)
        .build();
    wait_until(&servo, "page load", || page.is_loaded.get());
    let evaluate = |script: &str| {
        let result = Rc::new(RefCell::new(None));
        let slot = result.clone();
        webview.evaluate_javascript(script, move |value| *slot.borrow_mut() = Some(value));
        wait_until(&servo, script, || result.borrow().is_some());
        result.borrow_mut().take().unwrap().unwrap()
    };

    for _ in 0..KEYS {
        webview.notify_input_event(InputEvent::Keyboard(KeyboardEvent::new_without_event(
            KeyState::Down,
            Key::Character("a".into()),
            Code::KeyA,
            Location::Standard,
            Modifiers::empty(),
            false,
            false,
        )));
        let next = Instant::now() + Duration::from_millis(30);
        while Instant::now() < next {
            servo.spin_event_loop();
            thread::sleep(Duration::from_millis(1));
        }
    }
    wait_until(&servo, "all messages", || {
        evaluate("arrivals.length") == JSValue::Number(KEYS as f64)
    });
    let JSValue::Number(longest) = evaluate("Math.max(...arrivals)") else {
        panic!("not a number");
    };
    assert!(longest <= 8., "a message arrived after {longest} more keys");

    // Without any keys, thousands of waiting messages must not be searched again for each one.
    evaluate(FLOOD);
    wait_until(&servo, "80,000 messages", || {
        evaluate("took") != JSValue::Number(0.)
    });
    let JSValue::Number(took) = evaluate("took") else {
        panic!("not a number");
    };
    assert!(took < 5_000., "80,000 messages took {took} ms");
}
