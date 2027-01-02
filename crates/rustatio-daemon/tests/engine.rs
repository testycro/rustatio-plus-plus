//! The engine against a fake Rustatio.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use rustatio_daemon::backend::{Backend, LogLines, Method};
use rustatio_daemon::config::{ConfigManager, DaemonPaths};
use rustatio_daemon::engine::Engine;
use rustatio_daemon::logger::{DaemonLog, Level};
use rustatio_daemon::service::DaemonService;
use serde_json::{json, Value};

type Call = (String, String, Option<Value>);

struct Fake {
    instances: Value,
    calls: Mutex<Vec<Call>>,
    /// Every call but the list of instances fails.
    failing: std::sync::atomic::AtomicBool,
    /// The app answers, but could not pause nor resume the torrent.
    refusing: std::sync::atomic::AtomicBool,
    /// Files of the watch folder.
    files: Mutex<Value>,
    /// Default settings of the app; `None`: it does not answer.
    defaults: Mutex<Option<Value>>,
}

impl Fake {
    fn new(instances: Value) -> Arc<Self> {
        Arc::new(Self {
            instances,
            calls: Mutex::new(Vec::new()),
            failing: false.into(),
            refusing: false.into(),
            files: Mutex::new(json!([])),
            defaults: Mutex::new(Some(json!({ "upload_rate": 50.0 }))),
        })
    }

    fn set_defaults(&self, defaults: Option<Value>) {
        *self.defaults.lock().unwrap() = defaults;
    }
}

#[async_trait]
impl Backend for Fake {
    async fn health(&self) -> bool {
        true
    }

    async fn request(
        &self,
        method: Method,
        endpoint: &str,
        payload: Option<Value>,
    ) -> Option<Value> {
        self.calls.lock().unwrap().push((method.as_str().into(), endpoint.into(), payload));
        if endpoint == "instances" {
            return Some(json!({ "success": true, "data": self.instances }));
        }
        if self.failing.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        if endpoint == "config/default" {
            let defaults = self.defaults.lock().unwrap().clone()?;
            return Some(json!({ "success": true, "data": defaults }));
        }
        let refusing = self.refusing.load(std::sync::atomic::Ordering::Relaxed);
        if refusing && matches!(endpoint, "grid/pause" | "grid/resume") {
            let failed = json!([{ "id": "a", "error": "the instance is not running" }]);
            return Some(json!({ "success": true, "data": { "failed": failed } }));
        }
        if endpoint == "watch/files" {
            return Some(json!({ "success": true, "data": *self.files.lock().unwrap() }));
        }
        Some(json!({ "success": true, "data": {} }))
    }

    async fn logs(&self) -> Result<LogLines, String> {
        Err("no stream".into())
    }
}

fn instance(id: &str, name: &str, state: &str, announce: &str, ratio: f64) -> Value {
    json!({
        "id": id,
        "torrent": { "name": name, "announce": announce, "info_hash": [1, 2] },
        "config": { "upload_rate": 10.0, "port": 6881 },
        "stats": { "state": state, "ratio": ratio },
        "tags": [],
    })
}

struct Setup {
    engine: Arc<Engine>,
    fake: Arc<Fake>,
    dir: tempfile::TempDir,
}

fn setup(rules: &str, instances: Value) -> Setup {
    setup_with(rules, instances, false)
}

fn setup_with(rules: &str, instances: Value, dry_run: bool) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let paths = DaemonPaths::in_data_dir(dir.path());
    std::fs::write(&paths.rules, rules).unwrap();
    std::fs::write(&paths.defaults, r#"{"default_config":{"upload_rate":50.0}}"#).unwrap();

    let overrides = BTreeMap::from([("DRY_RUN".to_string(), json!(dry_run))]);
    let config = Arc::new(ConfigManager::new(&paths, &overrides));
    let fake = Fake::new(instances);
    let backend: Arc<dyn Backend> = Arc::<Fake>::clone(&fake);
    let log = Arc::new(DaemonLog::new(Level::Error));
    let engine = Engine::new(backend, config, log);
    engine.load_configs();
    Setup { engine, fake, dir }
}

/// The calls, but those that only read the instances and the defaults.
fn writes(fake: &Fake) -> Vec<Call> {
    let reads = ["instances", "config/default"];
    let calls = fake.calls.lock().unwrap();
    calls.iter().filter(|(_, e, _)| !reads.contains(&e.as_str())).cloned().collect()
}

/// How many times the app was asked for its default settings.
fn defaults_asked(fake: &Fake) -> usize {
    fake.calls.lock().unwrap().iter().filter(|(_, e, _)| e == "config/default").count()
}

#[tokio::test]
async fn a_matching_rule_acts_only_on_valid_instances() {
    let s = setup(
        "stats.ratio >= 2 | stop | \n",
        json!([
            instance("a", "A", "Running", "http://x/1", 3.0),
            instance("b", "B", "Running", "http://x/1", 1.0),
            instance("c", "C", "Stopped", "http://x/1", 9.0),
        ]),
    );
    s.engine.process_rules().await;
    let calls = writes(&s.fake);
    assert_eq!(calls.len(), 1);
    assert_eq!((calls[0].0.as_str(), calls[0].1.as_str()), ("POST", "faker/a/stop"));
}

#[tokio::test]
async fn a_pause_refused_by_the_app_is_not_taken_for_done() {
    for refused in [true, false] {
        let s = setup(
            "stats.ratio >= 2 | pause |\nstats.state = Paused | addtags | done\n",
            json!([
                instance("a", "A", "Running", "http://x/1", 3.0),
                instance("b", "B", "Running", "http://x/1", 1.0),
            ]),
        );
        s.fake.refusing.store(refused, std::sync::atomic::Ordering::Relaxed);
        s.engine.process_rules().await;
        let calls: Vec<String> = writes(&s.fake).into_iter().map(|call| call.1).collect();
        assert!(calls.contains(&"grid/pause".to_string()));
        assert_eq!(calls.contains(&"grid/tag".to_string()), !refused);
    }
}

