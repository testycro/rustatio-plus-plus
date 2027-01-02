//! The daemon as the apps run it: start/stop, and the admin API used by the Daemon view.
//!
//! [`DaemonService::handle`] is independent of the transport: the server mounts it behind
//! `/api/daemon-admin/api/*`, and the desktop app calls it directly from a Tauri command.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

use crate::backend::{Backend, Method};
use crate::config::ConfigManager;
use crate::engine::Engine;
use crate::logger::{DaemonLog, Level};
use crate::rule_check::{self, stop_check};

/// The texts of the admin API are in English; each one has a code, that the app translates
/// (see the daemon locales of the UI: `error_<code>`).
const STOPPED: (&str, &str) = ("daemon_stopped", "The main daemon is stopped");
const INVALID_JSON: (&str, &str) = ("invalid_json", "Invalid JSON");
const LOG_NOT_FOUND: (&str, &str) = ("log_not_found", "Log file not found");

#[derive(Default)]
struct Running {
    engine: Option<Arc<Engine>>,
    task: Option<JoinHandle<()>>,
}

impl Running {
    fn is_running(&self) -> bool {
        self.task.as_ref().is_some_and(|task| !task.is_finished())
    }
}

/// Longest full check of the stop conditions.
const FULL_CHECK_TIME: Duration = Duration::from_mins(30);

/// A full check of the stop conditions, running or finished.
struct FullCheck {
    progress: Arc<stop_check::Progress>,
    /// The rules, settings and torrents it looks at: its result is dropped when they change.
    subject: u64,
    started: Instant,
    /// Result and duration.
    result: Arc<OnceLock<(Value, u64)>>,
    thread: std::thread::JoinHandle<()>,
}

impl FullCheck {
    fn is_running(&self) -> bool {
        !self.thread.is_finished()
    }

    fn status(&self) -> Value {
        if let Some((result, seconds)) = self.result.get() {
            return json!({
                "state": "done",
                "seconds": seconds,
                "stop_conflicts": result["findings"],
                "stop_complete": result["complete"],
            });
        }
        if !self.is_running() {
            return json!({ "state": "failed" });
        }
        let (done, total) = self.progress.steps();
        let seconds = self.started.elapsed().as_secs();
        json!({ "state": "running", "done": done, "total": total, "seconds": seconds })
    }
}

/// What the rules are checked against.
struct Subject {
    rules: String,
    watch_rules: String,
    defaults: Value,
    instances: Vec<Value>,
    keep_last: bool,
}

impl Subject {
    /// The same as long as the rules, the settings and the list of torrents do not change. What
    /// torrents go through (ratio, peers...) changes all the time and is left out.
    fn print(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        let torrents: std::collections::BTreeSet<String> = self
            .instances
            .iter()
            .map(|one| {
                let config: Vec<&Value> =
                    stop_check::stop_settings().map(|key| &one["config"][key]).collect();
                json!([one["id"], one["torrent"]["announce"], config]).to_string()
            })
            .collect();
        (&self.rules, self.defaults.to_string(), self.keep_last, torrents).hash(&mut hasher);
        hasher.finish()
    }
}

pub struct DaemonService {
    backend: Arc<dyn Backend>,
    config: Arc<ConfigManager>,
    log: Arc<DaemonLog>,
    running: Mutex<Running>,
    full_check: std::sync::Mutex<Option<FullCheck>>,
}

/// HTTP status and JSON body of an admin call.
pub type Reply = (u16, Value);

fn ok() -> Reply {
    (200, json!({ "success": true }))
}

fn failure(status: u16, error: &str) -> Reply {
    (status, json!({ "success": false, "error": error }))
}

/// A failure the app shows in its language.
fn coded_failure(status: u16, (code, error): (&str, &str)) -> Reply {
    (status, json!({ "success": false, "error": error, "code": code }))
}

impl DaemonService {
    pub fn new(
        backend: Arc<dyn Backend>,
        config: Arc<ConfigManager>,
        log: Arc<DaemonLog>,
    ) -> Arc<Self> {
        let service = Arc::new(Self {
            backend,
            config,
            log,
            running: Mutex::new(Running::default()),
            full_check: std::sync::Mutex::new(None),
        });
        service.apply_logging();
        service
    }

    pub const fn config(&self) -> &Arc<ConfigManager> {
        &self.config
    }

    /// Log level and file from the current settings.
    fn apply_logging(&self) {
        let settings = self.config.settings();
        self.log.set_level(Level::parse(&settings.rust_daemon_log).unwrap_or(Level::Info));
        self.log.set_file(&settings.logfile);
    }

    pub async fn is_running(&self) -> bool {
        self.running.lock().await.is_running()
    }

