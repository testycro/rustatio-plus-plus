use crate::protocol::bencode;
use crate::torrent::ClientConfig;
use crate::{log_debug, log_error, log_info, log_trace, log_warn, proxy};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Write;
use std::net::{IpAddr, SocketAddr};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TrackerError {
    #[error("HTTP error: {0}")]
    HttpError(String),
    /// The tracker answered a scrape with an error status.
    #[error("HTTP error: HTTP status: {0}")]
    ScrapeStatus(StatusCode),
    #[error("Bencode error: {0}")]
    BencodeError(#[from] crate::protocol::bencode::BencodeError),
    #[error("Tracker returned error: {0}")]
    TrackerFailure(String),
    #[error("Invalid response: {0}")]
    InvalidResponse(String),
    #[error("URL parse error: {0}")]
    UrlError(#[from] url::ParseError),
}

impl From<reqwest::Error> for TrackerError {
    fn from(err: reqwest::Error) -> Self {
        Self::HttpError(proxy::describe(&err))
    }
}

impl TrackerError {
    /// The tracker refuses to be scraped, or has no scrape: asking again would get the same
    /// answer. Too many requests, a fault of the server or no answer at all may pass.
    pub const fn is_scrape_refusal(&self) -> bool {
        matches!(self, Self::ScrapeStatus(status) if matches!(status.as_u16(), 401 | 403 | 404 | 405 | 410 | 501))
    }
}

pub type Result<T> = std::result::Result<T, TrackerError>;

/// Scrape URL of a tracker: "scrape" in place of "announce" in its path. `None` when the path has
/// no "announce": the tracker cannot be scraped, and asking its announce URL instead would be an
/// announce without a peer.
fn scrape_url_of(tracker_url: &str) -> Option<String> {
    const ANNOUNCE: &str = "/announce";
    let path_end = tracker_url.find(['?', '#']).unwrap_or(tracker_url.len());
    // Only in the path: a host such as "announce.example.org" must not become "scrape.example.org"
    let host_start = tracker_url[..path_end].find("://").map_or(0, |index| index + 3);
    let path_start =
        tracker_url[host_start..path_end].find('/').map_or(path_end, |index| host_start + index);
    let at = path_start + tracker_url[path_start..path_end].rfind(ANNOUNCE)?;
    Some(format!("{}/scrape{}", &tracker_url[..at], &tracker_url[at + ANNOUNCE.len()..]))
}

/// Can this tracker be scraped?
pub fn supports_scrape(tracker_url: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    if super::udp_tracker::is_udp(tracker_url) {
        return true;
    }
    scrape_url_of(tracker_url).is_some()
}

pub type HttpResult = std::result::Result<HttpResponse, String>;

#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(test, mockall::automock)]
pub trait HttpClient: Send + Sync {
    async fn get(&self, url: String, agent: String) -> HttpResult;
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    status: StatusCode,
    body: Vec<u8>,
}

pub struct ReqwestHttpClient {
    client: reqwest::Client,
}

#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
impl HttpClient for ReqwestHttpClient {
    async fn get(&self, url: String, agent: String) -> HttpResult {
        let req = self.client.get(url).header(reqwest::header::USER_AGENT, agent);
        #[allow(unused_mut)]
        let mut res = req.send().await.map_err(|err| proxy::describe(&err))?;
        let status = res.status();

        if res.content_length().is_some_and(|len| len > MAX_TRACKER_RESPONSE_BYTES as u64) {
            return Err(too_large_response());
        }

        // Read in chunks to bound memory use.
        #[cfg(not(target_arch = "wasm32"))]
        let body = {
            let mut body = Vec::new();
            while let Some(chunk) = res.chunk().await.map_err(|err| proxy::describe(&err))? {
                if body.len() + chunk.len() > MAX_TRACKER_RESPONSE_BYTES {
                    return Err(too_large_response());
                }
                body.extend_from_slice(&chunk);
            }
            body
        };
        #[cfg(target_arch = "wasm32")]
        let body = {
            let body = res.bytes().await.map_err(|err| proxy::describe(&err))?;
            if body.len() > MAX_TRACKER_RESPONSE_BYTES {
                return Err(too_large_response());
            }
            body.to_vec()
        };

        Ok(HttpResponse { status, body })
    }
}

/// Most peers kept from an answer: what one peer exchange message can hold
const MAX_PEERS: usize = 50;

/// An address other peers can reach
pub(crate) const fn is_public_peer(peer: &SocketAddr) -> bool {
    let public = match peer.ip() {
        IpAddr::V4(ip) => {
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_unspecified()
                || ip.is_multicast()
                || ip.is_broadcast())
        }
        IpAddr::V6(ip) => {
            !(ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_multicast()
                || ip.is_unique_local()
                || ip.is_unicast_link_local())
        }
    };
    public && peer.port() != 0
}

/// Addresses of 6 bytes, or 18 with `v6`: the first public ones
pub(crate) fn compact_peers(bytes: &[u8], v6: bool) -> Vec<SocketAddr> {
    let size = if v6 { 18 } else { 6 };
    bytes
        .chunks(size)
        .filter_map(|peer| {
            let (ip, port) = peer.split_last_chunk::<2>()?;
            let ip = if v6 {
                IpAddr::from(<[u8; 16]>::try_from(ip).ok()?)
            } else {
                IpAddr::from(<[u8; 4]>::try_from(ip).ok()?)
            };
            Some(SocketAddr::new(ip, u16::from_be_bytes(*port)))
        })
        .filter(is_public_peer)
        .take(MAX_PEERS)
        .collect()
}

/// The peers of a tracker answer, compact (`peers`, `peers6`) or as a list of dictionaries
fn parse_peers(dict: &HashMap<Vec<u8>, serde_bencode::value::Value>) -> Vec<SocketAddr> {
    use serde_bencode::value::Value;
    let mut peers: Vec<SocketAddr> = match dict.get(b"peers".as_ref()) {
        Some(Value::Bytes(bytes)) => compact_peers(bytes, false),
        Some(Value::List(list)) => list
            .iter()
            .filter_map(|peer| {
                let Value::Dict(peer) = peer else { return None };
                let ip = bencode::get_string(peer, "ip").ok()?.parse().ok()?;
                let port = u16::try_from(bencode::get_int(peer, "port").ok()?).ok()?;
                Some(SocketAddr::new(ip, port))
            })
            .filter(is_public_peer)
            .collect(),
        _ => Vec::new(),
    };
    if let Some(Value::Bytes(bytes)) = dict.get(b"peers6".as_ref()) {
        peers.extend(compact_peers(bytes, true));
    }
    peers.truncate(MAX_PEERS);
    peers
}

/// Max tracker response size (real answers are a few KB at most).
const MAX_TRACKER_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

fn too_large_response() -> String {
    format!("Tracker response larger than {} KB, ignored", MAX_TRACKER_RESPONSE_BYTES / 1024)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TrackerEvent {
    Started,
    Stopped,
    Completed,
    None,
}

impl TrackerEvent {
    pub const fn as_str(&self) -> Option<&str> {
        match self {
            Self::Started => Some("started"),
            Self::Stopped => Some("stopped"),
            Self::Completed => Some("completed"),
            Self::None => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AnnounceRequest {
    pub info_hash: [u8; 20],
    pub peer_id: String,
    pub port: u16,
    pub uploaded: u64,
    pub downloaded: u64,
    pub left: u64,
    pub compact: bool,
    pub no_peer_id: bool,
    pub event: TrackerEvent,
    pub ip: Option<String>,
    pub numwant: Option<u32>,
    pub key: Option<String>,
    pub tracker_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnnounceResponse {
    /// Interval in seconds between announces
    pub interval: i64,

    /// Minimum announce interval
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_interval: Option<i64>,

    /// Tracker ID
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracker_id: Option<String>,

    /// Number of seeders. Some trackers (`TBDev`, `xbtit`...) only send it in scrapes: `None` then,
    /// never 0, which would say that the swarm has no seeder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub complete: Option<i64>,

    /// Number of leechers, `None` when the tracker leaves it out (see `complete`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub incomplete: Option<i64>,

    /// Warning message
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,

    /// Some of the peers of the torrent
    #[serde(default, skip_serializing)]
    pub peers: Vec<SocketAddr>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeResponse {
    pub complete: i64,
    pub incomplete: i64,
    pub downloaded: i64,
    pub name: Option<String>,
}

pub struct TrackerClient<C: HttpClient = ReqwestHttpClient> {
    http: C,
    client_config: ClientConfig,
}

impl<C: HttpClient> TrackerClient<C> {
    #[cfg(target_arch = "wasm32")]
    fn proxy_url() -> Option<String> {
        let window = web_sys::window()?;
        let storage = window.local_storage().ok()??;
        let proxy = storage.get_item("rustatio-proxy-url").ok()??;
        if proxy.is_empty() {
            None
        } else {
            Some(proxy)
        }
    }

    /// Send an announce request to the tracker
    pub async fn announce(
        &self,
        tracker_url: &str,
        request: &AnnounceRequest,
    ) -> Result<AnnounceResponse> {
        #[cfg(not(target_arch = "wasm32"))]
        if super::udp_tracker::is_udp(tracker_url) {
            super::udp_tracker::check_proxy()?;
            return super::udp_tracker::announce(tracker_url, request).await;
        }

        let announce_url = self.build_announce_url(tracker_url, request);

        // For WASM, check if proxy is configured
        #[cfg(target_arch = "wasm32")]
        let final_url = if let Some(proxy) = Self::proxy_url() {
            let encoded = percent_encoding::utf8_percent_encode(
                &announce_url,
                percent_encoding::NON_ALPHANUMERIC,
            )
            .to_string();
            format!("{}?url={}", proxy.trim_end_matches('/'), encoded)
        } else {
            announce_url.clone()
        };

        #[cfg(not(target_arch = "wasm32"))]
        let final_url = announce_url.clone();

        log_info!("Announcing to tracker: {}", tracker_url);
        log_debug!("Full announce URL: {}", final_url);

        let response = self
            .http
            .get(final_url, self.client_config.user_agent.clone())
            .await
            .map_err(TrackerError::HttpError)?;

        let status = response.status;
        log_trace!("Tracker response status: {}", status);

        if !status.is_success() {
            log_error!("Tracker request failed with status: {}", status);
            return Err(TrackerError::HttpError(format!("HTTP status: {status}")));
        }

        let body = response.body;
        log_debug!("Tracker response: {} bytes", body.len());
        log_trace!("Response body (hex): {:02X?}", &body[..body.len().min(100)]);

        self.parse_announce_response(&body)
    }

    /// Send a scrape request to the tracker
    pub async fn scrape(&self, tracker_url: &str, info_hash: &[u8; 20]) -> Result<ScrapeResponse> {
        #[cfg(not(target_arch = "wasm32"))]
        if super::udp_tracker::is_udp(tracker_url) {
            super::udp_tracker::check_proxy()?;
            return super::udp_tracker::scrape(tracker_url, info_hash).await;
        }

        let scrape_url = self.build_scrape_url(tracker_url, info_hash).ok_or_else(|| {
            TrackerError::InvalidResponse("this tracker has no scrape address".to_string())
        })?;

        log_info!("Scraping tracker: {}", scrape_url);

        let response = self
            .http
            .get(scrape_url, self.client_config.user_agent.clone())
            .await
            .map_err(TrackerError::HttpError)?;

        if !response.status.is_success() {
            return Err(TrackerError::ScrapeStatus(response.status));
        }

        let body = response.body;
        self.parse_scrape_response(&body, info_hash)
    }

    /// Build announce URL with all parameters
    fn build_announce_url(&self, tracker_url: &str, request: &AnnounceRequest) -> String {
        // Build query parameters manually since info_hash needs special encoding
        let info_hash_encoded: String =
            request.info_hash.iter().fold(String::new(), |mut acc, b| {
                let _ = write!(acc, "%{b:02X}");
                acc
            });

        let mut params = vec![
            format!("info_hash={}", info_hash_encoded),
            format!("peer_id={}", request.peer_id),
            format!("port={}", request.port),
            format!("uploaded={}", request.uploaded),
            format!("downloaded={}", request.downloaded),
            format!("left={}", request.left),
            format!("compact={}", if request.compact { "1" } else { "0" }),
        ];

        if request.no_peer_id {
            params.push("no_peer_id=1".to_string());
        }

        if let Some(event) = request.event.as_str() {
            params.push(format!("event={event}"));
        }

        if let Some(ref ip) = request.ip {
            params.push(format!("ip={ip}"));
        }

        if let Some(numwant) = request.numwant {
            params.push(format!("numwant={numwant}"));
        }

        if let Some(ref key) = request.key {
            params.push(format!("key={key}"));
        }

        if let Some(ref tracker_id) = request.tracker_id {
            // Sent by the tracker: any character may be in it
            let encoded = percent_encoding::utf8_percent_encode(
                tracker_id,
                percent_encoding::NON_ALPHANUMERIC,
            );
            params.push(format!("trackerid={encoded}"));
        }

        // Add client-specific parameters
        if self.client_config.supports_crypto {
            params.push("supportcrypto=1".to_string());
        }

        let query_string = params.join("&");
        let separator = if tracker_url.contains('?') { '&' } else { '?' };

        format!("{tracker_url}{separator}{query_string}")
    }

    #[allow(clippy::unused_self)]
    fn build_scrape_url(&self, tracker_url: &str, info_hash: &[u8; 20]) -> Option<String> {
        let scrape_url = scrape_url_of(tracker_url)?;

        // URL encode info_hash (same format as announce)
        let info_hash_encoded: String = info_hash.iter().fold(String::new(), |mut acc, b| {
            let _ = write!(acc, "%{b:02X}");
            acc
        });

        // Build URL with query parameter
        let separator = if scrape_url.contains('?') { '&' } else { '?' };
        Some(format!("{scrape_url}{separator}info_hash={info_hash_encoded}"))
    }

    /// Parse announce response from bencoded data
    fn parse_announce_response(&self, data: &[u8]) -> Result<AnnounceResponse> {
        log_trace!("Parsing announce response ({} bytes)", data.len());

        let Ok(value) = bencode::parse(data) else {
            // Try to provide a helpful error message about what the tracker returned
            let preview = self.format_response_preview(data);
            log_error!(
                "Failed to parse tracker response as bencode. Response preview: {}",
                preview
            );
            return Err(TrackerError::InvalidResponse(format!(
                "Tracker returned invalid response (not bencode). {preview}. This usually means: invalid passkey, torrent not registered, IP blocked, or tracker requires login."
            )));
        };
        let serde_bencode::value::Value::Dict(dict) = &value else {
            log_error!("Invalid response: not a dictionary");
            return Err(TrackerError::InvalidResponse("Response is not a dictionary".into()));
        };

        // Check for failure
        if let Some(serde_bencode::value::Value::Bytes(bytes)) =
            dict.get(b"failure reason".as_ref())
        {
            let reason = String::from_utf8_lossy(bytes).to_string();
            log_error!("Tracker returned failure: {}", reason);
            return Err(TrackerError::TrackerFailure(reason));
        }

        // Check for warning
        if let Some(serde_bencode::value::Value::Bytes(bytes)) =
            dict.get(b"warning message".as_ref())
        {
            let warning = String::from_utf8_lossy(bytes).to_string();
            log_warn!("Tracker warning: {}", warning);
        }

        // Extract required fields
        let interval = bencode::get_int(dict, "interval")?;
        let complete = bencode::get_int(dict, "complete").ok();
        let incomplete = bencode::get_int(dict, "incomplete").ok();

        log_debug!(
            "Parsed response: interval={}s, seeders={:?}, leechers={:?}",
            interval,
            complete,
            incomplete
        );

        // Extract optional fields
        let min_interval = dict.get(b"min interval".as_ref()).and_then(|v| match v {
            serde_bencode::value::Value::Int(i) => Some(*i),
            _ => None,
        });
        let tracker_id = dict.get(b"tracker id".as_ref()).and_then(|v| match v {
            serde_bencode::value::Value::Bytes(b) => Some(String::from_utf8_lossy(b).to_string()),
            _ => None,
        });
        let warning = dict.get(b"warning message".as_ref()).and_then(|v| match v {
            serde_bencode::value::Value::Bytes(b) => Some(String::from_utf8_lossy(b).to_string()),
            _ => None,
        });

        let peers = parse_peers(dict);

        Ok(AnnounceResponse {
            interval,
            min_interval,
            tracker_id,
            complete,
            incomplete,
            warning,
            peers,
        })
    }

    /// Parse scrape response from bencoded data
    fn parse_scrape_response(&self, data: &[u8], info_hash: &[u8; 20]) -> Result<ScrapeResponse> {
        let Ok(value) = bencode::parse(data) else {
            let preview = self.format_response_preview(data);
            log_error!("Failed to parse scrape response as bencode. Response preview: {}", preview);
            return Err(TrackerError::InvalidResponse(format!(
                "Tracker returned invalid scrape response (not bencode). {preview}"
            )));
        };
        let serde_bencode::value::Value::Dict(dict) = &value else {
            return Err(TrackerError::InvalidResponse("Response is not a dictionary".into()));
        };

        // Get the files dictionary
        let files = dict
            .get(b"files".as_ref())
            .and_then(|v| match v {
                serde_bencode::value::Value::Dict(d) => Some(d),
                _ => None,
            })
            .ok_or_else(|| {
                TrackerError::InvalidResponse("Missing 'files' in scrape response".into())
            })?;

        // Find our torrent's stats (the key is the raw info_hash bytes)
        let stats = files
            .get(info_hash.as_ref())
            .and_then(|v| match v {
                serde_bencode::value::Value::Dict(d) => Some(d),
                _ => None,
            })
            .ok_or_else(|| {
                TrackerError::InvalidResponse("Torrent not found in scrape response".into())
            })?;

        let complete = bencode::get_int(stats, "complete")?;
        let incomplete = bencode::get_int(stats, "incomplete")?;
        // Left out by some trackers, and only shown: not a reason to drop the peer counts
        let downloaded = bencode::get_int(stats, "downloaded").unwrap_or(0);
        let name = stats.get(b"name".as_ref()).and_then(|v| match v {
            serde_bencode::value::Value::Bytes(b) => Some(String::from_utf8_lossy(b).to_string()),
            _ => None,
        });

        Ok(ScrapeResponse { complete, incomplete, downloaded, name })
    }

    /// Format a preview of the response data for error messages
    #[allow(clippy::unused_self)]
    fn format_response_preview(&self, data: &[u8]) -> String {
        if data.is_empty() {
            return "Response was empty".to_string();
        }

        // Check for common HTML indicators
        let is_html = data.starts_with(b"<!DOCTYPE")
            || data.starts_with(b"<!doctype")
            || data.starts_with(b"<html")
            || data.starts_with(b"<HTML")
            || data.starts_with(b"<?xml");

        // Check for gzip magic bytes
        let is_gzip = data.len() >= 2 && data[0] == 0x1f && data[1] == 0x8b;

        if is_html {
            // Try to extract a meaningful snippet from HTML
            let text = String::from_utf8_lossy(&data[..data.len().min(500)]);
            // Try to find title or error message
            if let Some(start) = text.find("<title>").or_else(|| text.find("<TITLE>")) {
                if let Some(end) =
                    text[start..].find("</title>").or_else(|| text[start..].find("</TITLE>"))
                {
                    let title = &text[start + 7..start + end];
                    return format!("Received HTML page with title: \"{}\"", title.trim());
                }
            }
            return "Received HTML page instead of tracker response".to_string();
        }

        if is_gzip {
            return "Received gzip-compressed response (tracker may require Accept-Encoding header)".to_string();
        }

        // For other binary data, show a preview
        let preview_len = data.len().min(100);
        let text = String::from_utf8_lossy(&data[..preview_len]);

        // If it looks like text, show it
        if text.chars().filter(|c| c.is_ascii_graphic() || c.is_ascii_whitespace()).count()
            > preview_len / 2
        {
            format!(
                "Response starts with: \"{}{}\"",
                text.trim(),
                if data.len() > preview_len { "..." } else { "" }
            )
        } else {
            format!("Received {} bytes of binary data", data.len())
        }
    }
}

impl TrackerClient<ReqwestHttpClient> {
    /// Create a new `TrackerClient`.
    ///
    /// If `shared_client` is provided, it will be reused (saving ~1-5 MB per instance).
    /// User-Agent is set per-request so different instances can emulate different BT clients.
    pub fn new(
        client_config: ClientConfig,
        shared_client: Option<reqwest::Client>,
    ) -> Result<Self> {
        log_debug!("Creating TrackerClient with User-Agent: {}", client_config.user_agent);

        let client = if let Some(c) = shared_client {
            c
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            {
                reqwest::Client::builder()
                    .timeout(std::time::Duration::from_secs(30))
                    .gzip(true)
                    .build()?
            }

            #[cfg(target_arch = "wasm32")]
            {
                reqwest::Client::builder().build()?
            }
        };

        Ok(Self { http: ReqwestHttpClient { client }, client_config })
    }

    /// The same connections, with the requests made as another client.
    #[must_use]
    pub fn impersonating(&self, client_config: ClientConfig) -> Self {
        Self { http: ReqwestHttpClient { client: self.http.client.clone() }, client_config }
    }

    /// The client the requests are made as.
    pub const fn client_config(&self) -> &ClientConfig {
        &self.client_config
    }
}

#[cfg(test)]
mod tests;
