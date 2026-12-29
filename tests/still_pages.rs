//! Checks that a page which has come to rest gives back what is only needed for drawing, that it
//! looks the same afterwards, and that it can go on.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    DeviceIntPoint, DeviceIntRect, DeviceIntSize, GenericCallback, RenderingContext, Servo,
    ServoBuilder, SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const SIZE: u32 = 400;

/// The blur is drawn into a texture of its own first.
const PAGE: &str = "data:text/html,<!DOCTYPE html><body style='margin: 0; background: white'>
    <div id=box style='width: 200px; height: 200px; margin: 50px; background: green;
    filter: blur(4px)'></div>";

struct Page {
    context: Rc<SoftwareRenderingContext>,
    paints: Cell<usize>,
}

impl Page {
    fn pixels(&self) -> Vec<u8> {
        let area = DeviceIntRect::from_origin_and_size(
            DeviceIntPoint::zero(),
            DeviceIntSize::new(SIZE as i32, SIZE as i32),
        );
        self.context.read_to_image(area).unwrap().into_raw()
    }

    /// The colour in the middle of the box.
    fn middle(&self) -> [u8; 4] {
        let start = ((150 * SIZE + 150) * 4) as usize;
        self.pixels()[start..start + 4].try_into().unwrap()
    }
}

impl WebViewDelegate for Page {
    fn notify_new_frame_ready(&self, webview: WebView) {
        webview.paint();
        self.paints.set(self.paints.get() + 1);
    }
}

fn wait(servo: &Servo, what: &str, is_done: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_done() {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "timed out: {what}"
        );
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
}

fn wait_until_still(servo: &Servo, page: &Page) {
    let last = Cell::new((page.paints.get(), Instant::now()));
    wait(servo, "the page comes to rest", || {
        if last.get().0 != page.paints.get() {
            last.set((page.paints.get(), Instant::now()));
        }
        last.get().1.elapsed() > Duration::from_millis(500)
    });
}

/// How many bytes of textures there are for drawing, with their depth buffers.
fn drawing_memory(servo: &Servo) -> usize {
    let (sender, receiver) = mpsc::channel();
    let callback = GenericCallback::new(move |result| {
        let _ = sender.send(result);
    });
    servo.create_memory_report(callback.unwrap());
    let result = Cell::new(None);
    wait(servo, "the memory report", || {
        result.set(receiver.try_recv().ok());
        let answer = result.take();
        let is_there = answer.is_some();
        result.set(answer);
        is_there
    });
    let report = result.take().unwrap().unwrap();
    (report.results.iter())
        .flat_map(|process| &process.reports)
        .filter(|report| {
            report.path[0] == "webrender-graphics"
                && ["render-targets", "depth"].contains(&report.path[1].as_str())
        })
        .map(|report| report.size)
        .sum()
}

#[test]
fn still_page_gives_back_textures() {
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(SIZE, SIZE)).unwrap());
    let servo = ServoBuilder::default().build();
    let page = Rc::new(Page {
        context: context.clone(),
        paints: Cell::default(),
    });
    let webview = WebViewBuilder::new(&servo, context)
        .url(Url::parse(PAGE).unwrap())
        .delegate(page.clone())
        .build();
    wait(&servo, "the box shows", || {
        page.middle() == [0, 128, 0, 255]
    });
    wait_until_still(&servo, &page);
    let before = drawing_memory(&servo);
    let pixels = page.pixels();

    servo.release_render_targets();
    wait_until_still(&servo, &page);
    let after = drawing_memory(&servo);
    println!("{before} bytes for drawing, {after} afterwards");
    assert!(
        after < before / 2,
        "{before} bytes before, {after} afterwards"
    );
    assert!(page.pixels() == pixels, "the page looks different");

    // Asking again changes nothing, and does not paint for ever.
    let paints = page.paints.get();
    servo.release_render_targets();
    wait_until_still(&servo, &page);
    assert!(page.paints.get() <= paints + 1);

    for (color, expected) in [("red", [255, 0, 0, 255]), ("blue", [0, 0, 255, 255])] {
        webview.evaluate_javascript(format!("box.style.background = '{color}'"), |_| {});
        // Also while the page still draws.
        servo.release_render_targets();
        wait(&servo, "the box changes", || page.middle() == expected);
    }
}
