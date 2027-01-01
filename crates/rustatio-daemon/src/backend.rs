//! How the daemon talks to the app: its REST API (`/api/...`) and the stream of its logs.
//!
//! The daemon only depends on the [`Backend`] trait; [`HttpBackend`] speaks to the server, or to
//! the loopback bridge of the desktop app, which expose the same routes.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use futures_util::stream::{self, BoxStream};
use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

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

/// The id of a `faker/<id>/start` or `faker/<id>/stop`, which waits for the trackers.
fn waits_for_trackers(method: Method, endpoint: &str) -> Option<&str> {
    let path = endpoint.strip_prefix("faker/").filter(|_| method == Method::Post)?;
    path.strip_suffix("/start").or_else(|| path.strip_suffix("/stop"))
}

/// A start or a stop sent to the app, over once `done` is cancelled.
struct Sent {
    endpoint: String,
    done: CancellationToken,
}

#[derive(Clone)]
pub struct HttpBackend {
    base_url: String,
    token: Option<String>,
    client: reqwest::Client,
    log: Arc<DaemonLog>,
    info_check: Option<fn() -> bool>,
    /// The last start or stop of each instance, while the app has not answered.
    sent: Arc<Mutex<HashMap<String, Sent>>>,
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
            sent: Arc::default(),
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

    async fn send(&self, method: Method, endpoint: &str, payload: Option<Value>) -> Option<Value> {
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

    /// Sends a start or a stop, and goes on without the answer when a tracker is slow to reply:
    /// the other rules and torrents would wait for it. The app finishes the action meanwhile.
    async fn send_without_waiting(
        &self,
        id: &str,
        method: Method,
        endpoint: &str,
        payload: Option<Value>,
    ) -> Option<Value> {
        let accepted = || Some(json!({ "success": true, "data": {} }));
        let before = {
            let mut sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
            sent.retain(|_, action| !action.done.is_cancelled());
            sent.get(id).map(|action| (action.endpoint == endpoint, action.done.clone()))
        };
        match before {
            // The app is still at it: once is enough
            Some((true, _)) => return accepted(),
            // A stop never overtakes the start before it, nor the other way round
            Some((false, done)) => done.cancelled().await,
            None => {}
        }

        let done = CancellationToken::new();
        let action = Sent { endpoint: endpoint.to_string(), done: done.clone() };
        self.sent.lock().unwrap_or_else(PoisonError::into_inner).insert(id.to_string(), action);
        let (backend, path) = (self.clone(), endpoint.to_string());
        let mut task = tokio::spawn(async move {
            let _done = done.drop_guard();
            backend.send(method, &path, payload).await
        });
        if let Ok(answer) = tokio::time::timeout(REQUEST_TIMEOUT, &mut task).await {
            return answer.ok().flatten();
        }
        self.log.log("The tracker is slow to answer: going on without waiting for it", "f_data");
        accepted()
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
        match waits_for_trackers(method, endpoint) {
            Some(id) => self.send_without_waiting(id, method, endpoint, payload).await,
            None => self.send(method, endpoint, payload).await,
        }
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

    #[test]
    fn only_a_start_and_a_stop_wait_for_trackers() {
        assert_eq!(waits_for_trackers(Method::Post, "faker/a/start"), Some("a"));
        assert_eq!(waits_for_trackers(Method::Post, "faker/a/stop"), Some("a"));
        assert_eq!(waits_for_trackers(Method::Get, "faker/a/stop"), None);
        assert_eq!(waits_for_trackers(Method::Post, "grid/stop"), None);
    }

    #[tokio::test]
    async fn a_silent_tracker_does_not_hold_the_daemon() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        // Takes every request, and answers those of "a" only once told
        async fn answer(
            mut stream: tokio::net::TcpStream,
            seen: Arc<Mutex<Vec<String>>>,
            told: CancellationToken,
        ) {
            let mut buffer = [0; 4096];
            let read = stream.read(&mut buffer).await.unwrap_or(0);
            let text = String::from_utf8_lossy(&buffer[..read]).into_owned();
            let path = text.split(' ').nth(1).unwrap_or_default().to_string();
            let waits = path.contains("/a/");
            seen.lock().unwrap().push(path);
            if waits {
                told.cancelled().await;
            }
            let body = r#"{"success":true,"data":{}}"#;
            let head = "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length";
            let text = format!("{head}: {}\r\n\r\n{body}", body.len());
            let _ = stream.write_all(text.as_bytes()).await;
        }

        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let told = CancellationToken::new();
        let (requests, wait) = (Arc::clone(&seen), told.clone());
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(answer(stream, Arc::clone(&requests), wait.clone()));
            }
        });

        let log = Arc::new(DaemonLog::new(crate::logger::Level::Off));
        let backend = HttpBackend::new(&url, None, log);
        let started = Instant::now();
        assert!(backend.request(Method::Post, "faker/a/start", None).await.is_some());
        // Asked again by the next cycle: not sent twice
        assert!(backend.request(Method::Post, "faker/a/start", None).await.is_some());
        assert!(backend.request(Method::Post, "faker/b/start", None).await.is_some());
        assert!(started.elapsed() < REQUEST_TIMEOUT + Duration::from_secs(2));
        assert_eq!(*seen.lock().unwrap(), vec!["/api/faker/a/start", "/api/faker/b/start"]);

        // The stop waits for the end of the start
        let stopping = backend.clone();
        let stop =
            tokio::spawn(async move { stopping.request(Method::Post, "faker/a/stop", None).await });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(seen.lock().unwrap().len(), 2);
        told.cancel();
        assert!(stop.await.unwrap().is_some());
        assert_eq!(seen.lock().unwrap().last().unwrap(), "/api/faker/a/stop");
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
