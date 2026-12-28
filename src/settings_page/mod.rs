//! The settings as a page of the browser's own, at `sanderling://settings`. What it shows and does
//! is in `browser/settings_page.rs`.
//!
//! It is an ordinary page, so it scrolls, takes text and follows the colours of the system without
//! code of its own for that. It asks the browser by fetching an address with the question in it.
//! Only the browser opens it: an address from a web page, in a frame or as a link leads nowhere, and
//! neither extensions nor web pages can ask anything.

use std::future::{Future, ready};
use std::pin::Pin;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, PoisonError};

use http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use http::{HeaderValue, StatusCode};
use net_traits::request::{Destination, Origin};
use percent_encoding::percent_decode_str;
use serde_json::Value;
use servo::protocol_handler::{
    DoneChannel, FetchContext, NetworkError, ProtocolHandler, Request, ResourceFetchTiming,
    Response, ResponseBody,
};
use servo::{EventLoopWaker, WebViewId};
use tokio::sync::oneshot;
use url::Url;

pub const SCHEME: &str = "sanderling";
const HOST: &str = "settings";
/// Where the page asks. The question is the query, as JSON.
const ASK: &str = "/_ask";

const PAGE: &str = include_str!("page.html");
const STYLE: &str = include_str!("page.css");
const SCRIPT: &str = include_str!("page.js");

/// Nothing but its own files. Icons of extensions are in the answers.
const POLICY: &str = "default-src 'none'; script-src sanderling://settings/page.js; \
    style-src sanderling://settings/page.css; img-src data:; connect-src sanderling://settings; \
    base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// The address of a part of the settings, such as "privacy". An empty name is the start.
pub fn address(part: &str) -> Url {
    Url::parse(&format!("{SCHEME}://{HOST}/{part}")).expect("the parts have simple names")
}

/// Whether this is one of the browser's own pages.
pub fn is_own(url: &Url) -> bool {
    url.scheme() == SCHEME
}

/// What the page wants to know or to change.
pub struct Question {
    /// The tab that asks.
    pub tab: WebViewId,
    pub content: Value,
    answer: oneshot::Sender<Value>,
}

impl Question {
    pub fn answer(self, answer: Value) {
        // The page may be gone.
        let _ = self.answer.send(answer);
    }
}

/// Serves the page and hands over its questions.
pub struct SettingsPage {
    questions: Mutex<Sender<Question>>,
    waker: Mutex<Box<dyn EventLoopWaker>>,
}

impl SettingsPage {
    pub fn new(waker: Box<dyn EventLoopWaker>) -> (Self, Receiver<Question>) {
        let (sender, questions) = channel();
        let page = Self {
            questions: Mutex::new(sender),
            waker: Mutex::new(waker),
        };
        (page, questions)
    }

    /// Returns where the answer will be.
    fn ask(&self, tab: WebViewId, content: Value) -> oneshot::Receiver<Value> {
        let (answer, answered) = oneshot::channel();
        let question = Question {
            tab,
            content,
            answer,
        };
        let questions = self
            .questions
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if questions.send(question).is_ok() {
            let waker = self.waker.lock().unwrap_or_else(PoisonError::into_inner);
            waker.wake();
        }
        answered
    }
}

impl ProtocolHandler for SettingsPage {
    fn load<'a>(
        &'a self,
        request: &'a mut Request,
        _: &mut DoneChannel,
        _: &FetchContext,
    ) -> Pin<Box<dyn Future<Output = Response> + Send + 'a>> {
        let url = request.current_url();
        if url.host_str() != Some(HOST) || !is_from_here(&request.origin) {
            return Box::pin(ready(failure("only the browser opens its own pages")));
        }
        if request.destination == Destination::Document {
            return Box::pin(ready(respond(request, PAGE, "text/html; charset=utf-8")));
        }
        match url.path() {
            "/page.css" => Box::pin(ready(respond(request, STYLE, "text/css; charset=utf-8"))),
            "/page.js" => Box::pin(ready(respond(
                request,
                SCRIPT,
                "text/javascript; charset=utf-8",
            ))),
            ASK => {
                let question = percent_decode_str(url.query().unwrap_or_default());
                let question = question.decode_utf8().ok();
                let question = question.and_then(|text| serde_json::from_str(&text).ok());
                let (Some(tab), Some(question)) = (request.target_webview_id, question) else {
                    return Box::pin(ready(failure("this is no question")));
                };
                let answered = self.ask(tab, question);
                Box::pin(async move {
                    match answered.await {
                        Ok(answer) => respond(request, &answer.to_string(), "application/json"),
                        Err(_) => failure("nobody has answered"),
                    }
                })
            }
            _ => Box::pin(ready(failure("there is no such file"))),
        }
    }

    /// The check above takes the place of the usual ones for other origins.
    fn is_fetchable(&self) -> bool {
        true
    }

    fn is_secure(&self) -> bool {
        true
    }
}

/// Whether the page itself asks, or the browser for it. The engine gives a page that the browser
/// opens the origin of its own address.
fn is_from_here(origin: &Origin) -> bool {
    match origin {
        Origin::Origin(origin) => {
            origin.scheme() == Some(SCHEME)
                && origin.host().is_some_and(|host| host.to_string() == HOST)
        }
        Origin::Client => false,
    }
}

fn respond(request: &Request, body: &str, mime: &'static str) -> Response {
    let timing = ResourceFetchTiming::new(request.timing_type());
    let mut response = Response::new(request.current_url(), timing);
    *response.body.lock() = ResponseBody::Done(body.into());
    response.status = StatusCode::OK.into();
    for (name, value) in [
        (CONTENT_TYPE, mime),
        (CONTENT_SECURITY_POLICY, POLICY),
        (CACHE_CONTROL, "no-store"),
    ] {
        response
            .headers
            .insert(name, HeaderValue::from_static(value));
    }
    response
}

fn failure(reason: &str) -> Response {
    Response::network_error(NetworkError::ResourceLoadError(reason.into()))
}

#[cfg(test)]
mod tests {
    use servo::ServoUrl;

    use super::*;

    #[test]
    fn only_from_here() {
        let origin = |url: &str| Origin::Origin(ServoUrl::parse(url).unwrap().origin());
        assert!(is_from_here(&origin("sanderling://settings/privacy")));
        for other in [
            "https://settings/",
            "chrome-extension://settings/a.html",
            "sanderling://other/",
            "data:text/html,a",
        ] {
            assert!(!is_from_here(&origin(other)), "{other}");
        }
        assert!(!is_from_here(&Origin::Client));
    }

    #[test]
    fn addresses() {
        assert_eq!(address("privacy").as_str(), "sanderling://settings/privacy");
        assert_eq!(address("").as_str(), "sanderling://settings/");
        assert!(is_own(&address("")) && !is_own(&Url::parse("https://settings/").unwrap()));
    }
}