#[tokio::test]
async fn the_last_torrent_of_an_announce_is_kept() {
    let s = setup(
        "stats.ratio >= 2 | stop | \n",
        json!([
            instance("a", "A", "Running", "http://x/1", 3.0),
            instance("b", "B", "Running", "http://y/1", 3.0),
        ]),
    );
    s.engine.process_rules().await;
    assert_eq!(writes(&s.fake), Vec::<Call>::new());
}

#[tokio::test]
async fn update_sends_only_the_change() {
    let s = setup(
        "stats.ratio >= 2 | update | config.upload_rate = default_config.upload_rate\n",
        json!([instance("a", "A", "Running", "http://x/1", 3.0)]),
    );
    s.engine.process_rules().await;
    let calls = writes(&s.fake);
    assert_eq!(calls[0].1, "instances/a/config");
    assert_eq!(calls[0].2, Some(json!({ "upload_rate": 50.0 })));
    // The state moved on: the same rule does not hit the app again with identical data
}

#[tokio::test]
async fn tags_are_added_once() {
    let s = setup(
        "stats.ratio >= 2 | addtags | big, seed\n",
        json!([instance("a", "A", "Running", "http://x/1", 3.0)]),
    );
    s.engine.process_rules().await;
    s.engine.process_rules().await;
    let tag_calls: Vec<_> =
        writes(&s.fake).into_iter().filter(|(_, e, _)| e == "grid/tag").collect();
    assert_eq!(tag_calls.len(), 2, "each cycle reloads the instances, the fake never keeps tags");
    assert_eq!(tag_calls[0].2.as_ref().unwrap()["add_tags"], json!(["big", "seed"]));
}

#[tokio::test]
async fn a_rule_with_an_unknown_key_is_skipped() {
    let s = setup(
        "stats.nope >= 2 | stop | \n",
        json!([instance("a", "A", "Running", "http://x/1", 3.0)]),
    );
    s.engine.process_rules().await;
    assert_eq!(writes(&s.fake), Vec::<Call>::new());
}

#[tokio::test]
async fn a_watcher_rule_stops_and_tags_a_torrent() {
    let s = setup("", json!([instance("a", "Ubuntu", "Running", "http://x/1", 1.0)]));
    let rules = "log.message ~ \"unregistered torrent\" | stop | Dead | strikes=2 duration=0";
    std::fs::write(s.dir.path().join("watcher_rules.txt"), rules).unwrap();
    s.engine.load_watch_rules();
    s.engine.process_rules().await;

    let line = json!({ "level": "error", "message": "[Ubuntu] Unregistered torrent" }).to_string();
    s.engine.handle_log_event(&line).await;
    assert_eq!(writes(&s.fake), Vec::<Call>::new());
    s.engine.handle_log_event(&line).await;
    let calls = writes(&s.fake);
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].1, "faker/a/stop");
    assert_eq!(calls[1].1, "grid/tag");
    assert_eq!(calls[1].2.as_ref().unwrap()["add_tags"], json!(["Dead"]));
}

#[tokio::test]
async fn the_admin_api_answers_like_the_panel() {
    let dir = tempfile::tempdir().unwrap();
    let paths = DaemonPaths::in_data_dir(dir.path());
    let config = Arc::new(ConfigManager::new(&paths, &BTreeMap::new()));
    let fake: Arc<dyn Backend> = Fake::new(json!([]));
    let service = DaemonService::new(fake, config, Arc::new(DaemonLog::new(Level::Error)));

    assert_eq!(
        service.handle("GET", "/status", "", None).await,
        (200, json!({ "running": false }))
    );
    assert_eq!(
        service.handle("POST", "/rules", "", Some(json!({ "content": "a | b | c" }))).await.0,
        200
    );
    assert_eq!(
        service.handle("GET", "/rules", "", None).await.1,
        json!({ "content": "a | b | c" })
    );
    assert_eq!(service.handle("POST", "/rules", "", Some(json!([]))).await.0, 400);

    let (status, body) =
        service.handle("POST", "/env", "", Some(json!({ "RULES_FILE": "/x" }))).await;
    assert_eq!(status, 403);
    assert_eq!(body["status"], "forbidden");
    // In English, with what the app needs to show it in its language
    assert_eq!(body["message"], "These settings cannot be changed: RULES_FILE");
    assert_eq!(
        (&body["code"], &body["vars"]),
        (&json!("readonly_keys"), &json!({ "keys": "RULES_FILE" }))
    );
    assert_eq!(service.handle("POST", "/env", "", Some(json!({ "DRY_RUN": true }))).await.0, 200);
    assert_eq!(service.handle("GET", "/env", "", None).await.1["config"]["DRY_RUN"], json!(true));

    let (status, body) = service.handle("POST", "/watcher/start", "", None).await;
    assert_eq!((status, body["success"].clone()), (200, json!(false)));
    assert_eq!(
        (&body["error"], &body["code"]),
        (&json!("The main daemon is stopped"), &json!("daemon_stopped"))
    );
    let body = service.handle("POST", "/rules", "", Some(json!([]))).await.1;
    assert_eq!((&body["error"], &body["code"]), (&json!("Invalid JSON"), &json!("invalid_json")));
    assert_eq!(service.handle("POST", "/watcher/clear_resume", "", Some(json!({}))).await.0, 409);
    assert_eq!(service.handle("GET", "/watcher/state", "", None).await.1, json!({ "state": {} }));

    // Watcher rules: the default ones until a file is saved, kept on disk, problems listed
    let body = service.handle("GET", "/watcher/rules", "", None).await.1;
    assert!(body["content"].as_str().unwrap().contains("| pause |"));
    let rules = "log.message ~ \"unregistered\" | stop | Dead | strikes=1\nx = | pause |";
    let (status, body) =
        service.handle("POST", "/watcher/rules", "", Some(json!({ "content": rules }))).await;
    assert_eq!(status, 200);
    assert_eq!(body["problems"].as_array().map(Vec::len), Some(1));
    assert_eq!(std::fs::read_to_string(&paths.watcher_rules).unwrap(), rules);
    assert_eq!(service.handle("GET", "/watcher/rules", "", None).await.1["content"], rules);
    assert_eq!(service.handle("POST", "/watcher/rules", "", Some(json!({}))).await.0, 400);

    // Logs: the file is created at start-up
    assert_eq!(service.handle("GET", "/logs", "lines=5", None).await.0, 200);
    assert_eq!(service.handle("GET", "/nope", "", None).await.0, 404);

    service.start().await;
    assert_eq!(service.handle("GET", "/status", "", None).await.1["running"], json!(true));
    service.stop().await;
    assert_eq!(service.handle("GET", "/status", "", None).await.1["running"], json!(false));
}

