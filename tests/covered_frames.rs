//! Who hears of the mouse where a frame and something else of the page overlap. One test, because a process can have only one engine.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    DeviceIntRect, DeviceIntSize, DevicePoint, InputEvent, JSValue, LoadStatus, MouseButton,
    MouseButtonAction, MouseButtonEvent, RenderingContext, Servo, ServoBuilder,
    SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate, WheelDelta, WheelEvent,
    WheelMode,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(20);

/// Google Maps puts an invisible frame behind each map, to notice when the map changes its size.
const PAGE: &str = r##"<!DOCTYPE html>
<style>
  body { margin: 0; height: 2000px }
  #map, #ad { position: relative; width: 200px; height: 100px }
  #map > div { position: absolute; z-index: 0; inset: 0 }
  #plus { position: absolute; right: 0; bottom: 0; width: 40px; height: 40px; background: #00f }
  iframe { position: absolute; inset: 0; width: 100%; height: 100%; border: 0 }
  #map iframe { z-index: -1; opacity: 0 }
  #ad > div { position: absolute; width: 50px; height: 50px }
  #veil { left: 50px; pointer-events: none; background: #ff08 }
  #moved { transform: translateX(150px) }
  #glass { position: absolute; top: 200px; width: 200px; height: 100px }
  #glass iframe { pointer-events: none }
</style>
<div id="map"><div id="pane"><button id="plus">+</button></div><iframe></iframe></div>
<div id="ad"><iframe></iframe><div id="menu"></div><div id="veil"></div><div id="moved"></div></div>
<div id="glass"><iframe></iframe></div>
<script>
  let heard = [];
  onmessage = (event) => heard.push(event.data);
  for (const name of ["click", "wheel"]) {
    addEventListener(name, (event) => heard.push(name + " " + event.target.id), { passive: true });
  }
  for (const frame of document.querySelectorAll("iframe")) {
    frame.srcdoc = `<body style="margin: 0; height: 900px; background: #0f0"><script>
      for (const name of ["click", "wheel"]) {
        addEventListener(name, () => parent.postMessage(name + " in frame", "*"), { passive: true });
      }
      addEventListener("scroll", () => parent.postMessage("frame scrolls", "*"));
    <\/script>`;
  }
</script>"##;

/// Places in the window and their colours, once everything is painted.
const SHOWN: [(u32, u32, [u8; 4]); 2] = [(165, 65, [0, 0, 255, 255]), (120, 180, [0, 255, 0, 255])];

struct Page {
    context: Rc<SoftwareRenderingContext>,
    is_loaded: Cell<bool>,
    is_shown: Cell<bool>,
}

impl WebViewDelegate for Page {
    fn notify_new_frame_ready(&self, webview: WebView) {
        webview.paint();
        let window = DeviceIntRect::from_size(DeviceIntSize::new(400, 400));
        let picture = self.context.read_to_image(window).unwrap();
        let is_shown = SHOWN
            .iter()
            .all(|(x, y, color)| picture.get_pixel(*x, *y).0 == *color);
        self.is_shown.set(is_shown);
    }

    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        self.is_loaded.set(status == LoadStatus::Complete);
    }
}

struct Browser {
    servo: Servo,
    webview: WebView,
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

    fn spin_for(&self, time: Duration) {
        let end = Instant::now() + time;
        self.wait_until(|| Instant::now() >= end);
    }

    fn text(&self, script: &str) -> String {
        let answer = Rc::new(RefCell::new(None));
        let slot = answer.clone();
        let script = format!("String({script})");
        self.webview.evaluate_javascript(script, move |result| {
            *slot.borrow_mut() = Some(result);
        });
        self.wait_until(|| answer.borrow().is_some());
        match answer.take() {
            Some(Ok(JSValue::String(text))) => text,
            other => panic!("{other:?}"),
        }
    }

    /// What was heard, once there is something.
    fn heard(&self) -> String {
        let deadline = Instant::now() + TIMEOUT;
        while self.text("heard.length") == "0" {
            assert!(Instant::now() < deadline, "nothing heard");
        }
        self.spin_for(Duration::from_millis(100));
        self.text("heard.splice(0).join()")
    }

    fn click(&self, x: f32, y: f32) -> String {
        self.button(MouseButtonAction::Down, x, y);
        self.button(MouseButtonAction::Up, x, y);
        self.heard()
    }

    fn wheel(&self, x: f32, y: f32) -> String {
        let delta = WheelDelta {
            x: 0.0,
            y: -50.0,
            z: 0.0,
            mode: WheelMode::DeltaPixel,
        };
        let point = DevicePoint::new(x, y).into();
        self.webview
            .notify_input_event(InputEvent::Wheel(WheelEvent::new(
                delta,
                point,
                Default::default(),
            )));
        self.heard()
    }

    fn button(&self, action: MouseButtonAction, x: f32, y: f32) {
        let point = DevicePoint::new(x, y).into();
        let event = MouseButtonEvent::new(action, MouseButton::Primary, point);
        self.webview
            .notify_input_event(InputEvent::MouseButton(event));
    }
}

#[test]
fn covered_frames() {
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(400, 400)).unwrap());
    let servo = ServoBuilder::default().build();
    let page = Rc::new(Page {
        context: context.clone(),
        is_loaded: Cell::new(false),
        is_shown: Cell::new(false),
    });
    let mut url = Url::parse("data:text/html,").unwrap();
    let text: String = url::form_urlencoded::byte_serialize(PAGE.as_bytes()).collect();
    url.set_path(&format!("text/html,{}", text.replace('+', "%20")));
    let webview = WebViewBuilder::new(&servo, context)
        .delegate(page.clone())
        .url(url)
        .build();
    webview.show();
    let browser = Browser { servo, webview };
    browser.wait_until(|| page.is_loaded.get());
    // A click finds only what has been painted, and the first pictures can be empty ones.
    browser.wait_until(|| page.is_shown.get());

    // Behind the map, and seen only through it.
    assert_eq!(browser.click(100.0, 50.0), "click pane");
    assert_eq!(browser.click(180.0, 80.0), "click plus");

    // Beside, on and under what lies over a frame.
    assert_eq!(browser.click(120.0, 180.0), "click in frame");
    assert_eq!(browser.click(20.0, 120.0), "click menu");
    assert_eq!(browser.click(170.0, 120.0), "click moved");
    assert_eq!(browser.click(70.0, 120.0), "click in frame");

    // A frame that wants no mouse.
    assert_eq!(browser.click(100.0, 250.0), "click glass");

    // Last, because it scrolls. The page scrolls, not the frame behind the map.
    assert!(browser.wheel(120.0, 180.0).contains("wheel in frame"));
    browser.spin_for(Duration::from_millis(500));
    browser.text("heard = []");
    assert_eq!(browser.wheel(100.0, 50.0), "wheel pane");
    browser.wait_until(|| browser.text("scrollY > 0") == "true");
}
