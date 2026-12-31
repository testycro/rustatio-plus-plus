//! Global proxy configuration for tracker traffic.

use serde::{Deserialize, Serialize};

/// Proxy applied to tracker announce and scrape requests.
///
/// Settings are optional and additive: missing fields default to a disabled
/// proxy, so older persisted states and API payloads keep working.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProxySettings {
    pub enabled: bool,
    pub url: String,
    pub username: Option<String>,
    pub password: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
mod in_use {
    use super::ProxySettings;
    use std::sync::LazyLock;
    use tokio::sync::watch;

    static CONFIGURED: LazyLock<watch::Sender<bool>> = LazyLock::new(|| watch::channel(false).0);
    static ENVIRONMENT: LazyLock<bool> = LazyLock::new(|| {
        // The tests do not depend on the machine they run on
        if cfg!(test) {
            return false;
        }
        ["ALL_PROXY", "HTTPS_PROXY", "HTTP_PROXY", "all_proxy", "https_proxy", "http_proxy"]
            .iter()
            .any(|name| std::env::var(name).is_ok_and(|proxy| !proxy.trim().is_empty()))
    });

    /// To call with the settings that the tracker traffic uses from now on
    pub fn set_in_use(settings: &ProxySettings) {
        CONFIGURED.send_replace(settings.is_configured());
    }

    /// Whether a proxy is set in the settings
    pub fn is_set() -> bool {
        *CONFIGURED.borrow()
    }

    /// Whether the tracker traffic goes through a proxy, from the settings or the environment.
    /// What cannot go through it must not be sent: it would show the real address.
    pub fn in_use() -> bool {
        is_set() || *ENVIRONMENT
    }

    /// Told when a proxy is set or removed
    pub fn changes() -> watch::Receiver<bool> {
        CONFIGURED.subscribe()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use in_use::{changes, in_use, is_set, set_in_use};

impl ProxySettings {
    /// Whether a usable proxy is configured.
    pub fn is_configured(&self) -> bool {
        self.enabled && !self.url.trim().is_empty()
    }

    /// Validate the configured URL. Disabled settings are always valid.
    pub fn validate(&self) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }

        let url = self.url.trim();
        if url.is_empty() {
            return Err("Proxy URL is required when the proxy is enabled".to_string());
        }

        let lower = url.to_ascii_lowercase();
        let supported = ["socks4://", "socks4a://", "socks5://", "socks5h://"];
        if !supported.iter().any(|scheme| lower.starts_with(scheme)) {
            return Err(
                "Proxy URL must start with socks4://, socks4a://, socks5:// or socks5h:// (HTTP proxies are not supported yet)"
                    .to_string(),
            );
        }

        Ok(())
    }
}

/// Stands for a stored secret in API answers. Sent back unchanged, it keeps the stored value.
pub const SECRET_PLACEHOLDER: &str =
    "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}";

/// `(start, end)` byte range of the password in `scheme://user:password@host`, if any.
fn url_password_range(url: &str) -> Option<(usize, usize)> {
    let authority_start = url.find("://")? + 3;
    let rest = &url[authority_start..];
    let authority_len = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let at = rest[..authority_len].rfind('@')?;
    let colon = rest[..at].find(':')?;
    Some((authority_start + colon + 1, authority_start + at))
}

/// The URL with its password (if any) replaced by [`SECRET_PLACEHOLDER`].
pub fn redact_url(url: &str) -> String {
    match url_password_range(url) {
        Some((start, end)) if start < end => {
            format!("{}{SECRET_PLACEHOLDER}{}", &url[..start], &url[end..])
        }
        _ => url.to_string(),
    }
}

impl ProxySettings {
    /// Copy safe to send to a client: passwords are replaced by [`SECRET_PLACEHOLDER`].
    #[must_use]
    pub fn redacted(&self) -> Self {
        Self {
            enabled: self.enabled,
            url: redact_url(&self.url),
            username: self.username.clone(),
            password: self
                .password
                .as_ref()
                .filter(|password| !password.is_empty())
                .map(|_| SECRET_PLACEHOLDER.to_string()),
        }
    }