    pub async fn start(&self) {
        let mut running = self.running.lock().await;
        if running.is_running() {
            return;
        }
        self.apply_logging();
        let engine =
            Engine::new(Arc::clone(&self.backend), Arc::clone(&self.config), Arc::clone(&self.log));
        running.task = Some(tokio::spawn(Arc::clone(&engine).run()));
        running.engine = Some(engine);
    }

    async fn stop_locked(running: &mut Running) {
        if let Some(engine) = &running.engine {
            engine.stop();
        }
        if let Some(task) = running.task.take() {
            let _ = tokio::time::timeout(Duration::from_secs(5), task).await;
        }
    }

    pub async fn stop(&self) {
        Self::stop_locked(&mut *self.running.lock().await).await;
    }

    pub async fn restart(&self) {
        {
            let mut running = self.running.lock().await;
            Self::stop_locked(&mut running).await;
        }
        self.start().await;
    }

    async fn engine(&self) -> Option<Arc<Engine>> {
        self.running.lock().await.engine.clone()
    }

    /// One call of the admin API. `path` is relative to the API root (`/status`...).
    pub async fn handle(
        &self,
        method: &str,
        path: &str,
        query: &str,
        body: Option<Value>,
    ) -> Reply {
        let path = path.trim_matches('/');
        let method = method.to_ascii_uppercase();
        let get = method == "GET";
        let post = method == "POST";

        match path {
            "status" if get => {
                if self.is_running().await {
                    (200, json!({ "running": true, "pid": std::process::id() }))
                } else {
                    (200, json!({ "running": false }))
                }
            }
            "rules" if get => self.read_rules(),
            "rules" if post => self.write_rules(body).await,
            "rules/check" if get => self.check_rules().await,
            "rules/check/full" if get => (200, self.full_check_status(None)),
            "rules/check/full" if post => self.start_full_check().await,
            "rules/check/full/stop" if post => {
                self.stop_full_check();
                ok()
            }
            "logs" if get => self.read_logs(query),
            "logs/clear" if post => self.clear_logs(),
            "logs/archive" if post => self.archive_logs(),
            "watcher/status" if get => self.watcher_status().await,
            "watcher/state" if get => self.watcher_state().await,
            "watcher/clear_resume" if post => self.clear_resume(body).await,
            "watcher/rules" if get => {
                Self::read_watch_rules(&self.config.settings().watcher_rules_file)
            }
            "watcher/rules" if post => self.write_watch_rules(body).await,
            "env" if get => (200, self.config.to_json()),
            "env" if post => self.update_env(body),
            "env/reset" if post => {
                let saved = self.config.reset();
                self.apply_logging();
                if let Err(e) = saved {
                    return failure(500, &e);
                }
                (
                    200,
                    json!({
                        "status": "success",
                        "message": "Settings reset to their original values",
                        "code": "env_reset",
                    }),
                )
            }
            _ => match (path.strip_prefix("daemon/"), path.strip_prefix("watcher/")) {
                (Some(action), _) if post => self.daemon_action(action).await,
                (_, Some(action)) if post => self.watcher_action(action).await,
                _ => (404, json!({ "error": "Not found" })),
            },
        }
    }

    async fn daemon_action(&self, action: &str) -> Reply {
        match action {
            "start" => self.start().await,
            "stop" => self.stop().await,
            "restart" => self.restart().await,
            _ => return coded_failure(200, ("invalid_action", "Invalid action or state")),
        }
        ok()
    }

    async fn watcher_action(&self, action: &str) -> Reply {
        let engine = {
            let running = self.running.lock().await;
            if !running.is_running() {
                return coded_failure(200, STOPPED);
            }
            running.engine.clone()
        };
        let Some(engine) = engine else {
            return coded_failure(200, STOPPED);
        };
        match action {
            "start" => engine.start_watcher(),
            "stop" => engine.stop_watcher().await,
            "restart" => {
                engine.stop_watcher().await;
                tokio::time::sleep(Duration::from_secs(3)).await;
                engine.start_watcher();
            }
            _ => return (404, json!({ "error": "Not found" })),
        }
        ok()
    }

    async fn watcher_status(&self) -> Reply {
        let Some(engine) = self.engine().await else {
            return (200, json!({ "running": false, "status": "stopped" }));
        };
        if engine.is_watcher_running() {
            (200, json!({ "running": true, "status": "ok", "pid": std::process::id() }))
        } else if let Some(error) = engine.watcher_error() {
            (200, json!({ "running": false, "status": "crashed", "error": error }))
        } else {
            (200, json!({ "running": false, "status": "stopped" }))
        }
    }

    async fn watcher_state(&self) -> Reply {
        self.engine().await.map_or_else(
            || (200, json!({ "state": {} })),
            |engine| (200, engine.watcher_snapshot()),
        )
    }

