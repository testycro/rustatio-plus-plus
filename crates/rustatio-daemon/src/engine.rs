//! The daemon itself: reads the instances of the app, applies the rules, and runs the log
//! watcher. One [`Engine`] lives from a start of the daemon to its stop.

use std::collections::{BTreeSet, HashSet, VecDeque};
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::backend::{Backend, Method};
use crate::config::ConfigManager;
use crate::logger::DaemonLog;
use crate::rules::{get_path, parse_rules, EvalContext, RandomCache, Rule, RuleProblem};
use crate::watch_rules::{
    moved_rules, parse_watch_rules, WatchAction, WatchRule, DEFAULT_ANNOUNCE, DEFAULT_WATCH_RULES,
};
use crate::watcher::{format_duration, LogEvent, Params, Revert, Trigger, WatcherState};

mod instances;
mod log_watch;
mod rule_cycle;
mod runtime;
#[cfg(test)]
mod tests;

/// Watcher settings of earlier versions, now options of each watcher rule.
const RETIRED_WATCHER_KEYS: [&str; 4] =
    ["WATCHER_MAX_STRIKE", "WATCHER_STRIKE_TIME", "WATCHER_PAUSE_TIME", "WATCHER_ANNOUNCE_TIMEOUT"];

/// Delay before the first cycle, and minimum duration of a cycle.
const INITIAL_INTERVAL: u64 = 10;
/// The instances are read again when they are older than 20 times what reading them took
/// (so reading never costs more than about 5 % of the time), within these bounds.
const AGE_FACTOR: u32 = 20;
const MIN_AGE: Duration = Duration::from_secs(1);
const MAX_AGE: Duration = Duration::from_secs(10);

/// How old the instances may get, from the time the last reading took.
fn age_limit(read: Duration) -> Duration {
    (read * AGE_FACTOR).clamp(MIN_AGE, MAX_AGE)
}

const STREAM_SILENCE: Duration = Duration::from_mins(1);
const RECONNECT_DELAY: Duration = Duration::from_secs(5);
/// How often the end of the strikes and of the actions is checked while logs arrive.
const EXPIRATION_CHECK_INTERVAL: Duration = Duration::from_secs(1);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// Can `action` be applied to an instance in this state?
pub fn is_action_valid(action: &str, state: &str) -> bool {
    match action {
        "start" => state == "Stopped",
        "stop" => matches!(state, "Running" | "Stopping"),
        "pause" => state == "Running",
        "resume" => state == "Paused",
        _ => matches!(action, "update" | "addtags" | "removetags" | "delete"),
    }
}

/// `name.torrent`, then `name (1).torrent`, `name (2).torrent`... in `folder`.
fn numbered_names(folder: &Path, file: &OsStr) -> impl Iterator<Item = PathBuf> {
    let name = Path::new(file);
    let stem = name.file_stem().unwrap_or(file).to_string_lossy().into_owned();
    let extension = name.extension().map(|ext| format!(".{}", ext.to_string_lossy()));
    let extension = extension.unwrap_or_default();
    let folder = folder.to_path_buf();
    std::iter::once(folder.join(file))
        .chain((1_u64..).map(move |n| folder.join(format!("{stem} ({n}){extension}"))))
}

/// A name that is free in `folder`.
fn free_name(folder: &Path, file: &OsStr) -> PathBuf {
    numbered_names(folder, file).find(|path| !path.exists()).unwrap_or_else(|| folder.join(file))
}

/// The copy of `source` already in `folder` under one of these names.
fn same_file(folder: &Path, file: &OsStr, source: &Path) -> Option<PathBuf> {
    let mut copies = numbered_names(folder, file).take_while(|path| path.exists()).peekable();
    copies.peek()?;
    let content = std::fs::read(source).ok()?;
    copies.find(|path| std::fs::read(path).is_ok_and(|copy| copy == content))
}

pub(crate) fn state_of(instance: &Value) -> String {
    get_path(instance, "stats.state").and_then(Value::as_str).unwrap_or_default().to_string()
}

pub(crate) fn name_of(instance: &Value) -> String {
    name_str(instance).to_string()
}

/// The name of a torrent, without copying it.
fn name_str(instance: &Value) -> &str {
    get_path(instance, "torrent.name").and_then(Value::as_str).unwrap_or_default()
}

pub(crate) fn id_of(instance: &Value) -> Value {
    instance.get("id").cloned().unwrap_or(Value::Null)
}

pub(crate) fn announce_of(instance: &Value) -> String {
    get_path(instance, "torrent.announce")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_lowercase()
}

