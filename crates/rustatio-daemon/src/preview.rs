//! What the rules would do right now, without doing it: the real engine runs one cycle on a copy
//! of the torrents, against an app that only takes notes.
//!
//! The random thresholds (`1.4 - 2.4`) are those the running daemon has drawn. One that is not
//! drawn yet can take any value: the cycle runs twice, with the lowest and the highest one, and
//! what only happens in one of them is reported as possible.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::{json, Map, Value};

use crate::backend::{Backend, LogLines, Method};
use crate::config::ConfigManager;
use crate::engine::Engine;
use crate::logger::{DaemonLog, Level};
use crate::rules::get_path;

/// Names shown for each kind of action.
pub(crate) const MAX_NAMES: usize = 50;

type Call = (Method, String, Option<Value>);

/// The torrents are given once, every change is accepted and written down.
pub struct NoteTaker {
    instances: Mutex<Option<Vec<Value>>>,
    calls: Mutex<Vec<Call>>,
}

impl NoteTaker {
    pub fn new(instances: Vec<Value>) -> Arc<Self> {
        Arc::new(Self { instances: Mutex::new(Some(instances)), calls: Mutex::new(Vec::new()) })
    }

    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().map_or_default(|calls| calls.clone())
    }
}

#[async_trait]
impl Backend for NoteTaker {
    async fn health(&self) -> bool {
        true
    }

    async fn request(
        &self,
        method: Method,
        endpoint: &str,
        payload: Option<Value>,
    ) -> Option<Value> {
        if method == Method::Get {
            // Asked again (a slow cycle), the engine keeps its own copy, with its changes.
            // No file in the watch folder either: nothing on the disk is ever touched
            if endpoint == "watch/files" {
                return Some(json!({ "success": true, "data": [] }));
            }
            let instances = (endpoint == "instances")
                .then(|| self.instances.lock().ok().and_then(|mut list| list.take()))
                .flatten()?;
            return Some(json!({ "success": true, "data": instances }));
        }
        if let Ok(mut calls) = self.calls.lock() {
            calls.push((method, endpoint.to_string(), payload));
        }
        Some(json!({ "success": true, "data": {} }))
    }

    async fn logs(&self) -> Result<LogLines, String> {
        Err("preview".to_string())
    }
}

/// `faker/<id>/start` → `<id>`.
fn id_in<'e>(endpoint: &'e str, before: &str, after: &str) -> Option<&'e str> {
    endpoint.strip_prefix(before)?.strip_suffix(after)
}

/// What the rules do, for each kind of action: the ids of the torrents (two can have the same
/// name).
type Actions = BTreeMap<&'static str, Vec<String>>;

fn text_of(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_string)
}

fn action_of((method, endpoint, payload): &Call) -> (&'static str, String) {
    let listed = || {
        payload
            .as_ref()
            .and_then(|body| body.get("ids")?.as_array()?.first().map(text_of))
            .unwrap_or_default()
    };
    let (action, id) = match (method, endpoint.as_str()) {
        (_, "grid/tag") => return ("tags", listed()),
        (_, "grid/pause") => return ("pause", listed()),
        (_, "grid/resume") => return ("resume", listed()),
        (Method::Delete, path) => {
            ("delete", id_in(path.split('?').next().unwrap_or_default(), "instances/", ""))
        }
        (Method::Patch, path) => ("update", id_in(path, "instances/", "/config")),
        (_, path) if path.ends_with("/stop") => ("stop", id_in(path, "faker/", "/stop")),
        (_, path) => ("start", id_in(path, "faker/", "/start")),
    };
    (action, id.unwrap_or_default().to_string())
}

/// One cycle; the thresholds that are not known are drawn at `draw` (0 = low end, 1 = high end).
async fn run(
    instances: Vec<Value>,
    config: &Arc<ConfigManager>,
    thresholds: &[(String, f64)],
    defaults: &Value,
    draw: f64,
) -> Actions {
    let notes = NoteTaker::new(instances);
    let backend: Arc<dyn Backend> = Arc::<NoteTaker>::clone(&notes);
    let engine = Engine::new(backend, Arc::clone(config), Arc::new(DaemonLog::new(Level::Off)));
    engine.load_configs();
    // The app that only takes notes does not give any: the engine keeps these
    engine.set_defaults(defaults.clone());
    engine.set_random_source(Box::new(move |low, high| draw.mul_add(high - low, low)));
    engine.restore_thresholds(thresholds);
    engine.process_rules().await;

    let mut actions = Actions::new();
    for call in notes.calls() {
        let (action, id) = action_of(&call);
        let list = actions.entry(action).or_default();
        if !list.contains(&id) {
            list.push(id);
        }
    }
    actions
}

/// Id of each torrent → its name.
fn names_of(instances: &[Value]) -> BTreeMap<String, String> {
    instances
        .iter()
        .map(|instance| {
            let id = instance.get("id").map_or_default(text_of);
            let name = get_path(instance, "torrent.name").and_then(Value::as_str);
            (id.clone(), name.map_or(id, str::to_string))
        })
        .collect()
}

fn summary(ids: Vec<String>, names: &BTreeMap<String, String>) -> Value {
    let count = ids.len();
    let names: Vec<String> =
        ids.into_iter().take(MAX_NAMES).map(|id| names.get(&id).cloned().unwrap_or(id)).collect();
    json!({ "count": count, "names": names })
}

/// `{ "torrents": 3, "sure": { "delete": { "count": 1, "names": [..] } }, "possible": { .. } }`.
/// `thresholds`: those of the running daemon. `defaults`: the default settings of the app.
pub async fn preview(
    instances: Vec<Value>,
    config: &ConfigManager,
    thresholds: &[(String, f64)],
    defaults: &Value,
) -> Value {
    let torrents = instances.len();
    let names = names_of(&instances);
    let config = Arc::new(config.without_dry_run());
    let low = run(instances.clone(), &config, thresholds, defaults, 0.0).await;
    let high = run(instances, &config, thresholds, defaults, 1.0).await;

    let (mut sure, mut possible) = (Map::new(), Map::new());
    for action in low.keys().chain(high.keys()) {
        let ids = |actions: &Actions| actions.get(action).cloned().unwrap_or_default();
        let (low, high) = (ids(&low), ids(&high));
        let (both, mut one): (Vec<_>, Vec<_>) =
            low.iter().cloned().partition(|id| high.contains(id));
        one.extend(high.into_iter().filter(|id| !low.contains(id)));
        for (ids, target) in [(both, &mut sure), (one, &mut possible)] {
            if !ids.is_empty() {
                target.insert((*action).to_string(), summary(ids, &names));
            }
        }
    }
    json!({ "torrents": torrents, "sure": sure, "possible": possible })
}
