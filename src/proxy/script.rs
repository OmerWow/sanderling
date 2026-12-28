//! Scripts that choose the proxy ("PAC", `FindProxyForURL`), from a network's administrator or an
//! extension. They can come from anybody in the network, so they run in a page like any other,
//! with nothing around it and no way to the internet.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::net::{ToSocketAddrs, UdpSocket};
use std::rc::Rc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use net::proxy::{Choice, Kind, Route, Routes, Rules, Server, is_itself};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use serde_json::json;
use servo::{
    Downloader, JSValue, LoadStatus, NavigationRequest, RenderingContext, Servo, WebView, WebViewBuilder,
    WebViewDelegate,
};
use tokio::sync::oneshot;
use tokio::time::timeout;
use url::Url;

use super::{Proxies, direct, lock};

/// What a script can call, and `answer`, which runs it.
const FUNCTIONS: &str = include_str!("script.js");
const PAGE: &str = "<!DOCTYPE html><meta http-equiv=Content-Security-Policy content=\"default-src 'none'\">";

/// Longer than Chrome's limit.
const LARGEST: usize = 4 << 20;
/// How long an answer counts. Scripts can go by the time of the day.
const KEEP_FOR: Duration = Duration::from_secs(60);
const MOST_KEPT: usize = 10_000;
/// How long a request waits for the script, also while that is being fetched.
const LONGEST_WAIT: Duration = Duration::from_secs(20);
/// After this the page of a script that does not answer is replaced.
const STUCK_AFTER: Duration = Duration::from_secs(10);
/// How often one question may need the address of another name.
const MOST_ROUNDS: usize = 32;

/// When to fetch it again, also after it could not be had.
const REFRESH_AFTER: Duration = Duration::from_secs(12 * 60 * 60);
const FIRST_RETRY: Duration = Duration::from_secs(15);
const LAST_RETRY: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Address(Url),
    Text(Arc<str>),
}

/// Shared with the network's threads.
pub struct Script {
    source: Source,
    is_mandatory: bool,
    /// For when the script cannot be used.
    otherwise: Rules,
    proxies: Proxies,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    text: Text,
    /// Ends the thread that keeps the text up to date when this is dropped.
    _loader: Option<Sender<()>>,
    questions: Vec<Question>,
    answers: HashMap<String, (Instant, Answer)>,
}

#[derive(Clone, Default)]
enum Text {
    /// It is being fetched.
    #[default]
    Unknown,
    Known(Arc<str>),
    /// It could not be had.
    Missing,
}

/// The text of an error is for the user.
type Answer = Result<Routes, String>;

struct Question {
    /// As the script gets it.
    url: String,
    answer: oneshot::Sender<Answer>,
    /// The addresses of names that it has asked for.
    names: BTreeMap<String, Vec<String>>,
}

/// What `answer` in `script.js` returns for a question.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Result(String),
    /// It needs the address of this name.
    Name(String),
    Error(String),
}

impl Script {
    pub(super) fn new(
        source: Source,
        is_mandatory: bool,
        otherwise: Rules,
        proxies: Proxies,
    ) -> Arc<Self> {
        let text = match &source {
            Source::Text(text) => Text::Known(text.clone()),
            Source::Address(_) => Text::Unknown,
        };
        Arc::new(Self {
            source,
            is_mandatory,
            otherwise,
            proxies,
            state: Mutex::new(State {
                text,
                ..State::default()
            }),
        })
    }

    pub(super) fn is(&self, source: &Source, is_mandatory: bool, otherwise: &Rules) -> bool {
        self.source == *source
            && self.is_mandatory == is_mandatory
            && self.otherwise == *otherwise
    }

    /// Fetches the text and keeps it up to date, as long as this is in use.
    pub(super) fn load(self: &Arc<Self>, downloader: Option<&Downloader>) {
        let (Source::Address(url), Some(downloader)) = (&self.source, downloader) else {
            return;
        };
        let (sender, receiver) = channel();
        lock(&self.state)._loader = Some(sender);
        let (script, url, downloader) = (Arc::downgrade(self), url.clone(), downloader.clone());
        let thread = thread::Builder::new().name("Proxy script".into());
        let started = thread.spawn(move || {
            let mut retry = FIRST_RETRY;
            loop {
                let text = fetch(&url, &downloader);
                let Some(script) = script.upgrade() else {
                    return;
                };
                let wait = match text {
                    Some(_) => REFRESH_AFTER,
                    None => retry,
                };
                retry = match text {
                    Some(_) => FIRST_RETRY,
                    None => (retry * 2).min(LAST_RETRY),
                };
                script.set_text(text);
                drop(script);
                if receiver.recv_timeout(wait) != Err(RecvTimeoutError::Timeout) {
                    return;
                }
            }
        });
        if started.is_err() {
            self.set_text(None);
        }
    }