/// Tags of an instance (a list, or a `a, b` string).
pub(crate) fn tags_of(instance: &Value) -> Vec<String> {
    match instance.get("tags") {
        Some(Value::Array(items)) => {
            items.iter().filter_map(Value::as_str).map(str::to_string).collect()
        }
        Some(Value::String(text)) => {
            text.split(',').map(str::trim).filter(|t| !t.is_empty()).map(str::to_string).collect()
        }
        _ => Vec::new(),
    }
}

pub(crate) fn info_hash_hex(instance: &Value) -> String {
    get_path(instance, "torrent.info_hash").and_then(Value::as_array).map_or_default(|bytes| {
        bytes.iter().filter_map(Value::as_u64).fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{:02x}", byte & 0xff);
            hex
        })
    })
}

pub(crate) fn split_list(text: &str) -> Vec<String> {
    text.split(',').map(str::trim).filter(|t| !t.is_empty()).map(str::to_string).collect()
}

/// The settings of an instance created without any default configuration saved.
pub(crate) fn builtin_defaults() -> Value {
    let config = rustatio_core::FakerConfig::default().with_default_client();
    serde_json::to_value(config).unwrap_or_else(|_| json!({}))
}

fn default_config_of(data: Value) -> Value {
    // `default_config` is null in the state file until one is saved: the instances are then
    // created with the built-in settings, and the rules use them too
    let defaults = data.get("default_config").cloned().unwrap_or(data);
    if defaults.is_object() {
        defaults
    } else {
        builtin_defaults()
    }
}

/// The default settings in the text of the defaults file, the built-in ones when it cannot be
/// read.
pub(crate) fn defaults_in(text: &str) -> Value {
    serde_json::from_str(text).map_or_else(|_| builtin_defaults(), default_config_of)
}

/// The default settings the app uses now, preset and VPN port included. `None` when it does not
/// answer, or with anything but settings.
async fn app_defaults(backend: &dyn Backend) -> Option<Value> {
    let answer = backend.request(Method::Get, "config/default", None).await?;
    answer.get("data").filter(|data| data.is_object()).cloned()
}

/// The default setting an `update` rule copies (`config.KEY = default_config.<key>`).
pub(crate) fn assigned_default(rule: &Rule) -> Option<&str> {
    if rule.action != "update" {
        return None;
    }
    let (_, value) = rule.assign.split_once('=')?;
    value.trim().trim_end_matches(';').trim().strip_prefix("default_config.")
}

/// The keys written after `default_config.` in the rules (condition, or value of an `update`).
fn default_keys_of(rules: &[Rule]) -> BTreeSet<String> {
    let assigned = rules.iter().filter_map(assigned_default).map(str::to_string);
    rules.iter().flat_map(|rule| rule.default_keys.iter().cloned()).chain(assigned).collect()
}

/// The default settings to study the text of the rules with: those of the app, or of the file
/// when it does not answer (see [`Engine::refresh_defaults`]).
pub(crate) async fn defaults_for(
    rules: &str,
    backend: &dyn Backend,
    config: &ConfigManager,
) -> Value {
    if config.uses_app_defaults() && !default_keys_of(&parse_rules(rules).0).is_empty() {
        if let Some(defaults) = app_defaults(backend).await {
            return defaults;
        }
    }
    defaults_in(&std::fs::read_to_string(config.settings().defaults_file).unwrap_or_default())
}

/// The value written after `config.KEY =` in an `update` rule.
pub(crate) fn assignment_value(raw: &str, defaults: &Value) -> Value {
    let raw = raw.trim();
    if let Some(key) = raw.strip_prefix("default_config.") {
        return get_path(defaults, key).cloned().unwrap_or(Value::Null);
    }
    match raw.to_lowercase().as_str() {
        "true" => return Value::Bool(true),
        "false" => return Value::Bool(false),
        "null" => return Value::Null,
        _ => {}
    }
    let quoted = |q: char| raw.len() >= 2 && raw.starts_with(q) && raw.ends_with(q);
    if quoted('"') || quoted('\'') {
        return Value::String(raw[1..raw.len() - 1].to_string());
    }
    let number = if raw.contains('.') {
        raw.parse::<f64>().ok().and_then(serde_json::Number::from_f64)
    } else {
        raw.parse::<i64>().ok().map(serde_json::Number::from)
    };
    number.map_or_else(|| Value::String(raw.to_string()), Value::Number)
}