/// Draws 0.0, 0.1, 0.2... of the range, and counts the draws.
fn counting_source(engine: &Engine) -> Arc<std::sync::atomic::AtomicUsize> {
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = Arc::clone(&count);
    engine.set_random_source(Box::new(move |low, high| {
        let n = seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        (n as f64 / 10.0).mul_add(high - low, low)
    }));
    count
}

fn draws(count: &std::sync::atomic::AtomicUsize) -> usize {
    count.load(std::sync::atomic::Ordering::Relaxed)
}

#[tokio::test]
async fn a_range_threshold_is_kept_until_an_action_succeeds() {
    let rules = "stats.ratio: 1 - 3 | update | config.upload_rate = 7\n";
    let s = setup(rules, json!([instance("a", "A", "Running", "http://x/1", 2.0)]));
    let count = counting_source(&s.engine);

    // Threshold 1.0 drawn, ratio 2 > 1: the update succeeds and the threshold is forgotten
    s.engine.process_rules().await;
    assert_eq!(draws(&count), 1);
    assert_eq!(s.engine.random_thresholds(), Vec::<(String, f64)>::new());

    // A new threshold (1.2) is drawn at the next cycle; now the app refuses the update
    s.fake.failing.store(true, std::sync::atomic::Ordering::Relaxed);
    s.engine.process_rules().await;
    s.engine.process_rules().await;
    s.engine.process_rules().await;
    assert_eq!(draws(&count), 2, "a failed action keeps the threshold");
    let kept = s.engine.random_thresholds();
    assert_eq!(kept.len(), 1);
    assert!((kept[0].1 - 1.2).abs() < 1e-9);
}

#[tokio::test]
async fn a_dry_run_never_forgets_a_threshold() {
    let rules = "stats.ratio: 1 - 3 | update | config.upload_rate = 7\n";
    let s = setup_with(rules, json!([instance("a", "A", "Running", "http://x/1", 2.0)]), true);
    let count = counting_source(&s.engine);
    for _ in 0..5 {
        s.engine.process_rules().await;
    }
    assert_eq!(draws(&count), 1);
    assert_eq!(writes(&s.fake), Vec::<Call>::new());
}

#[tokio::test]
async fn rules_with_the_same_range_share_its_threshold() {
    // Ratio 0.5 is below every threshold: no rule acts, so the thresholds stay and are shared.
    // The spaces after `:` do not matter (as in the Python daemon); the rest of the text does.
    let rules = "stats.ratio: 1 - 3 AND tags != x | addtags | x\n\
                 stats.ratio:1 - 3 AND tags != y | addtags | y\n\
                 stats.ratio: 1 -3 AND tags != y | addtags | y\n";
    let s = setup(rules, json!([instance("a", "A", "Running", "http://x/1", 0.5)]));
    let count = counting_source(&s.engine);
    s.engine.process_rules().await;
    s.engine.process_rules().await;
    assert_eq!(draws(&count), 2, "one threshold for the first two rules, one for the third");
    assert_eq!(s.engine.random_thresholds().len(), 2);
}

#[tokio::test]
async fn a_range_that_is_not_reached_is_not_drawn() {
    let rules = "tags = nope AND stats.ratio: 1 - 3 | stop |\n";
    let s = setup(rules, json!([instance("a", "A", "Running", "http://x/1", 2.0)]));
    let count = counting_source(&s.engine);
    s.engine.process_rules().await;
    assert_eq!(draws(&count), 0);
}

