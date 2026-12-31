//! How the daemon talks to the app: its REST API (`/api/...`) and the stream of its logs.
//!
//! The daemon only depends on the [`Backend`] trait; [`HttpBackend`] speaks to the server, or to
//! the loopback bridge of the desktop app, which expose the same routes.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use futures_util::stream::{self, BoxStream};
use futures_util::StreamExt;
use serde_json::Value;

use crate::logger::{global_rust_log_level, DaemonLog, Level};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Patch,
    Delete,
}

impl Method {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }
}

/// Lines of the log stream of the app (server-sent events), as received.
pub type LogLines = BoxStream<'static, Result<String, String>>;

#[async_trait]
pub trait Backend: Send + Sync {
    /// The app answers its health check.
    async fn health(&self) -> bool;

    /// Calls `/api/<endpoint>`. The answer is the JSON of a successful call that carries data,
    /// `None` when the call failed or answered without data.
    async fn request(
        &self,
        method: Method,
        endpoint: &str,
        payload: Option<Value>,
    ) -> Option<Value>;

    /// Connects to `/api/logs`.
    async fn logs(&self) -> Result<LogLines, String>;

    /// The log stream has the INFO lines of the app (its announces): `RUST_LOG` allows them.
    fn sends_info(&self) -> bool {
        sends_info_by_env()
    }
}

fn sends_info_by_env() -> bool {
    let rust_log = std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into());
    global_rust_log_level(&rust_log) <= Level::Info
}

const MAX_ATTEMPTS: u32 = 3;
const RETRY_DELAY: Duration = Duration::from_secs(2);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
/// A start, a stop or a deletion only answers after the trackers did, and each of them may take
/// 30 seconds.
const ACTION_TIMEOUT: Duration = Duration::from_mins(2);
const HEALTH_TIMEOUT: Duration = Duration::from_secs(3);

fn timeout_of(method: Method, endpoint: &str) -> Duration {
    match method {
        // The app reads every torrent file of the folder to answer
        Method::Get if endpoint == "watch/files" => ACTION_TIMEOUT,
        Method::Get => REQUEST_TIMEOUT,
        Method::Post | Method::Patch | Method::Delete => ACTION_TIMEOUT,
    }
}

pub struct HttpBackend {
    base_url: String,
    token: Option<String>,
    client: reqwest::Client,
    log: Arc<DaemonLog>,
    info_check: Option<fn() -> bool>,
}

impl HttpBackend {
    pub fn new(base_url: &str, token: Option<String>, log: Arc<DaemonLog>) -> Self {
        // The app is on this machine: never go through a proxy
        let client = reqwest::Client::builder().no_proxy().build().unwrap_or_default();
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            token: token.filter(|token| !token.is_empty()),
            client,
            log,
            info_check: None,
        }
    }

    /// For an app that filters its log stream itself, whatever `RUST_LOG`: `check` tells whether
    /// the INFO lines are sent now.
    #[must_use]
    pub const fn with_info_check(mut self, check: fn() -> bool) -> Self {
        self.info_check = Some(check);
        self
    }

    fn builder(&self, method: reqwest::Method, url: &str) -> reqwest::RequestBuilder {
        let builder = self.client.request(method, url).header("Accept", "application/json");
        match &self.token {
            Some(token) => builder.bearer_auth(token),
            None => builder,
        }
    }

    async fn attempt(
        &self,
        method: Method,
        url: &str,
        timeout: Duration,
        payload: Option<&Value>,
    ) -> Result<Option<Value>, String> {
        let verb = match method {
            Method::Get => reqwest::Method::GET,
            Method::Post => reqwest::Method::POST,
            Method::Patch => reqwest::Method::PATCH,
            Method::Delete => reqwest::Method::DELETE,
        };
        let mut request = self.builder(verb, url).timeout(timeout);
        if let (Some(payload), Method::Post | Method::Patch) = (payload, method) {
            request = request.json(payload);
        }

        let response = request.send().await.map_err(|e| e.to_string())?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("HTTP {status}"));
        }
        let data: Value = response.json().await.map_err(|e| e.to_string())?;
        self.log
            .log(&format!("API Response <- {} {url} Status: {status}", method.as_str()), "trace");
        Ok(Some(data))
    }
}

/// What a successful answer is worth: the JSON when it carries data, nothing otherwise.
fn answer_of(data: Value) -> Result<Option<Value>, ()> {
    let carries_data = |keys: &[&str]| keys.iter().any(|key| data.get(key).is_some());
    if data.get("success") == Some(&Value::Bool(true)) {
        return Ok(carries_data(&["data", "stats", "config"]).then_some(data));
    }
    if carries_data(&["data"]) {
        return Ok(Some(data));
    }
    // Neither a success nor data: try again
    Err(())
}

#[async_trait]
impl Backend for HttpBackend {
    async fn health(&self) -> bool {
        let url = format!("{}/health", self.base_url);
        let Ok(response) =
            self.builder(reqwest::Method::GET, &url).timeout(HEALTH_TIMEOUT).send().await
        else {
            return false;
        };
        response.text().await.is_ok_and(|text| text == "OK")
    }