    fn set_text(&self, text: Option<String>) {
        let mut state = lock(&self.state);
        match (text, &state.text) {
            // The old one is better than none.
            (None, Text::Known(_)) => return,
            (Some(text), Text::Known(old)) if **old == *text => return,
            (Some(text), _) => state.text = Text::Known(text.into()),
            (None, _) => {
                eprintln!("sanderling: the script that chooses the proxy could not be fetched");
                state.text = Text::Missing;
                for question in state.questions.drain(..) {
                    let _ = question.answer.send(self.without(&question.url));
                }
            }
        }
        state.answers.clear();
        drop(state);
        self.proxies.wake();
    }

    /// The answer when the script cannot be used.
    fn without(&self, url: &str) -> Answer {
        if self.is_mandatory {
            return Err("The script that chooses the proxy cannot be used, and an extension or \
                        this computer's settings want no connections without it."
                .into());
        }
        Ok(match Url::parse(url) {
            Ok(url) => self.otherwise.routes(&url),
            Err(_) => direct(),
        })
    }

    pub(super) fn choose(self: Arc<Self>, url: &Url) -> Choice {
        // As in Chrome, this computer and the script itself are always reached without a proxy.
        let is_script = matches!(&self.source, Source::Address(own) if own == url);
        if is_script || is_itself(url) || !matches!(url.scheme(), "http" | "https" | "ws" | "wss") {
            return Choice::Now(direct());
        }
        let url = seen_by_script(url);
        let mut state = lock(&self.state);
        if matches!(state.text, Text::Missing) {
            return ready(self.without(&url));
        }
        if let Some((since, answer)) = state.answers.get(&url)
            && since.elapsed() < KEEP_FOR
        {
            return ready(answer.clone());
        }
        let (sender, receiver) = oneshot::channel();
        state.questions.push(Question {
            url: url.clone(),
            answer: sender,
            names: BTreeMap::new(),
        });
        drop(state);
        self.proxies.wake();
        Choice::Later(Box::pin(async move {
            match timeout(LONGEST_WAIT, receiver).await {
                Ok(Ok(answer)) => answer,
                // Another choice has been made in the meantime, or the script hangs.
                Ok(Err(_)) => Err("The proxy was changed while the page loaded.".into()),
                Err(_) => self.without(&url),
            }
        }))
    }

    /// `result` is what the script returned.
    fn answer(&self, question: Question, result: Result<String, String>) {
        let answer = match result {
            Ok(text) => Ok(parse(&text)),
            Err(error) => {
                eprintln!("sanderling: the script that chooses the proxy has failed: {error}");
                self.without(&question.url)
            }
        };
        let mut state = lock(&self.state);
        if state.answers.len() >= MOST_KEPT {
            state.answers.clear();
        }
        let now = Instant::now();
        state
            .answers
            .insert(question.url.clone(), (now, answer.clone()));
        // Pages ask for many files at once.
        let (same, others) = std::mem::take(&mut state.questions)
            .into_iter()
            .partition::<Vec<_>, _>(|other| other.url == question.url);
        state.questions = others;
        drop(state);
        for question in same.into_iter().chain([question]) {
            let _ = question.answer.send(answer.clone());
        }
    }

    /// Finds the addresses of a name on another thread, and asks again.
    fn look_up(self: &Arc<Self>, mut question: Question, name: String) {
        if question.names.len() >= MOST_ROUNDS {
            return self.answer(question, Err("it asks for too many names".into()));
        }
        let script = self.clone();
        let thread = thread::Builder::new().name("Proxy script names".into());
        // Without the thread, the request goes on after a while.
        let _ = thread.spawn(move || {
            let addresses = (&*name, 0).to_socket_addrs().into_iter().flatten();
            let addresses = addresses.map(|address| address.ip().to_string()).collect();
            question.names.insert(name, addresses);
            lock(&script.state).questions.push(question);
            script.proxies.wake();
        });
    }
}

