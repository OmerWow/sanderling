//! The proxies that are set for the whole computer.

use net::proxy::{Bypass, Kind, Route, Routes, Rules, Server};
use url::Url;

use super::script::Source;
use super::{Proxies, Settings};

pub use self::platform::{detect, follow};

/// Reads the settings on another thread, as that can take a while.
pub fn read_again(proxies: &Proxies) {
    let reader = proxies.clone();
    let thread = std::thread::Builder::new().name("Proxy settings".into());
    let started = thread.spawn(move || reader.set_system(platform::read()));
    if started.is_err() {
        proxies.set_system(Settings::default());
    }
}

fn through(server: Option<Server>) -> Option<Routes> {
    Some([Route::Through(server?)].into())
}

fn script_at(address: &str) -> Option<Source> {
    let address = address.trim();
    let url = Url::parse(address).ok()?;
    matches!(url.scheme(), "http" | "https" | "file").then_some(Source::Address(url))
}

/// Reads the list of proxies as Windows keeps it: `a:8080`, or `http=a:8080;https=b;socks=c:1080`.
/// The exceptions are between semicolons.
#[cfg_attr(not(windows), allow(dead_code))]
fn from_lists(servers: &str, exceptions: &str) -> Rules {
    let is_between = |character: char| character == ';' || character.is_whitespace();
    let mut rules = Rules::default();
    for server in servers.split(is_between).filter(|it| !it.is_empty()) {
        match server.split_once('=') {
            Some((scheme, server)) => {
                let read = |kind| through(Server::parse(server, kind));
                match scheme.to_ascii_lowercase().as_str() {
                    "http" => rules.http = read(Kind::Http),
                    "https" => rules.https = read(Kind::Http),
                    // Windows only knows version 4 by this name, and so does Chrome.
                    "socks" => rules.other = read(Kind::Socks4),
                    _ => {}
                }
            }
            None => rules.other = through(Server::parse(server, Kind::Http)),
        }
    }
    rules.bypass = exceptions
        .split(|character| is_between(character) || character == ',')
        .filter_map(Bypass::parse)
        .collect();
    rules
}

#[cfg(windows)]
mod platform {
    use std::ptr::{null, null_mut};
    use std::time::Duration;

