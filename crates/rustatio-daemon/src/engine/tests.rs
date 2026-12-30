use super::*;
use crate::logger::Level;

#[test]
fn a_rule_much_slower_than_the_average_is_noticed() {
    let ms = Duration::from_millis;
    let mut times = RuleTimes::default();
    // Not enough rules timed yet: no judgment
    assert!(!times.record(ms(500), false));
    for _ in 0..10 {
        times.record(ms(100), false);
    }
    assert!(!times.record(ms(100), false));
    assert!(!times.record(ms(140), false), "+40 % is normal");
    assert!(times.record(ms(400), false), "far above +50 %");
    // Tiny durations are never slow, whatever the ratio
    let mut quick = RuleTimes::default();
    for _ in 0..10 {
        quick.record(Duration::from_micros(10), false);
    }
    assert!(!quick.record(ms(15), false));
}

#[test]
fn rules_with_and_without_action_have_their_own_average() {
    let ms = Duration::from_millis;
    let mut times = RuleTimes::default();
    for _ in 0..10 {
        times.record(ms(30), false);
        times.record(ms(300), true);
    }
    // 60 ms is slow for a rule that does not act (average 30 ms), nothing for one that does
    let mut other = RuleTimes { idle: Window::default(), acting: Window::default() };
    for _ in 0..10 {
        other.record(ms(30), false);
        other.record(ms(300), true);
    }
    assert!(other.record(ms(60), false));
    assert!(!times.record(ms(60), true));
    // 320 ms is normal for a rule that acts, far too much for one that does not
    assert!(!times.record(ms(320), true));
    assert!(times.record(ms(320), false));
    assert!(times.record(ms(700), true));
}

#[test]
fn the_average_only_looks_at_the_last_hundred_rules() {
    let ms = Duration::from_millis;
    let mut times = Window::default();
    for _ in 0..Window::SIZE {
        times.record(ms(10));
    }
    // The app is slow for good: after 100 rules this is the new normal
    for _ in 0..Window::SIZE {
        times.record(ms(200));
    }
    assert_eq!(times.recent.len(), Window::SIZE);
    assert_eq!(times.average(), ms(200));
    assert!(!times.record(ms(250)));
}

#[test]
fn the_age_limit_follows_the_time_of_a_reading() {
    let ms = Duration::from_millis;
    assert_eq!(age_limit(ms(5)), Duration::from_secs(1));
    assert_eq!(age_limit(ms(60)), ms(1200));
    assert_eq!(age_limit(ms(400)), Duration::from_secs(8));
    assert_eq!(age_limit(Duration::from_secs(3)), Duration::from_secs(10));
}

#[test]
fn actions_depend_on_the_state() {
    assert!(is_action_valid("start", "Stopped"));
    assert!(!is_action_valid("start", "Running"));
    assert!(is_action_valid("stop", "Stopping"));
    assert!(is_action_valid("pause", "Running"));
    assert!(!is_action_valid("pause", "Paused"));
    assert!(is_action_valid("resume", "Paused"));
    assert!(is_action_valid("delete", "Anything"));
    assert!(!is_action_valid("explode", "Running"));
}

#[test]
fn assignments_are_typed() {
    let defaults = json!({ "upload_rate": 12.5 });
    assert_eq!(assignment_value("default_config.upload_rate", &defaults), json!(12.5));
    assert_eq!(assignment_value("default_config.missing", &defaults), Value::Null);
    assert_eq!(assignment_value("TRUE", &defaults), json!(true));
    assert_eq!(assignment_value("null", &defaults), Value::Null);
    assert_eq!(assignment_value("'a b'", &defaults), json!("a b"));
    assert_eq!(assignment_value("42", &defaults), json!(42));
    assert_eq!(assignment_value("1.5", &defaults), json!(1.5));
    assert_eq!(assignment_value("raw", &defaults), json!("raw"));
}

#[test]
fn tags_come_as_a_list_or_a_string() {
    assert_eq!(tags_of(&json!({ "tags": ["a", "b"] })), vec!["a", "b"]);
    assert_eq!(tags_of(&json!({ "tags": "a, b ,," })), vec!["a", "b"]);
    assert_eq!(tags_of(&json!({ "tags": null })), Vec::<String>::new());
}

#[test]
fn the_info_hash_is_hex() {
    let instance = json!({ "torrent": { "info_hash": [0, 15, 255] } });
    assert_eq!(info_hash_hex(&instance), "000fff");
}

#[test]
fn file_names_are_quoted() {
    assert_eq!(quote("a b/ç.torrent"), "a%20b/%C3%A7.torrent");
}

/// An app whose log stream ends after a time.
struct CutStream {
    lasts: Duration,
    opened: Mutex<Vec<tokio::time::Instant>>,
}

#[async_trait::async_trait]
impl Backend for CutStream {
    async fn health(&self) -> bool {
        true
    }

    async fn request(&self, _: Method, _: &str, _: Option<Value>) -> Option<Value> {
        None
    }

    async fn logs(&self) -> Result<crate::backend::LogLines, String> {
        lock(&self.opened).push(tokio::time::Instant::now());
        let lasts = self.lasts;
        let end = futures_util::stream::once(async move {
            tokio::time::sleep(lasts).await;
            Err("cut".to_string())
        });
        Ok(end.boxed())
    }
}

#[tokio::test(start_paused = true)]
async fn a_log_stream_that_was_cut_is_opened_again_at_once() {
    // Not when it is cut again and again: the app would be called without a pause
    for (lasts, delay) in [(30, 0), (0, 5)] {
        let lasts = Duration::from_secs(lasts);
        let app = Arc::new(CutStream { lasts, opened: Mutex::new(Vec::new()) });
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::config::DaemonPaths::in_data_dir(dir.path());
        let config = Arc::new(ConfigManager::new(&paths, &std::collections::BTreeMap::new()));
        let backend: Arc<dyn Backend> = Arc::<CutStream>::clone(&app);
        let engine = Engine::new(backend, config, Arc::new(DaemonLog::new(Level::Off)));
        engine.start_watcher();
        tokio::time::sleep(lasts * 2 + Duration::from_secs(delay + 1)).await;
        engine.stop_watcher().await;

        let opened = lock(&app.opened);
        let wait = opened[1].duration_since(opened[0]).checked_sub(lasts).unwrap();
        assert_eq!(wait.as_secs(), delay);
    }
}
