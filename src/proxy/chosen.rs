//! Reads what an extension wants: `ProxyConfig` of `chrome.proxy`.

use net::proxy::{Bypass, Kind, Route, Routes, Rules, Server};
use serde::Deserialize;
use serde_json::Value;
use url::Url;

use super::Settings;
use super::script::Source;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    mode: String,
    rules: Option<ProxyRules>,
    pac_script: Option<PacScript>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProxyRules {
    single_proxy: Option<ProxyServer>,
    proxy_for_http: Option<ProxyServer>,
    proxy_for_https: Option<ProxyServer>,
    fallback_proxy: Option<ProxyServer>,
    bypass_list: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct ProxyServer {
    scheme: Option<String>,
    host: String,
    port: Option<f64>,
}

#[derive(Deserialize)]
struct PacScript {
    url: Option<String>,
    data: Option<String>,
    mandatory: Option<bool>,
}

impl ProxyServer {
    fn read(self) -> Result<Routes, String> {
        let scheme = self.scheme.as_deref().unwrap_or("http");
        let kind = Kind::from_scheme(scheme)
            .ok_or_else(|| format!("Sanderling does not support proxies for {scheme}."))?;
        if !self.host.is_ascii() {
            return Err(format!(
                "Invalid 'host' '{}'. It supports only ASCII code (encode hostnames in Punycode format).",
                self.host
            ));
        }
        let port = match self.port {
            None => kind.usual_port(),
            Some(port) if port.fract() == 0.0 && (1.0..=65535.0).contains(&port) => port as u16,
            Some(port) => return Err(format!("Invalid port {port}.")),
        };
        // The host may have brackets around it, and nothing else that means something.
        let host = self.host.trim().trim_matches(['[', ']']).to_owned();
        let server = Server { kind, host, port };
        match Server::parse(&server.to_string(), kind) {
            Some(read) if read.host.eq_ignore_ascii_case(&server.host) => Ok([Route::Through(read)].into()),
            _ => Err(format!("Invalid 'host' '{}'.", server.host)),
        }
    }
}

impl Settings {
    /// None leaves it to the system. The errors are for the extension.
    pub fn from_extension(value: &Value) -> Result<Option<Self>, String> {
        let config = Config::deserialize(value)
            .map_err(|error| format!("Invalid proxy configuration: {error}"))?;
        let mut settings = Self::default();
        match config.mode.as_str() {
            "system" => return Ok(None),
            "direct" => {}
            "auto_detect" => settings.detects = true,
            "pac_script" => {
                let script = config
                    .pac_script
                    .ok_or("Proxy mode 'pac_script' requires a 'pacScript' field.")?;
                settings.is_mandatory = script.mandatory.unwrap_or(false);
                settings.script = Some(match (script.url, script.data) {
                    (Some(url), _) if !url.is_empty() => {
                        let url = Url::parse(&url).map_err(|_| "Invalid 'pacScript.url'.")?;
                        if url.scheme() == "data" {
                            let data = data_url::DataUrl::process(url.as_str())
                                .map_err(|_| "Invalid 'pacScript.url'.")?;
                            let (bytes, _) = data
                                .decode_to_vec()
                                .map_err(|_| "Invalid 'pacScript.url'.")?;
                            Source::Text(String::from_utf8_lossy(&bytes).into())
                        } else {
                            Source::Address(url)
                        }
                    }
                    (_, Some(data)) if !data.is_empty() => {
                        if !data.is_ascii() {
                            return Err("'pacScript.data' supports only ASCII code (encode URLs \
                                        in Punycode format)."
                                .into());
                        }
                        Source::Text(data.into())
                    }
                    _ => {
                        return Err("Proxy mode 'pac_script' requires a 'pacScript' field with \
                                    either a 'url' field or a 'data' field."
                            .into());
                    }
                });
            }
            "fixed_servers" => {
                let rules = config
                    .rules
                    .ok_or("Proxy mode 'fixed_servers' requires a 'rules' field.")?;
                let read = |server: Option<ProxyServer>| server.map(ProxyServer::read).transpose();
                let mut read_rules = Rules {
                    bypass: (rules.bypass_list.iter().flatten())
                        .filter_map(|text| Bypass::parse(text))
                        .collect(),
                    ..Rules::default()
                };
                if let Some(single) = rules.single_proxy {
                    if rules.proxy_for_http.is_some()
                        || rules.proxy_for_https.is_some()
                        || rules.fallback_proxy.is_some()
                    {
                        return Err("Proxy rule for 'singleProxy' and others cannot be set at the \
                                    same time."
                            .into());
                    }
                    read_rules.other = Some(single.read()?);
                } else {
                    read_rules.http = read(rules.proxy_for_http)?;
                    read_rules.https = read(rules.proxy_for_https)?;
                    read_rules.other = read(rules.fallback_proxy)?;
                }
                settings.rules = read_rules;
            }
            mode => return Err(format!("There is no proxy mode '{mode}'.")),
        }
        Ok(Some(settings))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn first(settings: &Settings, url: &str) -> String {
        match &settings.rules.routes(&Url::parse(url).unwrap())[0] {
            Route::Direct => "direct".into(),
            Route::Through(server) => server.to_string(),
        }
    }

    #[test]
    fn fixed() {
        let read = |rules: Value| {
            Settings::from_extension(&json!({ "mode": "fixed_servers", "rules": rules }))
        };
        let settings = read(json!({
            "singleProxy": { "scheme": "socks5", "host": "127.0.0.1", "port": 7891 },
            "bypassList": ["*.lan", "<local>", "10.0.0.0/8", "https://a.b:444", "::1"],
        }));
        let settings = settings.unwrap().unwrap();
        assert_eq!(first(&settings, "https://a.b"), "socks5://127.0.0.1:7891");
        for url in ["https://a.b:444", "http://x.lan", "http://nas", "http://10.9.8.7", "ws://[::1]"] {
            assert_eq!(first(&settings, url), "direct", "{url}");
        }
        let settings = read(json!({
            "proxyForHttps": { "host": "a" }, "fallbackProxy": { "scheme": "https", "host": "::1" },
        }));
        let settings = settings.unwrap().unwrap();
        assert_eq!(first(&settings, "https://x.y"), "http://a:80");
        assert_eq!(first(&settings, "http://x.y"), "https://[::1]:443");
        for host in ["", "a:1/", "a b", "x@y", "bücher.example"] {
            assert!(read(json!({ "singleProxy": { "host": host } })).is_err(), "{host}");
        }
        assert!(read(json!({ "singleProxy": { "host": "a", "port": 70000 } })).is_err());
        assert!(read(json!({ "singleProxy": { "host": "a", "scheme": "quic" } })).is_err());
    }

    #[test]
    fn others() {
        let read = |value: Value| Settings::from_extension(&value);
        assert_eq!(read(json!({ "mode": "system" })), Ok(None));
        assert_eq!(read(json!({ "mode": "direct" })), Ok(Some(Settings::default())));
        assert!(read(json!({ "mode": "auto_detect" })).unwrap().unwrap().detects);
        let script = |script: Value| read(json!({ "mode": "pac_script", "pacScript": script }));
        let settings = script(json!({ "data": "x", "mandatory": true })).unwrap().unwrap();
        assert_eq!(settings.script, Some(Source::Text("x".into())));
        assert!(settings.is_mandatory);
        assert!(script(json!({ "data": "ü" })).is_err());
        assert!(script(json!({})).is_err());
        assert!(read(json!(null)).is_err());
    }
}