    async fn clear_resume(&self, body: Option<Value>) -> Reply {
        let tag = body
            .as_ref()
            .and_then(|b| b.get("tag"))
            .and_then(Value::as_str)
            .filter(|tag| !tag.is_empty())
            .map(str::to_string);
        let Some(engine) = self.engine().await else {
            return coded_failure(409, STOPPED);
        };
        match tag {
            Some(tag) => (200, json!({ "success": engine.clear_strike_and_resume(&tag).await })),
            None => coded_failure(400, ("missing_tag", "Missing tag")),
        }
    }

    fn read_rules(&self) -> Reply {
        let path = self.config.settings().rules_file;
        let content = std::fs::read_to_string(path).unwrap_or_default();
        (200, json!({ "content": content }))
    }

    /// The saved rules, and the torrents they act on.
    async fn subject(&self) -> Subject {
        let settings = self.config.settings();
        let rules = std::fs::read_to_string(&settings.rules_file).unwrap_or_default();
        let watch_rules = std::fs::read_to_string(&settings.watcher_rules_file)
            .unwrap_or_else(|_| crate::watch_rules::DEFAULT_WATCH_RULES.to_string());
        let defaults =
            crate::engine::defaults_for(&rules, self.backend.as_ref(), &self.config).await;
        let instances = self
            .backend
            .request(Method::Get, "instances", None)
            .await
            .and_then(|answer| answer.get("data").and_then(Value::as_array).cloned())
            .unwrap_or_default();
        Subject { rules, watch_rules, defaults, instances, keep_last: settings.tor_keep_last }
    }

    fn full_check(&self) -> std::sync::MutexGuard<'_, Option<FullCheck>> {
        self.full_check.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `subject`: a check made on something else is not told.
    fn full_check_status(&self, subject: Option<u64>) -> Value {
        self.full_check()
            .as_ref()
            .filter(|check| subject.is_none_or(|subject| subject == check.subject))
            .map_or_else(|| json!({ "state": "none" }), FullCheck::status)
    }

    fn stop_full_check(&self) {
        let check = self.full_check().take();
        if let Some(check) = check {
            check.progress.stop();
        }
    }

    /// Starts the full check of the stop conditions, unless the same one already runs.
    async fn start_full_check(&self) -> Reply {
        let subject = self.subject().await;
        let print = subject.print();
        {
            let mut current = self.full_check();
            let same = |check: &FullCheck| check.subject == print && check.is_running();
            if !current.as_ref().is_some_and(same) {
                if let Some(old) = current.take() {
                    old.progress.stop();
                }
                let progress = Arc::new(stop_check::Progress::new(FULL_CHECK_TIME));
                let result = Arc::new(OnceLock::new());
                let started = Instant::now();
                let (to_follow, to_fill) = (Arc::clone(&progress), Arc::clone(&result));
                // Not a task: the app would wait for its end before closing
                let thread =
                    std::thread::Builder::new().name("rules-full-check".into()).spawn(move || {
                        let checked = stop_check::check_fully(
                            &subject.rules,
                            &subject.defaults,
                            &subject.instances,
                            subject.keep_last,
                            &to_follow,
                        );
                        let found =
                            json!({ "findings": checked.findings, "complete": checked.complete });
                        let _ = to_fill.set((found, started.elapsed().as_secs()));
                    });
                let Ok(thread) = thread else {
                    return failure(500, "The check of the rules failed");
                };
                *current = Some(FullCheck { progress, subject: print, started, result, thread });
            }
        }
        (200, self.full_check_status(None))
    }

    /// Conflicts and inconsistencies of the saved rules (see [`crate::rule_check`]), and what
    /// they would do to the torrents now. Nothing is changed.
    async fn check_rules(&self) -> Reply {
        let subject = self.subject().await;
        let full_check = self.full_check_status(Some(subject.print()));
        let Subject { rules, watch_rules, defaults, instances, keep_last } = subject;

        let mut drawn = Vec::new();
        let running = self.is_running().await;
        if let Some(engine) = self.engine().await.filter(|_| running) {
            drawn = engine.random_thresholds();
        }

        let thresholds = rule_check::thresholds(&rules, &drawn);
        let sample = crate::engine::fields_of(&instances);
        let settings_used = defaults.clone();
        let dry_run = self.config.settings().dry_run;
        let torrents = instances.clone();
        let study = tokio::task::spawn_blocking(move || {
            let report = rule_check::check(&rule_check::Input {
                rules: &rules,
                watch_rules: &watch_rules,
                defaults: &defaults,
                sample: sample.as_ref(),
            });
            (report, stop_check::check(&rules, &defaults, &torrents, keep_last))
        });
        let Ok((report, stops)) = study.await else {
            return failure(500, "The check of the rules failed");
        };
        let preview =
            crate::preview::preview(instances, &self.config, &drawn, &settings_used).await;
        (
            200,
            json!({
                "report": report,
                // Rules that replace the stop conditions of the torrents
                "stop_conflicts": stops.findings,
                "stop_complete": stops.complete,
                // The longer one asked by the user, when it is still about the same things
                "full_check": full_check,
                "preview": preview,
                "thresholds": thresholds,
                "running": running,
                "dry_run": dry_run,
                // The daemon follows the defaults of the app: never late. The interface of another
                // version still reads this list
                "stale_defaults": [],
            }),
        )
    }