    async fn request(
        &self,
        method: Method,
        endpoint: &str,
        payload: Option<Value>,
    ) -> Option<Value> {
        let url = format!("{}/api/{endpoint}", self.base_url);
        self.log.log(
            &format!("API Request -> {} {url} with payload: {payload:?}", method.as_str()),
            "trace",
        );

        let timeout = timeout_of(method, endpoint);
        for attempt in 1..=MAX_ATTEMPTS {
            let started = Instant::now();
            match self.attempt(method, &url, timeout, payload.as_ref()).await {
                Ok(Some(data)) => {
                    if let Ok(answer) = answer_of(data) {
                        return answer;
                    }
                }
                Ok(None) => {}
                // The app had plenty of time: asking for the same action again would not help
                Err(error)
                    if attempt == MAX_ATTEMPTS
                        || method != Method::Get && started.elapsed() >= ACTION_TIMEOUT =>
                {
                    self.log.log(
                        &format!(
                            "Failed to {} {endpoint} after {attempt} attempts. Error: {error}",
                            method.as_str()
                        ),
                        "f_error",
                    );
                    return None;
                }
                Err(_) => {
                    self.log.log(
                        &format!(
                            "Attempt {attempt} failed for {} {endpoint}. Retrying in 2 seconds...",
                            method.as_str()
                        ),
                        "f_error",
                    );
                    tokio::time::sleep(RETRY_DELAY).await;
                }
            }
        }
        None
    }

    async fn logs(&self) -> Result<LogLines, String> {
        let url = format!("{}/api/logs", self.base_url);
        let response = self
            .builder(reqwest::Method::GET, &url)
            .header("Accept", "text/event-stream")
            .header("Cache-Control", "no-cache")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(format!("HTTP {}", response.status()));
        }
        Ok(lines_of(response.bytes_stream()))
    }

    fn sends_info(&self) -> bool {
        self.info_check.map_or_else(sends_info_by_env, |check| check())
    }
}

struct LineReader {
    bytes: BoxStream<'static, reqwest::Result<bytes::Bytes>>,
    buffer: Vec<u8>,
    ready: VecDeque<String>,
    failed: bool,
}

/// Splits a byte stream into lines (`\n` or `\r\n`).
fn lines_of(
    bytes: impl futures_util::Stream<Item = reqwest::Result<bytes::Bytes>> + Send + 'static,
) -> LogLines {
    let reader = LineReader {
        bytes: bytes.boxed(),
        buffer: Vec::new(),
        ready: VecDeque::new(),
        failed: false,
    };

    stream::unfold(reader, |mut reader| async move {
        loop {
            if let Some(line) = reader.ready.pop_front() {
                return Some((Ok(line), reader));
            }
            if reader.failed {
                return None;
            }
            match reader.bytes.next().await {
                Some(Ok(chunk)) => {
                    reader.buffer.extend_from_slice(&chunk);
                    while let Some(end) = reader.buffer.iter().position(|byte| *byte == b'\n') {
                        let line: Vec<u8> = reader.buffer.drain(..=end).collect();
                        let text = String::from_utf8_lossy(&line);
                        reader.ready.push_back(text.trim_end_matches(['\r', '\n']).to_string());
                    }
                }
                Some(Err(e)) => {
                    reader.failed = true;
                    return Some((Err(e.to_string()), reader));
                }
                None => return None,
            }
        }
    })
    .boxed()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_success_with_data_is_an_answer() {
        let answer = answer_of(json!({ "success": true, "data": [1] })).unwrap();
        assert_eq!(answer, Some(json!({ "success": true, "data": [1] })));
        assert!(answer_of(json!({ "success": true, "stats": {} })).unwrap().is_some());
    }

    #[test]
    fn a_success_without_data_is_not() {
        assert_eq!(answer_of(json!({ "success": true })).unwrap(), None);
    }

    #[test]
    fn data_without_success_is_an_answer_and_anything_else_is_retried() {
        assert!(answer_of(json!({ "data": [] })).unwrap().is_some());
        assert!(answer_of(json!({ "success": false, "error": "x" })).is_err());
        assert!(answer_of(json!([])).is_err());
    }

    /// An app whose tracker takes more than the time given to a simple reading.
    #[tokio::test]
    async fn an_action_that_waits_for_a_tracker_is_not_a_failure() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let app = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let _ = stream.read(&mut [0; 4096]).await;
            tokio::time::sleep(REQUEST_TIMEOUT + Duration::from_millis(500)).await;
            let body = r#"{"success":true,"data":{}}"#;
            let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length";
            let answer = format!("{head}: {}\r\n\r\n{body}", body.len());
            let _ = stream.write_all(answer.as_bytes()).await;
        });

        let log = Arc::new(DaemonLog::new(crate::logger::Level::Off));
        let backend = HttpBackend::new(&url, None, log);
        assert!(backend.request(Method::Post, "faker/a/stop", None).await.is_some());
        app.await.unwrap();
    }

    #[tokio::test]
    async fn lines_are_rebuilt_from_chunks() {
        let chunks = vec![
            Ok(bytes::Bytes::from("data: {\"a\"")),
            Ok(bytes::Bytes::from(":1}\r\n\r\n: keep")),
            Ok(bytes::Bytes::from("alive\ndata: 2\n")),
        ];
        let lines: Vec<_> = lines_of(stream::iter(chunks)).collect().await;
        let lines: Vec<String> = lines.into_iter().map(Result::unwrap).collect();
        assert_eq!(lines, vec!["data: {\"a\":1}", "", ": keepalive", "data: 2"]);
    }
}
