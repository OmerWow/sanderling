//! Pages know the time zone of the computer, also in the sandbox, where they cannot ask for it.
#![cfg(unix)]

use std::cell::RefCell;
use std::process::Command;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use servo::{
    RenderingContext, ServoBuilder, SoftwareRenderingContext, WebView, WebViewBuilder,
    WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

#[derive(Default)]
struct Page {
    title: RefCell<Option<String>>,
}

impl WebViewDelegate for Page {
    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        self.title.replace(title);
    }
}

/// The page writes how many minutes its clock is ahead, by its dates and by when it was changed.
const PAGE: &str = "data:text/html,<script>
    const changed = new Date(document.lastModified %2B 'Z');
    document.title = [-new Date().getTimezoneOffset(), Math.round((changed - Date.now()) / 60000)];
</script>";

#[test]
fn pages_know_the_time_zone() {
    let clock = Command::new("date").arg("+%z").output().unwrap().stdout;
    let clock: i32 = String::from_utf8(clock).unwrap().trim().parse().unwrap();
    let minutes = clock / 100 * 60 + clock % 100;

    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(100, 100)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default().build();
    let page = Rc::new(Page::default());
    let _webview = WebViewBuilder::new(&servo, context)
        .delegate(page.clone())
        .url(Url::parse(PAGE).unwrap())
        .build();
    let start = Instant::now();
    let title = loop {
        if let Some(title) = page.title.borrow().clone().filter(|title| title.contains(',')) {
            break title;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "no title");
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(title, format!("{minutes},{minutes}"));
}