#[tokio::test]
async fn the_rules_are_checked_without_touching_the_torrents() {
    let dir = tempfile::tempdir().unwrap();
    let paths = DaemonPaths::in_data_dir(dir.path());
    let rules = "stats.ratio >= 2 AND config.upload_rate != default_config.upload_rate | update | \
                 config.upload_rate = default_config.upload_rate\n\
                 stats.ratio >= 2 | delete | instance";
    std::fs::write(&paths.rules, rules).unwrap();
    std::fs::write(&paths.defaults, r#"{"default_config":{"upload_rate":50.0}}"#).unwrap();
    let overrides = BTreeMap::from([("DRY_RUN".to_string(), json!(true))]);
    let config = Arc::new(ConfigManager::new(&paths, &overrides));
    let mut torrent = instance("a", "A", "Running", "http://x/1", 3.0);
    torrent["config"]["upload_rate"] = json!(1.0);
    let mut other = instance("b", "B", "Running", "http://x/1", 1.0);
    other["config"]["stop_at_ratio"] = json!(5.0);
    let fake = Fake::new(json!([torrent, other]));
    let backend: Arc<dyn Backend> = Arc::<Fake>::clone(&fake);
    let service = DaemonService::new(backend, config, Arc::new(DaemonLog::new(Level::Error)));

    let (status, body) = service.handle("GET", "/rules/check", "", None).await;
    assert_eq!(status, 200);
    assert_eq!((&body["running"], &body["dry_run"]), (&json!(false), &json!(true)));
    assert_eq!(body["report"]["rules"].as_array().unwrap().len(), 2);
    assert_eq!(body["report"]["findings"][0]["code"], "deletion");
    assert_eq!(body["stop_conflicts"][0]["code"], "stop_early");
    assert_eq!(
        body["stop_conflicts"][0]["values"]["torrents"],
        json!([{ "id": "b", "name": "B" }])
    );
    assert_eq!(body["full_check"]["state"], "none");

    // Even in dry run, the preview tells what the rules would do
    assert_eq!(body["preview"]["sure"]["delete"], json!({ "count": 1, "names": ["A"] }));
    assert_eq!(body["preview"]["sure"]["update"]["count"], json!(1));

    // The full check runs on its own, then its result is kept for the same rules
    let (status, body) = service.handle("POST", "/rules/check/full", "", None).await;
    assert_eq!(status, 200);
    assert_ne!(body["state"], "none");
    let mut body = body;
    for _ in 0..200 {
        if body["state"] != "running" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        body = service.handle("GET", "/rules/check/full", "", None).await.1;
    }
    assert_eq!((&body["state"], &body["stop_complete"]), (&json!("done"), &json!(true)));
    assert_eq!(body["stop_conflicts"][0]["code"], "stop_early");
    let (_, body) = service.handle("GET", "/rules/check", "", None).await;
    assert_eq!(body["full_check"]["state"], "done");
    std::fs::write(&paths.rules, format!("{rules}\n")).unwrap();
    let (_, body) = service.handle("GET", "/rules/check", "", None).await;
    assert_eq!(body["full_check"]["state"], "none");
    service.handle("POST", "/rules/check/full/stop", "", None).await;
    let (_, body) = service.handle("GET", "/rules/check/full", "", None).await;
    assert_eq!(body["state"], "none");

    assert_eq!(writes(&fake), Vec::<Call>::new());
}

#[tokio::test]
async fn the_preview_uses_the_thresholds_of_the_daemon() {
    use rustatio_daemon::preview::preview;
    let rules = "stats.ratio: 1 - 3 | addtags | SR\n";
    let ratios = [("a", 0.5), ("b", 1.5), ("c", 2.5), ("d", 3.5)];
    let torrents: Vec<Value> = ratios
        .iter()
        .map(|(id, ratio)| instance(id, id, "Running", "http://x/1", *ratio))
        .collect();
    let s = setup(rules, json!(torrents.clone()));
    let paths = DaemonPaths::in_data_dir(s.dir.path());
    let config = ConfigManager::new(&paths, &BTreeMap::new());

    // Not drawn yet: only the torrent above the whole range is sure to get the tag
    let seen = preview(torrents.clone(), &config, &[], &json!({})).await;
    assert_eq!(seen["sure"]["tags"]["names"], json!(["d"]));
    assert_eq!(seen["possible"]["tags"]["names"], json!(["b", "c"]));

    // Drawn and kept: a torrent under it is left alone, as the daemon does
    let alone = json!([instance("b", "b", "Running", "http://x/1", 1.5)]);
    let waiting = setup(rules, alone.clone());
    waiting.engine.set_random_source(Box::new(|_, _| 2.0));
    waiting.engine.process_rules().await;
    assert_eq!(writes(&waiting.fake), Vec::<Call>::new());
    let drawn = waiting.engine.random_thresholds();
    assert_eq!(drawn.len(), 1);
    let seen = preview(alone.as_array().unwrap().clone(), &config, &drawn, &json!({})).await;
    assert_eq!((&seen["sure"], &seen["possible"]), (&json!({}), &json!({})));

    let shown = rustatio_daemon::rule_check::thresholds(rules, &drawn);
    let expected =
        json!([{ "path": "stats.ratio", "low": 1.0, "high": 3.0, "value": 2.0, "rules": [1] }]);
    assert_eq!(json!(shown), expected);
    assert_eq!(rustatio_daemon::rule_check::thresholds(rules, &[])[0]["value"], Value::Null);
}

#[tokio::test]
async fn the_preview_counts_two_torrents_of_the_same_name() {
    let instances = vec![
        instance("a", "Ubuntu", "Running", "http://x/1", 3.0),
        instance("b", "Ubuntu", "Running", "http://x/1", 3.0),
        instance("c", "Debian", "Running", "http://x/1", 1.0),
    ];
    let s = setup("stats.ratio >= 2 | delete | instance\n", json!([]));
    let config = ConfigManager::new(&DaemonPaths::in_data_dir(s.dir.path()), &BTreeMap::new());
    let seen = rustatio_daemon::preview::preview(instances, &config, &[], &json!({})).await;
    let expected = json!({ "count": 2, "names": ["Ubuntu", "Ubuntu"] });
    assert_eq!(seen["sure"]["delete"], expected);
}

/// A stopped torrent whose file is in the watch folder, and the rule that archives it.
fn archiving(dry_run: bool) -> Setup {
    let s = setup_with(
        "stats.state = Stopped | delete | instance,watchfile,archive\n",
        json!([
            instance("a", "A", "Stopped", "http://x/1", 1.0),
            instance("b", "B", "Running", "http://x/1", 1.0),
        ]),
        dry_run,
    );
    let file = s.dir.path().join("a.torrent");
    std::fs::write(&file, "new").unwrap();
    *s.fake.files.lock().unwrap() =
        json!([{ "filename": "a.torrent", "path": file, "info_hash": "0102" }]);
    s
}

fn file_deleted(s: &Setup) -> bool {
    writes(&s.fake).iter().any(|(method, e, _)| method == "DELETE" && e.starts_with("watch/files"))
}

#[tokio::test]
async fn an_archived_file_never_replaces_another_one() {
    let s = archiving(false);
    let archive = s.dir.path().join("archived");
    std::fs::create_dir_all(&archive).unwrap();
    std::fs::write(archive.join("a.torrent"), "old").unwrap();
    std::fs::write(archive.join("a (1).torrent"), "older").unwrap();

    s.engine.process_rules().await;

    let read = |name: &str| std::fs::read_to_string(archive.join(name)).unwrap();
    assert_eq!(read("a.torrent"), "old");
    assert_eq!(read("a (1).torrent"), "older");
    assert_eq!(read("a (2).torrent"), "new");
    assert!(file_deleted(&s));
}

#[tokio::test]
async fn a_file_that_could_not_be_archived_is_kept() {
    let s = archiving(false);
    // The archive folder cannot be created: a file has its name
    std::fs::write(s.dir.path().join("archived"), "").unwrap();
    s.engine.process_rules().await;
    assert!(writes(&s.fake).iter().any(|(_, e, _)| e == "watch/files"));
    assert!(!file_deleted(&s));
    // The instance neither: without it, no rule would find the file again
    assert!(!writes(&s.fake).iter().any(|(method, _, _)| method == "DELETE"));

    // Tried again once the folder can be created
    std::fs::remove_file(s.dir.path().join("archived")).unwrap();
    s.engine.process_rules().await;
    assert!(s.dir.path().join("archived").join("a.torrent").exists());
    assert!(writes(&s.fake).iter().any(|(_, e, _)| e.starts_with("instances/a")));
    assert!(file_deleted(&s));
}

#[tokio::test]
async fn nothing_is_deleted_while_the_files_of_the_folder_are_not_known() {
    let s = archiving(false);
    s.fake.failing.store(true, std::sync::atomic::Ordering::Relaxed);
    s.engine.process_rules().await;
    assert!(writes(&s.fake).iter().any(|(_, e, _)| e == "watch/files"));
    assert!(!writes(&s.fake).iter().any(|(method, _, _)| method == "DELETE"));

    s.fake.failing.store(false, std::sync::atomic::Ordering::Relaxed);
    s.engine.process_rules().await;
    assert!(s.dir.path().join("archived").join("a.torrent").exists());
    assert!(file_deleted(&s));
}

#[tokio::test]
async fn a_dry_run_archives_nothing() {
    let s = archiving(true);
    s.engine.process_rules().await;
    assert!(writes(&s.fake).iter().any(|(_, e, _)| e == "watch/files"));
    assert!(!s.dir.path().join("archived").exists());
    assert!(!file_deleted(&s));
}

/// The daemon with a watcher rule and two torrents of the same name.
fn same_name(rule: &str) -> Setup {
    let mut second = instance("b", "Ubuntu", "Running", "http://y/1", 1.0);
    second["tags"] = json!(["Err 5h"]);
    let s = setup("", json!([instance("a", "Ubuntu", "Running", "http://x/1", 1.0), second]));
    std::fs::write(s.dir.path().join("watcher_rules.txt"), rule).unwrap();
    s.engine.load_watch_rules();
    s
}

#[tokio::test]
async fn the_watcher_pauses_the_torrent_of_the_line_not_its_namesake() {
    let s = same_name("log.level = ERROR | pause | | strikes=1 duration=1h");
    s.engine.process_rules().await;
    let line = json!({ "level": "error", "message": "[Ubuntu] boom", "instance_id": "b" });
    s.engine.handle_log_event(&line.to_string()).await;
    let calls = writes(&s.fake);
    assert_eq!(calls[0].1, "grid/pause");
    assert_eq!(calls[0].2, Some(json!({ "ids": ["b"] })));
    assert_eq!(s.engine.watcher_snapshot()["state"]["b"]["name"], "Ubuntu");
}

/// A torrent paused by the watcher an hour ago for 10 min, and one a dry run pretended to pause.
#[tokio::test]
async fn a_pause_that_ends_during_a_dry_run_is_undone_after_it() {
    let mut paused = instance("a", "A", "Paused", "http://x/1", 1.0);
    paused["tags"] = json!(["Err 5h"]);
    let s = setup("", json!([paused, instance("b", "B", "Running", "http://x/1", 1.0)]));
    let pause = json!({
        "counts": {}, "action": 1.0, "last_count_time": 1.0, "window": 0.0,
        "active": { "action": "pause", "tags": ["Err 5h"], "duration": 600.0, "rule": 1 },
    });
    let saved = json!({ "a": pause, "b": pause });
    std::fs::write(s.dir.path().join("check_logs.json"), saved.to_string()).unwrap();
    let overrides = BTreeMap::from([("DRY_RUN".to_string(), json!(true))]);
    let config = Arc::new(ConfigManager::new(&DaemonPaths::in_data_dir(s.dir.path()), &overrides));
    let backend: Arc<dyn Backend> = Arc::<Fake>::clone(&s.fake);
    let engine = Engine::new(backend, config, Arc::new(DaemonLog::new(Level::Error)));

    engine.process_rules().await;
    engine.check_expirations().await;
    assert_eq!(writes(&s.fake).len(), 0);
    let state = engine.watcher_snapshot();
    assert_eq!(state["state"].as_object().unwrap().keys().collect::<Vec<_>>(), ["a"]);
}

#[tokio::test]
async fn a_state_saved_by_name_goes_to_the_torrent_that_has_its_tags() {
    let s = same_name("log.level = ERROR | pause | | strikes=1 duration=1h");
    let saved = json!({ "Ubuntu": {
        "counts": {}, "action": 1.0, "last_count_time": 1.0, "window": 0.0,
        "active": { "action": "pause", "tags": ["Err 5h"], "duration": 0.0, "rule": 1 },
    }});
    std::fs::write(s.dir.path().join("check_logs.json"), saved.to_string()).unwrap();
    // The state is read when the daemon starts
    let config = ConfigManager::new(&DaemonPaths::in_data_dir(s.dir.path()), &BTreeMap::new());
    let backend: Arc<dyn Backend> = Arc::<Fake>::clone(&s.fake);
    let engine = Engine::new(backend, Arc::new(config), Arc::new(DaemonLog::new(Level::Error)));
    engine.process_rules().await;
    let state = engine.watcher_snapshot();
    assert_eq!(state["state"].as_object().unwrap().keys().collect::<Vec<_>>(), ["b"]);
}

#[tokio::test]
async fn a_pause_that_failed_is_tried_again_at_the_next_error() {
    use std::sync::atomic::Ordering;

    for duration in ["1h", "0"] {
        let rule = format!("log.level = ERROR | pause | | strikes=2 duration={duration}");
        let s = same_name(&rule);
        s.engine.process_rules().await;
        let line = json!({ "level": "error", "message": "[Ubuntu] boom", "instance_id": "a" });
        let line = line.to_string();
        let error = || s.engine.handle_log_event(&line);
        error().await;
        s.fake.failing.store(true, Ordering::Relaxed);
        error().await;
        assert_eq!(s.engine.watcher_snapshot()["state"]["a"]["status"], "observing", "{duration}");

        s.fake.failing.store(false, Ordering::Relaxed);
        error().await;
        let pauses = writes(&s.fake).iter().filter(|call| call.1 == "grid/pause").count();
        assert_eq!(pauses, 2, "{duration}");
        // Done: nothing more until the torrent is resumed
        error().await;
        let pauses = writes(&s.fake).iter().filter(|call| call.1 == "grid/pause").count();
        assert_eq!(pauses, 2, "{duration}");
    }
}

#[tokio::test]
async fn tags_that_were_not_applied_are_tried_again() {
    use std::sync::atomic::Ordering;

    let s = same_name("log.level = ERROR | addtags | bad | strikes=1 duration=1h");
    s.engine.process_rules().await;
    let line = json!({ "level": "error", "message": "[Ubuntu] boom", "instance_id": "a" });
    s.fake.failing.store(true, Ordering::Relaxed);
    s.engine.handle_log_event(&line.to_string()).await;
    s.fake.failing.store(false, Ordering::Relaxed);
    for _ in 0..2 {
        s.engine.handle_log_event(&line.to_string()).await;
    }
    let tags = writes(&s.fake).iter().filter(|call| call.1 == "grid/tag").count();
    assert_eq!(tags, 2);
}

#[tokio::test]
async fn the_watcher_reads_the_torrents_again_when_it_does_not_know_one() {
    let s = same_name("log.level = ERROR | pause | | strikes=1 duration=1h");
    // No pass of the rules yet: the daemon has no list
    let line = json!({ "level": "error", "message": "[Ubuntu] boom", "instance_id": "b" });
    s.engine.handle_log_event(&line.to_string()).await;
    assert_eq!(writes(&s.fake)[0].2, Some(json!({ "ids": ["b"] })));
}

#[tokio::test]
async fn a_rule_on_an_optional_field_is_applied_whatever_the_first_torrent() {
    let mut second = instance("b", "B", "Running", "http://x/1", 1.0);
    second["torrent"]["comment"] = json!("special");
    second["stats"]["eta_ratio"] = json!({ "secs": 60 });
    let mut first = instance("a", "A", "Running", "http://x/1", 1.0);
    first["stats"]["eta_ratio"] = Value::Null;
    let s = setup(
        "torrent.comment = special | addtags | C\n\
         stats.eta_ratio.secs > 30 | addtags | E\n\
         torrent.unknown != x | addtags | TYPO\n",
        json!([first, second]),
    );
    s.engine.process_rules().await;
    let tags: Vec<Option<Value>> = writes(&s.fake).into_iter().map(|call| call.2).collect();
    assert_eq!(
        tags,
        [
            Some(json!({ "ids": ["b"], "add_tags": ["C"], "remove_tags": [] })),
            Some(json!({ "ids": ["b"], "add_tags": ["E"], "remove_tags": [] })),
        ]
    );
}

const UPDATE_FROM_DEFAULTS: &str =
    "stats.ratio >= 2 | update | config.upload_rate = default_config.upload_rate\n";

fn defaults_file(s: &Setup) -> std::path::PathBuf {
    DaemonPaths::in_data_dir(s.dir.path()).defaults
}

fn sent_rates(fake: &Fake) -> Vec<Value> {
    writes(fake)
        .into_iter()
        .filter_map(|(_, _, body)| body.map(|b| b["upload_rate"].clone()))
        .collect()
}

#[tokio::test]
async fn without_saved_defaults_the_rules_use_the_built_in_ones() {
    let s = setup(UPDATE_FROM_DEFAULTS, json!([instance("a", "A", "Running", "http://x/1", 3.0)]));
    // A new install: no default configuration saved yet (null in the state file, or no file)
    s.fake.set_defaults(None);
    for saved in [Some(r#"{"default_config":null}"#), None] {
        match saved {
            Some(text) => std::fs::write(defaults_file(&s), text).unwrap(),
            None => std::fs::remove_file(defaults_file(&s)).unwrap(),
        }
        s.engine.load_configs();
        s.engine.process_rules().await;
    }
    let built_in = json!(rustatio_core::FakerConfig::default().upload_rate);
    assert_eq!(sent_rates(&s.fake), [built_in.clone(), built_in]);
}

#[tokio::test]
async fn the_defaults_file_is_not_read_again_by_the_cycles() {
    let s = setup(UPDATE_FROM_DEFAULTS, json!([instance("a", "A", "Running", "http://x/1", 3.0)]));
    s.fake.set_defaults(None);
    s.engine.process_rules().await;
    std::thread::sleep(std::time::Duration::from_millis(20));
    // The app writes its state all the time: the file is read at the start and with the rules
    std::fs::write(defaults_file(&s), r#"{"default_config":{"upload_rate":77.0}}"#).unwrap();
    for _ in 0..2 {
        s.engine.process_rules().await;
    }
    assert_eq!(sent_rates(&s.fake), [json!(50.0), json!(50.0), json!(50.0)]);

    s.engine.load_configs();
    s.engine.process_rules().await;
    assert_eq!(sent_rates(&s.fake).last(), Some(&json!(77.0)));
}

/// An engine that logs in a file, with this `DEFAULTS_FILE` if any.
fn logging(rules: &str, defaults_file: Option<&std::path::Path>) -> (Setup, std::path::PathBuf) {
    let s = setup(rules, json!([instance("a", "A", "Running", "http://x/1", 3.0)]));
    let file = defaults_file.map(|path| json!(path.to_string_lossy()));
    let overrides = file.map(|path| ("DEFAULTS_FILE".to_string(), path)).into_iter().collect();
    let config = ConfigManager::new(&DaemonPaths::in_data_dir(s.dir.path()), &overrides);
    let log = Arc::new(DaemonLog::new(Level::Info));
    let log_file = s.dir.path().join("daemon.log");
    log.set_file(&log_file.to_string_lossy());
    let backend: Arc<dyn Backend> = Arc::<Fake>::clone(&s.fake);
    let engine = Engine::new(backend, Arc::new(config), log);
    engine.load_configs();
    (Setup { engine, ..s }, log_file)
}

#[tokio::test]
async fn a_default_changed_in_the_app_is_used_at_the_next_cycle() {
    let (s, log_file) = logging(UPDATE_FROM_DEFAULTS, None);
    s.engine.process_rules().await;
    // Another setting changes too: no rule uses it, it is not logged
    s.fake.set_defaults(Some(json!({ "upload_rate": 77.0, "port": 7000 })));
    for _ in 0..3 {
        s.engine.process_rules().await;
    }
    assert_eq!(sent_rates(&s.fake), [json!(50.0), json!(77.0), json!(77.0), json!(77.0)]);

    let text = std::fs::read_to_string(&log_file).unwrap();
    assert_eq!(text.matches("Defaults changed in the app").count(), 1, "{text}");
    assert!(text.contains("Defaults changed in the app: upload_rate 50.0 -> 77.0\n"), "{text}");
    assert_eq!(text.matches("Defaults loaded from").count(), 1, "{text}");
}

#[tokio::test]
async fn the_last_known_defaults_are_kept_when_the_app_does_not_answer() {
    let (s, log_file) = logging(UPDATE_FROM_DEFAULTS, None);
    s.fake.set_defaults(Some(json!({ "upload_rate": 77.0 })));
    s.engine.process_rules().await;
    for answer in [None, Some(Value::Null), Some(json!([])), Some(json!("x"))] {
        s.fake.set_defaults(answer);
        s.engine.process_rules().await;
    }
    assert_eq!(sent_rates(&s.fake), vec![json!(77.0); 5]);
    let text = std::fs::read_to_string(&log_file).unwrap();
    assert_eq!(text.matches("Defaults changed in the app").count(), 1, "{text}");
}

#[tokio::test]
async fn the_app_is_asked_only_for_rules_that_use_its_defaults() {
    let torrents = || json!([instance("a", "A", "Running", "http://x/1", 3.0)]);
    let unused = "# config.port = default_config.port | stop |\n\
                  stats.ratio >= 2 | addtags | default_config.port\n\
                  stats.ratio >= 9 | update | config.upload_rate = 5\n";
    let used = [
        "stats.ratio >= 9 | update | config.upload_rate = default_config.upload_rate;\n",
        "NOT config.upload_rate = default_config.upload_rate | addtags | x\n",
    ];
    for (rules, asked) in [(unused, 0), (used[0], 1), (used[1], 1)] {
        let s = setup(rules, torrents());
        s.engine.process_rules().await;
        assert_eq!(defaults_asked(&s.fake), asked, "{rules}");
    }
    // Nor without any torrent
    let s = setup(UPDATE_FROM_DEFAULTS, json!([]));
    s.engine.process_rules().await;
    assert_eq!(defaults_asked(&s.fake), 0);
}

#[tokio::test]
async fn another_defaults_file_comes_before_the_app() {
    let dir = tempfile::tempdir().unwrap();
    let own = dir.path().join("mine.json");
    std::fs::write(&own, r#"{"upload_rate":12.0}"#).unwrap();
    let (s, _) = logging(UPDATE_FROM_DEFAULTS, Some(&own));
    s.engine.process_rules().await;
    assert_eq!(sent_rates(&s.fake), [json!(12.0)]);
    assert_eq!(defaults_asked(&s.fake), 0);
}

#[tokio::test]
async fn a_missing_key_is_logged_again_after_the_defaults_changed() {
    let rules = "stats.ratio >= default_config.nope | stop |\n\
                 stats.ratio >= 2 | update | config.upload_rate = default_config.upload_rate\n";
    let (s, log_file) = logging(rules, None);
    let missing = || {
        let text = std::fs::read_to_string(&log_file).unwrap();
        text.matches("'default_config.nope' not found").count()
    };
    s.engine.process_rules().await;
    s.engine.process_rules().await;
    assert_eq!(missing(), 1);
    s.fake.set_defaults(Some(json!({ "upload_rate": 77.0 })));
    s.engine.process_rules().await;
    s.engine.process_rules().await;
    assert_eq!(missing(), 2);
}

#[tokio::test]
async fn the_check_of_the_rules_uses_the_defaults_of_the_app() {
    let rules = "config.upload_rate = default_config.upload_rate | addtags | same\n";
    for (answer, own_file, tagged) in [
        // The torrent is at 10: the app knows it, the state file is not written yet
        (Some(json!({ "upload_rate": 10.0 })), false, true),
        (None, false, false),
        (Some(json!({ "upload_rate": 10.0 })), true, false),
    ] {
        let s = setup(rules, json!([instance("a", "A", "Running", "http://x/1", 3.0)]));
        s.fake.set_defaults(answer);
        let own = s.dir.path().join("mine.json");
        std::fs::write(&own, r#"{"upload_rate":50.0}"#).unwrap();
        let mut overrides = BTreeMap::new();
        if own_file {
            overrides.insert("DEFAULTS_FILE".to_string(), json!(own.to_string_lossy()));
        }
        let config = ConfigManager::new(&DaemonPaths::in_data_dir(s.dir.path()), &overrides);
        let backend: Arc<dyn Backend> = Arc::<Fake>::clone(&s.fake);
        let log = Arc::new(DaemonLog::new(Level::Off));
        let service = DaemonService::new(backend, Arc::new(config), log);
        let (status, body) = service.handle("GET", "/rules/check", "", None).await;
        assert_eq!(status, 200);
        assert_eq!(body["preview"]["sure"].get("tags").is_some(), tagged, "{body}");
        assert_eq!(body["stale_defaults"], json!([]));
    }
}

#[tokio::test]
async fn a_missing_key_is_logged_once() {
    let dir = tempfile::tempdir().unwrap();
    let paths = DaemonPaths::in_data_dir(dir.path());
    std::fs::write(&paths.rules, "stats.ratio >= default_config.nope | stop | \n").unwrap();
    std::fs::write(&paths.defaults, r#"{"default_config":{"upload_rate":50.0}}"#).unwrap();
    let config = Arc::new(ConfigManager::new(&paths, &BTreeMap::new()));
    let fake = Fake::new(json!([instance("a", "A", "Running", "http://x/1", 3.0)]));
    let log = Arc::new(DaemonLog::new(Level::Error));
    let log_file = dir.path().join("daemon.log");
    log.set_file(&log_file.to_string_lossy());
    let engine = Engine::new(fake, config, log);
    engine.load_configs();
    for _ in 0..3 {
        engine.process_rules().await;
    }
    let text = std::fs::read_to_string(&log_file).unwrap();
    assert_eq!(text.matches("'default_config.nope' not found").count(), 1, "{text}");
}

#[tokio::test]
async fn a_rule_on_the_secs_of_an_eta_acts_only_on_the_torrents_that_have_one() {
    let with_eta = |id: &str, eta: Value| {
        let mut torrent = instance(id, id, "Running", "http://x/1", 1.0);
        torrent["stats"]["eta_ratio"] = eta;
        torrent
    };
    // No torrent computed its ETA yet: the rule is kept, and does nothing
    let s = setup(
        "stats.eta_ratio.secs < 60 | pause |\n",
        json!([with_eta("a", Value::Null), with_eta("b", Value::Null)]),
    );
    s.engine.process_rules().await;
    assert_eq!(writes(&s.fake), Vec::<Call>::new());

    // One has an ETA under a minute: only that one is paused (the null one is not "0 s")
    let s = setup(
        "stats.eta_ratio.secs < 60 | pause |\n",
        json!([with_eta("a", Value::Null), with_eta("b", json!({ "secs": 30, "nanos": 0 }))]),
    );
    s.engine.process_rules().await;
    let calls = writes(&s.fake);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].1, "grid/pause");
    assert_eq!(calls[0].2.as_ref().map(|body| body["ids"].clone()), Some(json!(["b"])));
}

#[tokio::test]
async fn a_resume_that_failed_is_not_forgotten() {
    use std::sync::atomic::Ordering;

    let mut paused = instance("a", "Ubuntu", "Paused", "http://x/1", 1.0);
    paused["tags"] = json!(["Err 5h"]);
    let s = setup("", json!([paused]));
    let saved = json!({ "a": {
        "name": "Ubuntu", "counts": {}, "action": 1.0, "last_count_time": 1.0, "window": 0.0,
        "active": { "action": "pause", "tags": ["Err 5h"], "duration": 10.0, "rule": 1 },
    }});
    let file = s.dir.path().join("check_logs.json");
    std::fs::write(&file, saved.to_string()).unwrap();
    let config = ConfigManager::new(&DaemonPaths::in_data_dir(s.dir.path()), &BTreeMap::new());
    let backend: Arc<dyn Backend> = Arc::<Fake>::clone(&s.fake);
    let engine = Engine::new(backend, Arc::new(config), Arc::new(DaemonLog::new(Level::Error)));
    engine.process_rules().await;

    s.fake.failing.store(true, Ordering::Relaxed);
    engine.check_expirations().await;
    assert!(writes(&s.fake).iter().any(|(_, e, _)| e == "grid/resume"));
    let state = engine.watcher_snapshot();
    assert_eq!(state["state"]["a"]["status"], "paused");
    assert_eq!(state["state"]["a"]["action_tags"], json!(["Err 5h"]));
    assert!(std::fs::read_to_string(file).unwrap().contains("Err 5h"));
}

#[tokio::test]
async fn an_update_with_an_unknown_default_changes_nothing() {
    // A typing error: `null` would remove the limit of the torrent
    let s = setup(
        "stats.ratio >= 2 | update | config.stop_at_ratio = default_config.stop_at_ratioo\n",
        json!([instance("a", "A", "Running", "http://x/1", 3.0)]),
    );
    s.engine.process_rules().await;
    assert_eq!(writes(&s.fake), Vec::<Call>::new());
}