/// Percent-encoding of a query value (`/` stays).
fn quote(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// How long the last rules took to process, to notice when the app slows down.
///
/// A rule is compared with the average of the last [`Window::SIZE`] rules *of the same kind*:
/// those that applied an action (a call to the app, slow) and those that did not (quick). A rule
/// more than 50 % slower than its kind means the instances may have changed meanwhile: they are
/// read again before the next rule. Normally a cycle reads them once; at worst once per rule.
#[derive(Debug, Default)]
struct RuleTimes {
    idle: Window,
    acting: Window,
}

impl RuleTimes {
    /// Adds the duration of a rule. `true` when it is much slower than the previous rules that
    /// did the same (an action or not).
    fn record(&mut self, took: Duration, acted: bool) -> bool {
        if acted { &mut self.acting } else { &mut self.idle }.record(took)
    }
}

#[derive(Debug, Default)]
struct Window {
    recent: VecDeque<Duration>,
    total: Duration,
}

impl Window {
    const SIZE: usize = 100;
    /// No judgment before this many rules were timed.
    const MIN_SAMPLES: usize = 5;
    /// A rule is slow above this multiple of the average (+50 %).
    const SLOWDOWN: f64 = 1.5;
    /// Below this, a rule is never slow: reading the list would cost more than it protects.
    const FLOOR: Duration = Duration::from_millis(20);

    fn record(&mut self, took: Duration) -> bool {
        let slow = self.recent.len() >= Self::MIN_SAMPLES
            && took > Self::FLOOR
            && took.as_secs_f64() > self.average().as_secs_f64() * Self::SLOWDOWN;
        self.recent.push_back(took);
        self.total += took;
        if self.recent.len() > Self::SIZE {
            if let Some(old) = self.recent.pop_front() {
                self.total = self.total.saturating_sub(old);
            }
        }
        slow
    }

    fn average(&self) -> Duration {
        u32::try_from(self.recent.len())
            .ok()
            .filter(|n| *n > 0)
            .map_or(Duration::ZERO, |n| self.total / n)
    }
}

pub struct Engine {
    backend: Arc<dyn Backend>,
    config: Arc<ConfigManager>,
    log: Arc<DaemonLog>,
    instances: Mutex<Vec<Value>>,
    watcher: Mutex<WatcherState>,
    defaults: Mutex<Value>,
    /// Missing keys already logged: each one once, until the defaults change or the rules are read
    /// again
    reported_keys: Mutex<HashSet<String>>,
    rules: Mutex<Arc<Vec<Rule>>>,
    watch_rules: Mutex<Arc<Vec<WatchRule>>>,
    random: Mutex<RandomCache>,
    rule_times: Mutex<RuleTimes>,
    /// How long the last reading of the instances took.
    read_time: Mutex<Duration>,
    stop: CancellationToken,
    watcher_stop: Mutex<CancellationToken>,
    watcher_task: Mutex<Option<JoinHandle<()>>>,
    watcher_error: Mutex<Option<String>>,
    watcher_crashed: AtomicBool,
}

/// The first instance, completed with the fields that only other ones have.
///
/// A comment, a creation date or a time left is not there for every torrent. A condition on a field
/// that no instance has is a mistake.
pub fn fields_of(instances: &[Value]) -> Option<Value> {
    let (first, others) = instances.split_first()?;
    let mut fields = first.clone();
    for other in others {
        add_fields(&mut fields, other);
    }
    Some(fields)
}

fn add_fields(fields: &mut Value, other: &Value) {
    let Value::Object(other_fields) = other else {
        return;
    };
    if fields.is_null() {
        *fields = other.clone();
        return;
    }
    if let Value::Object(map) = fields {
        for (key, value) in other_fields {
            match map.get_mut(key) {
                Some(field) => add_fields(field, value),
                None => {
                    map.insert(key.clone(), value.clone());
                }
            }
        }
    }
}

/// Ids are numbers or strings; in a URL, no quotes.
fn id_text(id: &Value) -> String {
    id.as_str().map_or_else(|| id.to_string(), str::to_string)
}

#[cfg(test)]
mod archive_tests {
    use super::{free_name, same_file};
    use std::ffi::OsStr;

    #[test]
    fn a_torrent_already_archived_is_not_copied_again() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let source = folder.path().join("source");
        std::fs::write(&source, "torrent")?;
        let name = OsStr::new("a.torrent");
        assert_eq!(same_file(folder.path(), name, &source), None);

        // Another torrent of the same name: a numbered copy, found again at the next cycle
        std::fs::write(folder.path().join(name), "other")?;
        assert_eq!(same_file(folder.path(), name, &source), None);
        let copy = free_name(folder.path(), name);
        assert_eq!(copy, folder.path().join("a (1).torrent"));
        std::fs::copy(&source, &copy)?;
        assert_eq!(same_file(folder.path(), name, &source), Some(copy));
        Ok(())
    }
}
