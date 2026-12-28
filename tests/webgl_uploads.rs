//! Checks that what a page in a process of its own uploads to WebGL arrives whole and in order,
//! whether it travels in the messages or in shared memory. All in one test, because a process can
//! have only one Servo.
#![cfg(target_os = "linux")]

use std::cell::RefCell;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    Opts, Preferences, RenderingContext, ServoBuilder, SoftwareRenderingContext, WebView,
    WebViewBuilder, WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(60);

/// Makes many uploads of a kind without anything between them that the page waits for. Then reads
/// all of them back.
const PAGE: &str = r#"data:text/html,<script>
const gl = document.createElement("canvas").getContext("webgl2");
const bytes = (length, seed) => new Uint8Array(length).map((_, at) => at * 7 + seed * 13);
const same = (a, b) => a.length === b.length && a.every((value, at) => value === b[at]);
const wrong = [];

for (const size of [1, 64, 4096, 4097, 20000, 65536, 70000]) {
    const buffers = [];
    for (let i = 0; i < 200; i++) {
        buffers.push(gl.createBuffer());
        gl.bindBuffer(gl.ARRAY_BUFFER, buffers[i]);
        gl.bufferData(gl.ARRAY_BUFFER, bytes(size, i), gl.STATIC_DRAW);
        if (i % 2) gl.bufferSubData(gl.ARRAY_BUFFER, size >> 1, bytes(size - (size >> 1), i + 1));
    }
    buffers.forEach((buffer, i) => {
        const expected = bytes(size, i), found = new Uint8Array(size);
        if (i % 2) expected.set(bytes(size - (size >> 1), i + 1), size >> 1);
        gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
        gl.getBufferSubData(gl.ARRAY_BUFFER, 0, found);
        if (!same(found, expected)) wrong.push(`buffer ${i} of ${size}`);
        gl.deleteBuffer(buffer);
    });
}

/* Buffers of a size without data. */
const buffer = gl.createBuffer();
gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
gl.bufferData(gl.ARRAY_BUFFER, bytes(5000, 1), gl.STATIC_DRAW);
for (const size of [2 ** 30 + 1, 2 ** 40, 2 ** 48, Number.MAX_SAFE_INTEGER]) {
    gl.bufferData(gl.ARRAY_BUFFER, size, gl.STATIC_DRAW);
    if (gl.getError() !== gl.OUT_OF_MEMORY) wrong.push(`no error for ${size} bytes`);
}
for (const size of [5000, 200 << 20, 4]) {
    gl.bufferData(gl.ARRAY_BUFFER, size, gl.STATIC_DRAW);
    gl.bufferSubData(gl.ARRAY_BUFFER, size - 2, bytes(2, 5));
    const found = new Uint8Array(4);
    gl.getBufferSubData(gl.ARRAY_BUFFER, size - 4, found);
    if (!same(found, new Uint8Array([0, 0, ...bytes(2, 5)]))) wrong.push(`${size} zeros`);
}
gl.deleteBuffer(buffer);

gl.bindFramebuffer(gl.FRAMEBUFFER, gl.createFramebuffer());
for (const side of [1, 32, 33, 100, 140]) {
    const textures = [];
    for (let i = 0; i < 150; i++) {
        textures.push(gl.createTexture());
        gl.bindTexture(gl.TEXTURE_2D, textures[i]);
        gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, side, side);
        gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, side, side, gl.RGBA, gl.UNSIGNED_BYTE,
            bytes(side * side * 4, i));
    }
    textures.forEach((texture, i) => {
        const found = new Uint8Array(side * side * 4);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
        gl.readPixels(0, 0, side, side, gl.RGBA, gl.UNSIGNED_BYTE, found);
        if (!same(found, bytes(side * side * 4, i))) wrong.push(`texture ${i} of ${side}`);
        gl.deleteTexture(texture);
    });
}
const error = gl.getError();
if (error) wrong.push(`error ${error}`);
document.title = wrong.length ? "wrong: " + wrong.slice(0, 5) : "right";
</script>"#;

#[derive(Default)]
struct Page {
    title: RefCell<Option<String>>,
}

impl WebViewDelegate for Page {
    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        // A page that starts has an empty title.
        if let Some(title) = title.filter(|title| !title.is_empty()) {
            *self.title.borrow_mut() = Some(title);
        }
    }

    fn notify_crashed(&self, _: WebView, reason: String, _: Option<String>) {
        *self.title.borrow_mut() = Some(format!("crashed: {reason}"));
    }
}

#[test]
fn uploads_arrive() {
    // SAFETY: no other thread is running yet that reads it.
    unsafe {
        std::env::set_var(
            "SANDERLING_CONTENT_PROGRAM",
            env!("CARGO_BIN_EXE_sanderling"),
        );
    }
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(300, 200)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .opts(Opts {
            multiprocess: true,
            // Otherwise the browser ends with the page that crashes.
            hard_fail: false,
            ..Opts::default()
        })
        .preferences(Preferences {
            dom_webgl2_enabled: true,
            ..Preferences::default()
        })
        .build();
    let page = Rc::new(Page::default());
    let _view = WebViewBuilder::new(&servo, context)
        .delegate(page.clone())
        .url(Url::parse(PAGE).unwrap())
        .build();
    let deadline = Instant::now() + TIMEOUT;
    while page.title.borrow().is_none() {
        assert!(Instant::now() < deadline, "timed out");
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(page.title.borrow().as_deref(), Some("right"));
}