    use url::Url;
    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, GlobalFree};
    use windows_sys::Win32::Networking::WinHttp::{
        WINHTTP_AUTO_DETECT_TYPE_DHCP, WINHTTP_AUTO_DETECT_TYPE_DNS_A,
        WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WinHttpDetectAutoProxyConfigUrl,
        WinHttpGetIEProxyConfigForCurrentUser,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME,
        RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW,
    };
    use windows_sys::w;

    use super::{Settings, from_lists, script_at};
    use crate::proxy::Proxies;

    /// Several values change one after the other.
    const SETTLE: Duration = Duration::from_millis(200);

    /// Reads the settings now, which takes no time, and again whenever they change.
    pub fn follow(proxies: &Proxies) {
        proxies.set_system(read());
        let proxies = proxies.clone();
        let thread = std::thread::Builder::new().name("Proxy settings".into());
        // Without the thread they are read when the window gets the focus.
        let _ = thread.spawn(move || watch(&proxies));
    }

    fn watch(proxies: &Proxies) {
        const PATH: *const u16 =
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings");
        let mut key: HKEY = null_mut();
        // SAFETY: the path ends with a zero, and `key` outlives the call.
        let opened = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PATH, 0, KEY_NOTIFY, &mut key) };
        if opened != ERROR_SUCCESS {
            return;
        }
        let what = REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME;
        // SAFETY: the key is open. Without an event, this waits for the next change.
        while unsafe { RegNotifyChangeKeyValue(key, 1, what, null_mut(), 0) } == ERROR_SUCCESS {
            std::thread::sleep(SETTLE);
            proxies.set_system(read());
        }
        // SAFETY: it was opened above and is not used any more.
        unsafe { RegCloseKey(key) };
    }

    pub fn read() -> Settings {
        let mut config = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG {
            fAutoDetect: 0,
            lpszAutoConfigUrl: null_mut(),
            lpszProxy: null_mut(),
            lpszProxyBypass: null_mut(),
        };
        // SAFETY: `config` outlives the call.
        if unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut config) } == 0 {
            return Settings::default();
        }
        // SAFETY: Windows has made these texts for us, and they are not used after this.
        let [script, servers, exceptions] = unsafe {
            [
                take(config.lpszAutoConfigUrl),
                take(config.lpszProxy),
                take(config.lpszProxyBypass),
            ]
        };
        Settings {
            detects: config.fAutoDetect != 0,
            script: script_at(&script),
            is_mandatory: false,
            rules: from_lists(&servers, &exceptions),
        }
    }

    /// Asks the network's DHCP and name servers, which can take seconds.
    pub fn detect() -> Option<Url> {
        let mut address = null_mut();
        let how = WINHTTP_AUTO_DETECT_TYPE_DHCP | WINHTTP_AUTO_DETECT_TYPE_DNS_A;
        // SAFETY: `address` outlives the call.
        if unsafe { WinHttpDetectAutoProxyConfigUrl(how, &mut address) } == 0 {
            return None;
        }
        // SAFETY: Windows has made the text for us, and it is not used after this.
        let address = unsafe { take(address) };
        let url = Url::parse(address.trim()).ok()?;
        matches!(url.scheme(), "http" | "https").then_some(url)
    }

    /// Reads a text and frees it. Null is an empty one.
    ///
    /// # Safety
    /// It must be null, or end with a zero and come from `GlobalAlloc`.
    unsafe fn take(text: *mut u16) -> String {
        if text.cast_const() == null() {
            return String::new();
        }
        // SAFETY: the caller says that there is a zero, and that it may be freed.
        unsafe {
            let length = (0..).take_while(|at| *text.add(*at) != 0).count();
            let copy = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
            GlobalFree(text.cast());
            copy
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use std::net::ToSocketAddrs;
    use std::process::{Command, Stdio};

    use url::Url;

    use super::Settings;
    use crate::proxy::Proxies;

    pub fn follow(proxies: &Proxies) {
        super::read_again(proxies);
    }

    /// Networks with a script have a server with this name.
    pub fn detect() -> Option<Url> {
        let mut addresses = ("wpad", 80).to_socket_addrs().ok()?;
        addresses.next()?;
        Url::parse("http://wpad/wpad.dat").ok()
    }

    fn run(program: &str, arguments: &[&str]) -> Option<String> {
        let mut command = Command::new(program);
        command.args(arguments).stderr(Stdio::null());
        let answer = command.stdin(Stdio::null()).output().ok()?;
        let text = answer.status.success().then_some(answer.stdout)?;
        String::from_utf8(text).ok()
    }

    #[cfg(target_os = "macos")]
    pub fn read() -> Settings {
        let text = run("/usr/sbin/scutil", &["--proxy"]);
        super::from_macos(&text.unwrap_or_default())
    }

    #[cfg(not(target_os = "macos"))]
    pub fn read() -> Settings {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        if desktop.split(':').any(|name| name == "KDE") {
            let folder = match std::env::var_os("XDG_CONFIG_HOME") {
                Some(folder) => folder.into(),
                None => std::env::home_dir().unwrap_or_default().join(".config"),
            };
            let text = std::fs::read_to_string(folder.join("kioslaverc"));
            return super::from_kde(&text.unwrap_or_default());
        }
        // Many other desktops than GNOME use these too.
        let text = run("gsettings", &["list-recursively", "org.gnome.system.proxy"]);
        super::from_gnome(&text.unwrap_or_default())
    }
}

/// Reads what `scutil --proxy` writes.
#[cfg(any(target_os = "macos", test))]
fn from_macos(text: &str) -> Settings {
    let mut values = std::collections::HashMap::new();
    let mut exceptions = Vec::new();
    let mut is_list = false;
    for line in text.lines() {
        let line = line.trim();
        if line == "}" {
            is_list = false;
            continue;
        }
        let Some((name, value)) = line.split_once(" : ") else {
            continue;
        };
        if value.starts_with("<array>") {
            is_list = name == "ExceptionsList";
        } else if is_list {
            exceptions.extend(Bypass::parse(&whole_network(value)));
        } else {
            values.insert(name, value);
        }
    }
    let is_on = |name: &str| values.get(name) == Some(&"1");
    let server = |name: &str, kind| {
        if !is_on(&format!("{name}Enable")) {
            return None;
        }
        let host = values.get(&*format!("{name}Proxy"))?;
        let mut server = Server::parse(host, kind)?;
        if let Some(port) = values.get(&*format!("{name}Port")) {
            server.port = port.parse().ok()?;
        }
        through(Some(server))
    };
    if is_on("ExcludeSimpleHostnames") {
        exceptions.push(Bypass::Local);
    }
    let script = values.get("ProxyAutoConfigURLString");
    Settings {
        detects: is_on("ProxyAutoDiscoveryEnable"),
        script: script
            .filter(|_| is_on("ProxyAutoConfigEnable"))
            .and_then(|address| script_at(address)),
        is_mandatory: false,
        rules: Rules {
            http: server("HTTP", Kind::Http),
            https: server("HTTPS", Kind::Http),
            other: server("SOCKS", Kind::Socks5),
            bypass: exceptions,
        },
    }
}

/// `169.254/16` is short for `169.254.0.0/16`.
#[cfg(any(target_os = "macos", test))]
fn whole_network(text: &str) -> String {
    match text.split_once('/') {
        Some((address, bits)) if address.split('.').all(|part| part.parse::<u8>().is_ok()) => {
            let missing = 3_usize.saturating_sub(address.matches('.').count());
            format!("{address}{}/{bits}", ".0".repeat(missing))
        }
        _ => text.to_owned(),
    }
}

/// Reads what `gsettings list-recursively org.gnome.system.proxy` writes.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn from_gnome(text: &str) -> Settings {
    // Such as `org.gnome.system.proxy.http port 8080`.
    let value = |scheme: &str, name: &str| {
        let schema = match scheme {
            "" => "org.gnome.system.proxy".to_owned(),
            scheme => format!("org.gnome.system.proxy.{scheme}"),
        };
        text.lines().find_map(|line| {
            let mut parts = line.splitn(3, ' ');
            let is_it = parts.next() == Some(&schema) && parts.next() == Some(name);
            Some(parts.next().filter(|_| is_it)?.trim())
        })
    };
    let text_of = |scheme, name| value(scheme, name).unwrap_or_default().trim_matches('\'');
    let server = |scheme, kind| {
        let host = text_of(scheme, "host");
        let port = value(scheme, "port")?.parse().ok().filter(|port| *port != 0)?;
        let server = Server::parse(host, kind)?;
        through(Some(Server { port, ..server }))
    };
    match text_of("", "mode") {
        "manual" => {
            let ignored = value("", "ignore-hosts").unwrap_or_default();
            // `@as []` is an empty list.
            let ignored = ignored.trim_start_matches("@as ").trim_matches(['[', ']']);
            Settings {
                rules: Rules {
                    http: server("http", Kind::Http),
                    https: server("https", Kind::Http),
                    other: server("socks", Kind::Socks5),
                    bypass: Bypass::parse_names(
                        ignored.split(',').map(|name| name.trim().trim_matches('\'')),
                    ),
                },
                ..Settings::default()
            }
        }
        "auto" => {
            let script = script_at(text_of("", "autoconfig-url"));
            Settings {
                detects: script.is_none(),
                script,
                ..Settings::default()
            }
        }
        _ => Settings::default(),
    }
}