    async fn write_rules(&self, body: Option<Value>) -> Reply {
        let content =
            body.as_ref().and_then(Value::as_object).and_then(|map| match map.get("content") {
                None => Some(""),
                Some(Value::String(text)) => Some(text.as_str()),
                Some(_) => None,
            });
        let Some(content) = content else {
            return coded_failure(400, INVALID_JSON);
        };

        let path = self.config.settings().rules_file;
        if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, content) {
            return failure(500, &e.to_string());
        }
        if let Some(engine) = self.engine().await {
            engine.load_configs();
        }
        ok()
    }

    /// The watcher rules file (the default rules when there is none yet) and its problems.
    fn read_watch_rules(path: &std::path::Path) -> Reply {
        let content = std::fs::read_to_string(path)
            .unwrap_or_else(|_| crate::watch_rules::DEFAULT_WATCH_RULES.to_string());
        let problems = watch_rule_problems(&content);
        (200, json!({ "content": content, "problems": problems }))
    }

    async fn write_watch_rules(&self, body: Option<Value>) -> Reply {
        let content = body.as_ref().and_then(|b| b.get("content")).and_then(Value::as_str);
        let Some(content) = content else {
            return coded_failure(400, INVALID_JSON);
        };
        let path = self.config.settings().watcher_rules_file;
        if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, content) {
            return failure(500, &e.to_string());
        }
        if let Some(engine) = self.engine().await {
            engine.load_watch_rules();
        }
        (200, json!({ "success": true, "problems": watch_rule_problems(content) }))
    }

    fn read_logs(&self, query: &str) -> Reply {
        let limit = query
            .split('&')
            .find_map(|pair| pair.strip_prefix("lines="))
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(100)
            .clamp(1, 10_000);
        let limit = usize::try_from(limit).unwrap_or(100);

        let Some(text) = self.log.file().and_then(|path| std::fs::read_to_string(path).ok()) else {
            let (code, text) = LOG_NOT_FOUND;
            return (200, json!({ "content": format!("{text}."), "code": code }));
        };
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        (200, json!({ "content": lines[lines.len().saturating_sub(limit)..].concat() }))
    }

    fn clear_logs(&self) -> Reply {
        if let Some(path) = self.log.file().filter(|path| path.exists()) {
            let _ = std::fs::write(path, "");
        }
        ok()
    }

    fn archive_logs(&self) -> Reply {
        let Some(path) = self.log.file().filter(|path| path.exists()) else {
            return coded_failure(404, LOG_NOT_FOUND);
        };
        let timestamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
        let stem = path.file_stem().map_or_default(|s| s.to_string_lossy().into_owned());
        let extension = path.extension().map_or_default(|e| format!(".{}", e.to_string_lossy()));
        let name = format!("{stem}_{timestamp}{extension}");
        let destination = path.with_file_name(&name);

        let result = std::fs::copy(&path, destination)
            .and_then(|_| std::fs::write(&path, format!("--- Logs archived on {timestamp} ---\n")));
        match result {
            Ok(()) => (200, json!({ "success": true, "filename": name })),
            Err(e) => failure(500, &e.to_string()),
        }
    }

    fn update_env(&self, body: Option<Value>) -> Reply {
        let Some(Value::Object(data)) = body else {
            let (code, message) = INVALID_JSON;
            return (400, json!({ "status": "error", "message": message, "code": code }));
        };
        let data: Map<String, Value> = data;
        match self.config.update(&data) {
            Ok(()) => {
                self.apply_logging();
                (
                    200,
                    json!({
                        "status": "success",
                        "message": "Settings changed",
                        "code": "env_updated",
                    }),
                )
            }
            Err(error) => (
                if error.code == "not_saved" { 500 } else { 403 },
                json!({
                    "status": if error.code == "not_saved" { "error" } else { "forbidden" },
                    "message": error.message,
                    "code": error.code,
                    "vars": error.vars,
                }),
            ),
        }
    }
}

/// The lines of a watcher rules file that will be skipped, with the reason.
fn watch_rule_problems(content: &str) -> Vec<Value> {
    crate::watch_rules::parse_watch_rules(content)
        .1
        .into_iter()
        .map(|problem| match problem {
            crate::rules::RuleProblem::Syntax { line, error } => {
                json!({ "line": line, "error": error })
            }
            crate::rules::RuleProblem::Invalid(line) => json!({ "line": line, "error": "invalid" }),
        })
        .collect()
}
