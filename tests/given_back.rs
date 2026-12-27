//! Checks that a page which moves stays visible while the browser gives memory back.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    DeviceIntPoint, DeviceIntRect, DeviceIntSize, RenderingContext, Servo, ServoBuilder,
    SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const SIZE: u32 = 400;
const GREEN: [u8; 4] = [0, 128, 0, 255];

/// Green everywhere, with a box that changes all the time.
const PAGE: &str = "data:text/html,<!DOCTYPE html><body style='margin: 0; background: green'>
    <canvas id=box width=100 height=100 style='position: absolute; left: 200px; top: 200px'></canvas>
    <script>
    const context = box.getContext('2d');
    let step = 0;
    const draw = () => {
      context.fillStyle = `rgb(${step++ % 256}, 0, 0)`;
      context.fillRect(0, 0, 100, 100);
      requestAnimationFrame(draw);
    };
    draw();
    </script>";

struct Page {
    context: Rc<SoftwareRenderingContext>,
    paints: Cell<usize>,
    /// What else than the page was painted since `paints` was last zero.
    others: RefCell<Vec<[u8; 4]>>,
}

impl WebViewDelegate for Page {
    fn notify_new_frame_ready(&self, webview: WebView) {
        webview.paint();
        let area = DeviceIntRect::from_origin_and_size(
            DeviceIntPoint::new(50, 50),
            DeviceIntSize::new(1, 1),
        );
        let color = self.context.read_to_image(area).unwrap().get_pixel(0, 0).0;
        self.paints.set(self.paints.get() + 1);
        if color != GREEN {
            self.others.borrow_mut().push(color);
        }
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

#[test]
fn moving_page_stays_visible() {
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(SIZE, SIZE)).unwrap());
    let servo = ServoBuilder::default().build();
    let page = Rc::new(Page {
        context: context.clone(),
        paints: Cell::default(),
        others: RefCell::default(),
    });
    let _webview = WebViewBuilder::new(&servo, context)
        .url(Url::parse(PAGE).unwrap())
        .delegate(page.clone())
        .build();
    wait(&servo, "the page moves", || {
        page.paints.get() > page.others.borrow().len() + 10
    });
    page.others.borrow_mut().clear();
    for _ in 0..30 {
        servo.release_memory();
        page.paints.set(0);
        wait(&servo, "the page goes on", || page.paints.get() > 5);
    }
    assert_eq!(*page.others.borrow(), Vec::<[u8; 4]>::new());
}