fn ready(answer: Answer) -> Choice {
    match answer {
        Ok(routes) => Choice::Now(routes),
        Err(error) => Choice::Later(Box::pin(async move { Err(error) })),
    }
}

/// What a script may know of an address: of an encrypted one only the site, as in Chrome.
fn seen_by_script(url: &Url) -> String {
    let mut url = url.clone();
    url.set_fragment(None);
    let _ = url.set_username("");
    let _ = url.set_password(None);
    if matches!(url.scheme(), "https" | "wss") {
        url.set_path("/");
        url.set_query(None);
    }
    url.into()
}

/// Reads an answer such as `PROXY a:8080; SOCKS5 b; DIRECT`.
fn parse(text: &str) -> Routes {
    let routes: Vec<_> = text
        .split(';')
        .filter_map(|part| {
            let part = part.trim();
            let (kind, server) = part
                .split_once(char::is_whitespace)
                .unwrap_or((part, ""));
            let kind = match kind.to_ascii_uppercase().as_str() {
                "DIRECT" => return Some(Route::Direct),
                "PROXY" | "HTTP" => Kind::Http,
                "HTTPS" => Kind::Https,
                "SOCKS" | "SOCKS4" => Kind::Socks4,
                "SOCKS5" => Kind::Socks5,
                _ => return None,
            };
            // The kind is that of the first word, whatever the rest says.
            let server = server.split("://").last()?;
            Some(Route::Through(Server::parse(server, kind)?))
        })
        .collect();
    match routes.is_empty() {
        true => direct(),
        false => routes.into(),
    }
}

fn fetch(url: &Url, downloader: &Downloader) -> Option<String> {
    let bytes = match url.scheme() {
        "file" => std::fs::read(url.to_file_path().ok()?).ok()?,
        "http" | "https" => downloader.get(url.clone(), LARGEST)?,
        _ => return None,
    };
    let text = String::from_utf8(bytes).unwrap_or_else(|error| {
        let bytes = error.into_bytes();
        bytes.into_iter().map(char::from).collect()
    });
    // Networks where one has to sign in first answer everything with a page.
    text.contains("FindProxyForURL").then_some(text)
}

/// The address of this computer in the network.
fn own_address() -> String {
    // Nothing is sent, but the system says from where it would be.
    let find = || {
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        socket.connect("192.0.2.1:9")?;
        socket.local_addr()
    };
    find().map_or("127.0.0.1".into(), |address| address.ip().to_string())
}

/// Runs the script on the main thread.
pub struct Runner {
    servo: Servo,
    rendering_context: Rc<dyn RenderingContext>,
    page: Option<Page>,
}

struct Page {
    script: Arc<Script>,
    text: Arc<str>,
    webview: WebView,
    status: Rc<Status>,
}

#[derive(Default)]
struct Status {
    has_loaded: Cell<bool>,
    has_crashed: Cell<bool>,
    has_functions: Cell<bool>,
    /// How many answers are due, and since when.
    due: Cell<usize>,
    since: Cell<Option<Instant>>,
}

impl WebViewDelegate for Status {
    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        if status == LoadStatus::Complete {
            self.has_loaded.set(true);
        }
    }

    fn notify_crashed(&self, _: WebView, _: String, _: Option<String>) {
        self.has_crashed.set(true);
    }

    fn request_navigation(&self, _: WebView, request: NavigationRequest) {
        if request.url.scheme() == "data" && !self.has_loaded.get() {
            request.allow();
        } else {
            request.deny();
        }
    }
}

impl Runner {
    /// The page draws nothing, but needs a rendering context.
    pub fn new(servo: &Servo, rendering_context: Rc<dyn RenderingContext>) -> Self {
        Self {
            servo: servo.clone(),
            rendering_context,
            page: None,
        }
    }