    /// Puts back the stored passwords where a client sent [`SECRET_PLACEHOLDER`] (it did not
    /// change them).
    #[must_use]
    pub fn with_secrets_from(mut self, stored: &Self) -> Self {
        let stored_url_password =
            url_password_range(&stored.url).map(|(s, e)| stored.url[s..e].to_string());
        if self.password.as_deref() == Some(SECRET_PLACEHOLDER) {
            // The UI moves a password written in the URL into the password field
            self.password = stored
                .password
                .clone()
                .filter(|password| !password.is_empty())
                .or_else(|| stored_url_password.clone());
        }
        if let Some((start, end)) = url_password_range(&self.url) {
            if &self.url[start..end] == SECRET_PLACEHOLDER {
                let stored_password = stored_url_password.unwrap_or_default();
                self.url.replace_range(start..end, &stored_password);
            }
        }
        self
    }
}

/// Flatten an error and its source chain into a single readable message.
///
/// `reqwest::Error`'s top-level display is generic ("error sending request
/// for url ..."); the actionable cause (for example "proxy authorization
/// required" or "credentials not accepted") lives in its source chain.
pub(crate) fn describe(error: &dyn std::error::Error) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut current = Some(error);

    while let Some(err) = current {
        let text = err.to_string();
        if !text.is_empty() && !parts.iter().any(|part| part.contains(&text)) {
            parts.push(text);
        }
        current = err.source();
    }

    parts.join(": ")
}

/// Public address seen by the trackers, with what the lookup service says about it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PublicIpInfo {
    pub ip: String,
    pub country: Option<String>,
    pub city: Option<String>,
    /// Provider of the address (used to guess a VPN)
    pub org: Option<String>,
}

fn text_field(value: &serde_json::Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn plausible_ip(ip: &str) -> bool {
    ip.parse::<std::net::IpAddr>().is_ok()
}

/// Answer of ip-api.com (`/json`).
pub fn parse_ip_api(body: &str) -> Option<PublicIpInfo> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    if value.get("status").and_then(serde_json::Value::as_str).is_some_and(|s| s != "success") {
        return None;
    }
    let ip = text_field(&value, "query").filter(|ip| plausible_ip(ip))?;
    Some(PublicIpInfo {
        ip,
        country: text_field(&value, "countryCode").or_else(|| text_field(&value, "country")),
        city: text_field(&value, "city"),
        org: text_field(&value, "isp").or_else(|| text_field(&value, "org")),
    })
}