/// Reads KDE's `kioslaverc`.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn from_kde(text: &str) -> Settings {
    let mut lines = text.lines().map(str::trim);
    lines.find(|line| *line == "[Proxy Settings]");
    let values: std::collections::HashMap<_, _> = lines
        .take_while(|line| !line.starts_with('['))
        // `Key[$e]` is one where variables may be used.
        .filter_map(|line| line.split_once('='))
        .map(|(name, value)| (name.split('[').next().unwrap_or(name), value))
        .collect();
    let value = |name: &str| values.get(name).copied().unwrap_or_default();
    // `http://a 8080`, or with a colon in newer versions.
    let server = |name, kind| {
        let address = value(name).trim().replacen(' ', ":", 1);
        through(Server::parse(&address, kind))
    };
    match value("ProxyType") {
        // The other way round, only what is in the list goes through the proxy. Chrome does not
        // know that either.
        "1" if value("ReversedException") != "true" => Settings {
            rules: Rules {
                http: server("httpProxy", Kind::Http),
                https: server("httpsProxy", Kind::Http),
                other: server("socksProxy", Kind::Socks5),
                bypass: Bypass::parse_names(value("NoProxyFor").split(',')),
            },
            ..Settings::default()
        },
        "2" => Settings {
            script: script_at(value("Proxy Config Script")),
            ..Settings::default()
        },
        "3" => Settings {
            detects: true,
            ..Settings::default()
        },
        _ => Settings::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the rules say about some addresses.
    fn routes(rules: &Rules, urls: &[&str]) -> Vec<String> {
        urls.iter()
            .map(|url| match &rules.routes(&Url::parse(url).unwrap())[0] {
                Route::Direct => "direct".into(),
                Route::Through(server) => server.to_string(),
            })
            .collect()
    }

    #[test]
    fn windows() {
        let rules = from_lists("127.0.0.1:7890", "localhost;127.*;192.168.*;*.lan;<local>");
        assert_eq!(
            routes(
                &rules,
                &["https://a.example", "http://192.168.1.1", "http://x.lan", "http://nas"]
            ),
            ["http://127.0.0.1:7890", "direct", "direct", "direct"]
        );
        let rules = from_lists("http=a:1;https=http://b:2;ftp=c:3;socks=d:4", "");
        assert_eq!(
            routes(&rules, &["http://x.y", "https://x.y", "wss://x.y", "http://127.0.0.1"]),
            ["http://a:1", "http://b:2", "socks4://d:4", "direct"]
        );
        assert!(from_lists("", "<local>").is_empty());
    }

    #[test]
    fn macos() {
        let settings = from_macos(
            "<dictionary> {\n  ExceptionsList : <array> {\n    0 : *.local\n    1 : 10.1/16\n  }\n  \
             FTPPassive : 1\n  HTTPEnable : 1\n  HTTPPort : 8080\n  HTTPProxy : a.example\n  \
             HTTPSEnable : 0\n  HTTPSPort : 1\n  HTTPSProxy : b\n  ProxyAutoConfigEnable : 1\n  \
             ProxyAutoConfigURLString : http://c/p.pac\n  SOCKSEnable : 1\n  SOCKSPort : 1080\n  \
             SOCKSProxy : ::1\n}\n",
        );
        assert_eq!(settings.script, script_at("http://c/p.pac"));
        assert!(!settings.detects);
        assert_eq!(
            routes(
                &settings.rules,
                &["http://x.y", "https://x.y", "http://m.local", "https://10.1.2.3"]
            ),
            ["http://a.example:8080", "socks5://[::1]:1080", "direct", "direct"]
        );
        assert_eq!(from_macos("<dictionary> {\n}\n"), Settings::default());
    }

    #[test]
    fn gnome() {
        let text = |mode: &str| {
            format!(
                "org.gnome.system.proxy autoconfig-url ''\n\
                 org.gnome.system.proxy ignore-hosts ['localhost', '10.0.0.0/8', 'intern.example']\n\
                 org.gnome.system.proxy mode '{mode}'\n\
                 org.gnome.system.proxy.http host 'a'\norg.gnome.system.proxy.http port 8080\n\
                 org.gnome.system.proxy.https host ''\norg.gnome.system.proxy.https port 0\n\
                 org.gnome.system.proxy.socks host 'b'\norg.gnome.system.proxy.socks port 9\n"
            )
        };
        let settings = from_gnome(&text("manual"));
        assert_eq!(
            routes(
                &settings.rules,
                &["http://x.y", "https://x.y", "http://10.2.3.4", "https://w.intern.example"]
            ),
            ["http://a:8080", "socks5://b:9", "direct", "direct"]
        );
        assert!(from_gnome(&text("auto")).detects);
        assert_eq!(from_gnome(&text("none")), Settings::default());
        assert_eq!(from_gnome(""), Settings::default());
    }

    #[test]
    fn kde() {
        let settings = from_kde(
            "[$Version]\nx=1\n[Proxy Settings]\nNoProxyFor=.lan,c.example\nProxyType=1\n\
             httpProxy=http://a 8080\nsocksProxy[$e]=socks://b:9\n[Other]\nhttpProxy=no\n",
        );
        assert_eq!(
            routes(&settings.rules, &["http://x.y", "https://x.y", "http://m.lan"]),
            ["http://a:8080", "socks5://b:9", "direct"]
        );
        let script = "[Proxy Settings]\nProxyType=2\nProxy Config Script=file:///p.pac\n";
        assert_eq!(from_kde(script).script, script_at("file:///p.pac"));
        assert_eq!(from_kde(""), Settings::default());
    }
}