    /// Asks the script what the network's threads want to know. Returns when to call this again.
    pub fn tick(&mut self, proxies: &Proxies) -> Option<Instant> {
        let Some(script) = proxies.script() else {
            self.page = None;
            return None;
        };
        let mut state = lock(&script.state);
        let Text::Known(text) = state.text.clone() else {
            return None;
        };
        if let Some(page) = &self.page {
            let since = page.status.since.get();
            let is_stuck = since.is_some_and(|since| since.elapsed() >= STUCK_AFTER);
            let is_same = Arc::ptr_eq(&page.script, &script) && Arc::ptr_eq(&page.text, &text);
            if is_stuck || page.status.has_crashed.get() || !is_same {
                self.page = None;
            }
        }
        if state.questions.is_empty() {
            return self.next();
        }
        if self.page.is_none() {
            let status = Rc::<Status>::default();
            let page = utf8_percent_encode(PAGE, NON_ALPHANUMERIC);
            let page = Url::parse(&format!("data:text/html,{page}")).expect("it is an address");
            let webview = WebViewBuilder::new(&self.servo, self.rendering_context.clone())
                .delegate(status.clone())
                .url(page)
                .build();
            webview.hide();
            status.since.set(Some(Instant::now()));
            self.page = Some(Page {
                script: script.clone(),
                text: text.clone(),
                webview,
                status,
            });
        }
        let page = self.page.as_ref().expect("it was just made");
        if !page.status.has_loaded.get() {
            return self.next();
        }
        // One answer is for all that ask the same.
        let mut questions: Vec<Question> = Vec::new();
        for question in std::mem::take(&mut state.questions) {
            let is_asked = questions
                .iter()
                .any(|other| other.url == question.url && other.names.len() >= question.names.len());
            match is_asked {
                true => state.questions.push(question),
                false => questions.push(question),
            }
        }
        drop(state);
        page.ask(questions);
        self.next()
    }

    fn next(&self) -> Option<Instant> {
        let since = self.page.as_ref()?.status.since.get()?;
        Some(since + STUCK_AFTER)
    }
}

impl Page {
    fn ask(&self, questions: Vec<Question>) {
        let status = self.status.clone();
        if !status.has_functions.replace(true) {
            // The script comes last, so it can have functions of its own with these names. One with
            // a fault leaves `FindProxyForURL` out, which `answer` then says.
            self.webview.evaluate_javascript(FUNCTIONS, |_| {});
            self.webview.evaluate_javascript(&*self.text, |_| {});
        }
        if status.due.get() == 0 {
            status.since.set(Some(Instant::now()));
        }
        status.due.set(status.due.get() + 1);
        let asked: Vec<_> = questions
            .iter()
            .map(|question| {
                let host = Url::parse(&question.url).ok();
                let host = host.and_then(|url| Some(url.host_str()?.to_owned()));
                let host = host.unwrap_or_default();
                let host = host.trim_matches(['[', ']']);
                json!([question.url, host, question.names])
            })
            .collect();
        let call = format!(
            "sanderlingAnswer({}, {})",
            json!(asked),
            json!(own_address())
        );
        let script = self.script.clone();
        self.webview.evaluate_javascript(call, move |result| {
            status.due.set(status.due.get().saturating_sub(1));
            status.since.set((status.due.get() > 0).then(Instant::now));
            let outcomes: Vec<Outcome> = match &result {
                Ok(JSValue::String(text)) => serde_json::from_str(text).unwrap_or_default(),
                _ => Vec::new(),
            };
            let mut outcomes = outcomes.into_iter();
            for question in questions {
                match outcomes.next() {
                    Some(Outcome::Result(text)) => script.answer(question, Ok(text)),
                    Some(Outcome::Name(name)) => script.look_up(question, name),
                    Some(Outcome::Error(error)) => script.answer(question, Err(error)),
                    None => script.answer(question, Err("it gave no answer".into())),
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers() {
        let texts = |text: &str| -> Vec<String> {
            let routes = parse(text);
            let text = |route: &Route| match route {
                Route::Direct => "DIRECT".into(),
                Route::Through(server) => server.to_string(),
            };
            routes.iter().map(text).collect()
        };
        assert_eq!(
            texts(" proxy a:8080;SOCKS5  b ; HTTPS [::1]:4;socks c:9; DIRECT;"),
            ["http://a:8080", "socks5://b:1080", "https://[::1]:4", "socks4://c:9", "DIRECT"]
        );
        assert_eq!(texts(""), ["DIRECT"]);
        assert_eq!(texts("QUIC a:1"), ["DIRECT"]);
        assert_eq!(texts("PROXY"), ["DIRECT"]);
    }

    #[test]
    fn what_scripts_see() {
        let seen = |url: &str| seen_by_script(&Url::parse(url).unwrap());
        assert_eq!(seen("https://u:p@a.example:8443/secret?q#f"), "https://a.example:8443/");
        assert_eq!(seen("http://u:p@a.example/page?q#f"), "http://a.example/page?q");
    }
}