/// Answer of ipinfo.io (`/json`).
pub fn parse_ipinfo(body: &str) -> Option<PublicIpInfo> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let ip = text_field(&value, "ip").filter(|ip| plausible_ip(ip))?;
    Some(PublicIpInfo {
        ip,
        country: text_field(&value, "country"),
        city: text_field(&value, "city"),
        org: text_field(&value, "org"),
    })
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::{describe, parse_ip_api, parse_ipinfo, ProxySettings, PublicIpInfo};

    /// Reads the answer of an IP lookup service.
    type Parser = fn(&str) -> Option<PublicIpInfo>;

    /// Total timeout applied to tracker requests.
    const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
    /// Maximum time to establish a connection, including proxy and TLS handshakes.
    const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

    /// Build an HTTP client builder that routes through the configured proxy.
    ///
    /// When no proxy is configured, system proxy environment variables are
    /// still honored by reqwest. Requests always carry a timeout so a stalled
    /// proxy or tracker cannot leave a faker stuck starting or stopping.
    pub fn builder(settings: Option<&ProxySettings>) -> Result<reqwest::ClientBuilder, String> {
        builder_with(settings, REQUEST_TIMEOUT)
    }

    pub(super) fn builder_with(
        settings: Option<&ProxySettings>,
        timeout: std::time::Duration,
    ) -> Result<reqwest::ClientBuilder, String> {
        let mut builder =
            reqwest::Client::builder().timeout(timeout).connect_timeout(CONNECT_TIMEOUT);

        if let Some(settings) = settings.filter(|settings| settings.is_configured()) {
            settings.validate()?;

            let mut proxy = reqwest::Proxy::all(settings.url.trim())
                .map_err(|e| format!("Invalid proxy URL: {e}"))?;

            let username = settings.username.as_deref().map(str::trim).filter(|v| !v.is_empty());
            if let Some(username) = username {
                proxy = proxy.basic_auth(username, settings.password.as_deref().unwrap_or(""));
            }

            builder = builder.proxy(proxy);
        }

        Ok(builder)
    }

    /// Build an HTTP client for tracker traffic.
    pub fn build_client(settings: Option<&ProxySettings>) -> Result<reqwest::Client, String> {
        builder(settings)?.build().map_err(|e| format!("Failed to build HTTP client: {e}"))
    }

    /// A client whose requests all fail, for a saved proxy that cannot be used: the trackers must
    /// not see the address the proxy was hiding.
    pub fn blocked_client() -> Result<reqwest::Client, String> {
        // Nothing can listen on port 0
        let settings = ProxySettings {
            enabled: true,
            url: "socks5h://127.0.0.1:0".to_string(),
            ..ProxySettings::default()
        };
        build_client(Some(&settings))
    }

    /// Fetch the public egress IP, optionally through the configured proxy.
    pub async fn fetch_public_ip(settings: Option<&ProxySettings>) -> Result<String, String> {
        let client = builder(settings)?
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(|e| format!("Failed to build HTTP client: {e}"))?;

        let response = client
            .get("https://api.ipify.org")
            .send()
            .await
            .map_err(|e| format!("Proxy request failed: {}", describe(&e)))?;

        let status = response.status();
        let body = response.text().await.map_err(|e| format!("Failed to read response: {e}"))?;
        let ip = body.trim().to_string();

        if !status.is_success() {
            return Err(format!("Proxy test failed with status {status}"));
        }
        if ip.is_empty() || ip.len() > 64 {
            return Err("Proxy test returned an unexpected response".to_string());
        }

        Ok(ip)
    }

    /// The public address the trackers see, with its country, city and provider.
    ///
    /// Asked by the app itself, through the proxy like the trackers (a lookup from the window of
    /// the desktop app ignored the proxy and per-app VPN rules). Several services, in case one
    /// is down.
    pub async fn fetch_public_ip_info(
        settings: Option<&ProxySettings>,
    ) -> Result<PublicIpInfo, String> {
        let client = builder_with(settings, std::time::Duration::from_secs(10))?
            .build()
            .map_err(|e| format!("Failed to build HTTP client: {e}"))?;
        let services: [(&str, Parser); 2] =
            [("http://ip-api.com/json", parse_ip_api), ("https://ipinfo.io/json", parse_ipinfo)];
        for (url, parse) in services {
            let answer = client.get(url).header("Accept", "application/json").send().await;
            match answer {
                Ok(response) if response.status().is_success() => {
                    if let Some(info) = response.text().await.ok().as_deref().and_then(parse) {
                        return Ok(info);
                    }
                }
                Ok(response) => log::debug!("{url} answered {}", response.status()),
                Err(e) => log::debug!("{url} failed: {}", describe(&e)),
            }
        }
        // The address alone
        let ip = fetch_public_ip(settings).await?;
        Ok(PublicIpInfo { ip, ..PublicIpInfo::default() })
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::{blocked_client, build_client, builder, fetch_public_ip, fetch_public_ip_info};

#[cfg(test)]
mod tests {

    #[test]
    fn redacted_hides_passwords_and_restores_them() {
        let stored = ProxySettings {
            enabled: true,
            url: "socks5h://bob:hunter2@proxy.local:1080".to_string(),
            username: Some("alice".to_string()),
            password: Some("s3cret".to_string()),
        };
        let shown = stored.redacted();
        assert_eq!(shown.password.as_deref(), Some(SECRET_PLACEHOLDER));
        assert!(!shown.url.contains("hunter2"));
        assert!(shown.url.starts_with("socks5h://bob:"));
        assert!(shown.url.ends_with("@proxy.local:1080"));

        let back = shown.with_secrets_from(&stored);
        assert_eq!(back, stored);

        let changed = ProxySettings { password: Some("new".into()), ..stored.redacted() };
        assert_eq!(changed.with_secrets_from(&stored).password.as_deref(), Some("new"));

        // UI form: URL password moved to the password field
        let in_url = ProxySettings { password: None, ..stored };
        let form = ProxySettings {
            url: "socks5h://proxy.local:1080".into(),
            username: Some("bob".into()),
            password: in_url
                .redacted()
                .url
                .contains(SECRET_PLACEHOLDER)
                .then(|| SECRET_PLACEHOLDER.into()),
            ..in_url
        };
        assert_eq!(form.with_secrets_from(&in_url).password.as_deref(), Some("hunter2"));

        let plain = ProxySettings { url: "socks5://host:1".into(), ..ProxySettings::default() };
        assert_eq!(plain.redacted().url, "socks5://host:1");
        assert_eq!(plain.redacted().password, None);
    }

    use super::*;

    #[test]
    fn disabled_proxy_is_not_configured() {
        let settings = ProxySettings::default();
        assert!(!settings.is_configured());
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn enabled_proxy_requires_supported_scheme() {
        let mut settings = ProxySettings {
            enabled: true,
            url: "ftp://proxy:21".to_string(),
            ..Default::default()
        };
        assert!(settings.validate().is_err());

        settings.url = "http://proxy.local:8080".to_string();
        assert!(settings.validate().is_err());

        settings.url = "socks5h://127.0.0.1:1080".to_string();
        assert!(settings.validate().is_ok());
        assert!(settings.is_configured());
    }

    #[test]
    fn enabled_proxy_requires_url() {
        let settings =
            ProxySettings { enabled: true, url: "   ".to_string(), ..Default::default() };
        assert!(!settings.is_configured());
        assert!(settings.validate().is_err());
    }

    #[test]
    fn settings_round_trip_through_json() {
        let settings = ProxySettings {
            enabled: true,
            url: "socks5h://proxy.local:1080".to_string(),
            username: Some("user".to_string()),
            password: Some("pass".to_string()),
        };
        let json = serde_json::to_string(&settings).unwrap_or_default();
        let parsed: ProxySettings = serde_json::from_str(&json).unwrap_or_default();
        assert_eq!(parsed, settings);
    }

    #[test]
    fn missing_fields_default_to_disabled() {
        let parsed: ProxySettings = serde_json::from_str("{}").unwrap_or_default();
        assert_eq!(parsed, ProxySettings::default());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn builder_applies_and_rejects_proxy_settings() {
        let settings = ProxySettings {
            enabled: true,
            url: "socks5://127.0.0.1:9".to_string(),
            ..Default::default()
        };
        assert!(builder(Some(&settings)).is_ok());

        let invalid =
            ProxySettings { enabled: true, url: "not-a-url".to_string(), ..Default::default() };
        assert!(builder(Some(&invalid)).is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn client_times_out_on_stalled_server() {
        let Ok(listener) = tokio::net::TcpListener::bind("127.0.0.1:0").await else {
            return;
        };
        let Ok(addr) = listener.local_addr() else {
            return;
        };
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    drop(stream);
                });
            }
        });

        let Ok(client) = super::native::builder_with(None, std::time::Duration::from_millis(150))
            .and_then(|builder| builder.build().map_err(|error| error.to_string()))
        else {
            return;
        };

        let result = client.get(format!("http://{addr}")).send().await;
        assert!(result.is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn describe_joins_error_sources() {
        #[derive(Debug)]
        struct Inner;
        impl std::fmt::Display for Inner {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("credentials not accepted")
            }
        }
        impl std::error::Error for Inner {}

        #[derive(Debug)]
        struct Outer(Inner);
        impl std::fmt::Display for Outer {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("error connecting to socks proxy")
            }
        }
        impl std::error::Error for Outer {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                Some(&self.0)
            }
        }

        assert_eq!(
            super::describe(&Outer(Inner)),
            "error connecting to socks proxy: credentials not accepted"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn describe_skips_messages_already_present() {
        #[derive(Debug)]
        struct Inner;
        impl std::fmt::Display for Inner {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("proxy authorization required")
            }
        }
        impl std::error::Error for Inner {}

        #[derive(Debug)]
        struct Outer;
        impl std::fmt::Display for Outer {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("proxy authorization required")
            }
        }
        impl std::error::Error for Outer {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                Some(&Inner)
            }
        }

        assert_eq!(super::describe(&Outer), "proxy authorization required");
    }

    #[test]
    fn ip_api_answers_are_read() {
        let body = r#"{"status":"success","query":"185.65.1.2","countryCode":"SE","country":"Sweden","city":"Stockholm","isp":"Mullvad VPN AB","org":"M247"}"#;
        let info = super::parse_ip_api(body).unwrap();
        assert_eq!(info.ip, "185.65.1.2");
        assert_eq!(info.country.as_deref(), Some("SE"));
        assert_eq!(info.city.as_deref(), Some("Stockholm"));
        assert_eq!(info.org.as_deref(), Some("Mullvad VPN AB"));

        assert!(super::parse_ip_api(r#"{"status":"fail","query":"1.2.3.4"}"#).is_none());
        assert!(super::parse_ip_api(r#"{"query":"<html>"}"#).is_none());
        assert!(super::parse_ip_api("not json").is_none());
    }

    #[test]
    fn ipinfo_answers_are_read() {
        let body = r#"{"ip":"2a01:db8::1","city":"Paris","country":"FR","org":"AS12322 Free SAS"}"#;
        let info = super::parse_ipinfo(body).unwrap();
        assert_eq!(info.ip, "2a01:db8::1");
        assert_eq!(info.country.as_deref(), Some("FR"));
        assert_eq!(info.org.as_deref(), Some("AS12322 Free SAS"));
        assert!(super::parse_ipinfo(r#"{"ip":""}"#).is_none());
    }
}
