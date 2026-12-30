//! Checks that a WebGL canvas that nothing was drawn in yet is see-through, as in other browsers. In
//! a file of its own, because a process can have only one Servo.
#![cfg(feature = "webgl")]

use std::cell::Cell;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    DeviceIntPoint, DeviceIntRect, DeviceIntSize, LoadStatus, Preferences, RenderingContext, Servo,
    ServoBuilder, SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(20);

/// Four canvases on a green page: without anything in it, without transparency, cleared to
/// something half transparent, and cleared to a colour.
const PAGE: &str = "<!DOCTYPE html><style>
    body { margin: 0; background: rgb(0, 255, 0) } canvas { float: left }
    </style><script>
    const add = (options, draw) => {
        const canvas = document.createElement('canvas');
        canvas.width = canvas.height = 100;
        document.body.append(canvas);
        const gl = canvas.getContext('webgl', options);
        if (!gl) document.title = 'no WebGL'; else if (draw) draw(gl);
    };
    const fill = (...color) => (gl) => { gl.clearColor(...color); gl.clear(gl.COLOR_BUFFER_BIT); };
    addEventListener('DOMContentLoaded', () => {
        add({ alpha: true });
        add({ alpha: false });
        add({ alpha: true }, fill(0, 0, .5, .5));
        add({ alpha: true }, fill(1, 0, 0, 1));
    });
    </script><body>";
const EXPECTED: [[u8; 3]; 4] = [[0, 255, 0], [0, 0, 0], [0, 128, 128], [255, 0, 0]];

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

fn wait_for_load(servo: &Servo, page: &Page) {
    let deadline = Instant::now() + TIMEOUT;
    while !page.is_loaded.get() {
        assert!(Instant::now() < deadline, "the page does not load");
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
    page.is_loaded.set(false);
}

fn colors(context: &SoftwareRenderingContext) -> [[u8; 3]; 4] {
    let area =
        DeviceIntRect::from_origin_and_size(DeviceIntPoint::zero(), DeviceIntSize::new(400, 100));
    let image = context.read_to_image(area).unwrap();
    [50, 150, 250, 350].map(|x| {
        let [red, green, blue, _] = image.get_pixel(x, 50).0;
        [red, green, blue]
    })
}

fn are_close(found: [[u8; 3]; 4]) -> bool {
    let (found, expected) = (found.as_flattened(), EXPECTED.as_flattened());
    found.iter().zip(expected).all(|(a, b)| a.abs_diff(*b) <= 2)
}

#[test]
fn empty_canvases_are_see_through() {
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(400, 100)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .preferences(Preferences {
            dom_webgl2_enabled: true,
            ..Default::default()
        })
        .build();
    let page = Rc::new(Page::default());
    let webview = WebViewBuilder::new(&servo, context.clone())
        .delegate(page.clone())
        .build();
    // The empty page it starts with.
    wait_for_load(&servo, &page);
    webview.load(Url::parse(&format!("data:text/html,{PAGE}")).unwrap());
    wait_for_load(&servo, &page);
    if cfg!(windows) && webview.page_title().as_deref() == Some("no WebGL") {
        return;
    }

    let deadline = Instant::now() + TIMEOUT;
    while !are_close(colors(&context)) {
        let found = colors(&context);
        assert!(
            Instant::now() < deadline,
            "{found:?} instead of {EXPECTED:?}"
        );
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
    // It stays like that.
    for _ in 0..100 {
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
    assert!(are_close(colors(&context)));
}
