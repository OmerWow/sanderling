//! Checks that drawing a context-less canvas whose width times height overflows a u32 does not
//! crash the page. Such a canvas has no bitmap, so `width * height` wrapping to a small number
//! once left `Snapshot::cleared` with an empty buffer behind a large size, and drawing it reached
//! past the buffer and panicked the Canvas thread (found by a security audit, 2026-12-28: a page
//! passed a 65536 x 65536 context-less canvas to drawImage).

use std::cell::RefCell;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    Preferences, RenderingContext, ServoBuilder, SoftwareRenderingContext, WebView, WebViewBuilder,
    WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(20);

/// Draws context-less canvases whose area overflows a u32 (65536 * 65536 wraps to 0, and
/// 65536 * 65537 wraps to 65536) onto a real 2D canvas. Each is blank, so nothing is painted and
/// the page keeps running; a crash would stop the title from ever changing to "survived".
const PAGE: &str = r#"<!DOCTYPE html><title>started</title><script>
try {
    const target = document.createElement("canvas");
    target.width = target.height = 64;
    const context = target.getContext("2d");

    for (const [w, h] of [[65536, 65536], [65536, 65537], [65537, 65536], [300, 150]]) {
        const source = document.createElement("canvas");
        source.width = w;
        source.height = h;
        // No getContext on `source`: it has no bitmap of its own.
        context.drawImage(source, 0, 0);
    }

    // The destination context still works after the degenerate draws.
    context.fillStyle = "rgb(9 0 0)";
    context.fillRect(0, 0, 1, 1);
    const red = context.getImageData(0, 0, 1, 1).data[0];
    document.title = red === 9 ? "survived" : "wrong pixel " + red;
} catch (error) {
    document.title = "threw " + error;
}
</script>"#;

#[derive(Default)]
struct Page {
    title: RefCell<Option<String>>,
}

impl WebViewDelegate for Page {
    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        self.title.replace(title);
    }

    fn notify_new_frame_ready(&self, webview: WebView) {
        webview.paint();
    }
}

#[test]
fn a_context_less_canvas_whose_area_overflows_does_not_crash() {
    let path = std::env::temp_dir().join(format!("canvas-wrap-{}.html", std::process::id()));
    std::fs::write(&path, PAGE).unwrap();
    let context: Rc<dyn RenderingContext> =
        Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(800, 600)).unwrap());
    let servo = ServoBuilder::default()
        .preferences(Preferences::default())
        .build();
    let page = Rc::new(Page::default());
    let _webview = WebViewBuilder::new(&servo, context)
        .url(Url::from_file_path(&path).unwrap())
        .delegate(page.clone())
        .build();
    let start = Instant::now();
    let is_waiting = || matches!(page.title.borrow().as_deref(), None | Some("" | "started"));
    while is_waiting() && start.elapsed() < TIMEOUT {
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(5));
    }
    let _ = std::fs::remove_file(&path);
    assert_eq!(page.title.borrow().as_deref(), Some("survived"));
}
