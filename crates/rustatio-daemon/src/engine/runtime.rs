//! Creation of the engine, loading of its configuration and main loop.

use super::{
    app_defaults, builtin_defaults, default_config_of, default_keys_of, get_path,
    global_rust_log_level, json, lock, moved_rules, parse_rules, parse_watch_rules, Arc,
    AtomicBool, Backend, CancellationToken, ConfigManager, DaemonLog, Duration, Engine, HashSet,
    Level, Mutex, Params, Path, RandomCache, Rule, RuleProblem, RuleTimes, Value, WatcherState,
    DEFAULT_ANNOUNCE, DEFAULT_WATCH_RULES, INITIAL_INTERVAL, RETIRED_WATCHER_KEYS,
};

impl Engine {
    pub fn new(
        backend: Arc<dyn Backend>,
        config: Arc<ConfigManager>,
        log: Arc<DaemonLog>,
    ) -> Arc<Self> {
        let state_file = config.settings().check_logs_file;
        Arc::new(Self {
            backend,
            config,
            log,
            instances: Mutex::new(Vec::new()),
            watcher: Mutex::new(WatcherState::load(&state_file)),
            defaults: Mutex::new(json!({})),
            reported_keys: Mutex::new(HashSet::new()),
            rules: Mutex::new(Arc::new(Vec::new())),
            watch_rules: Mutex::new(Arc::new(Vec::new())),
            random: Mutex::new(RandomCache::default()),
            rule_times: Mutex::new(RuleTimes::default()),
            read_time: Mutex::new(Duration::ZERO),
            stop: CancellationToken::new(),
            watcher_stop: Mutex::new(CancellationToken::new()),
            watcher_task: Mutex::new(None),
            watcher_error: Mutex::new(None),
            watcher_crashed: AtomicBool::new(false),
        })
    }

    /// Replaces the generator of the random thresholds (`a: 1 - 2`), for reproducible runs.
    pub fn set_random_source(&self, source: crate::rules::RandomSource) {
        *lock(&self.random) = RandomCache::with_source(source);
    }

    /// Starts from the random thresholds of another engine.
    pub fn restore_thresholds(&self, values: &[(String, f64)]) {
        lock(&self.random).restore(values);
    }

    /// The random thresholds currently kept (key, value).
    pub fn random_thresholds(&self) -> Vec<(String, f64)> {
        lock(&self.random).snapshot()
    }

    /// Works with these default settings instead of those of the file.
    pub fn set_defaults(&self, defaults: Value) {
        *lock(&self.defaults) = defaults;
    }

    /// The first instance, as the last cycle left it.
    #[cfg(test)]
    pub(crate) fn instance_for_tests(&self) -> Value {
        lock(&self.instances)[0].clone()
    }

    pub fn stop(&self) {
        self.stop.cancel();
    }

    pub(super) fn params(&self) -> Params {
        let rust_log = std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into());
        let announce_timeout = lock(&self.watch_rules)
            .iter()
            .map(|rule| rule.announce)
            .fold(DEFAULT_ANNOUNCE, f64::max);
        Params { announce_timeout, info_capable: global_rust_log_level(&rust_log) <= Level::Info }
    }

    /// Reads the default configuration in the state file of the app: the one the daemon starts
    /// with, until the app is asked (see [`Self::refresh_defaults`]). Without one saved (a new
    /// install), the built-in settings are used, as for the instances.
    fn load_defaults(&self) {
        let path = self.config.settings().defaults_file;
        lock(&self.reported_keys).clear();
        let Ok(text) = std::fs::read_to_string(&path) else {
            *lock(&self.defaults) = builtin_defaults();
            self.log.log(
                &format!("Defaults file {} not found, built-in defaults used", path.display()),
                "warning",
            );
            return;
        };
        match serde_json::from_str::<Value>(&text) {
            Ok(data) => {
                *lock(&self.defaults) = default_config_of(data);
                self.log.log(&format!("Defaults loaded from {}", path.display()), "start");
            }
            Err(e) => {
                *lock(&self.defaults) = builtin_defaults();
                self.log.log(
                    &format!(
                        "Defaults file {} is not valid JSON, built-in defaults used (Error: {e})",
                        path.display()
                    ),
                    "error",
                );
            }
        }
    }

    /// Asks the app for its default settings, when `rules` use them: one changed in the app is
    /// applied at once. The last known ones are kept when it does not answer.
    pub(super) async fn refresh_defaults(&self, rules: &[Rule]) {
        let keys = default_keys_of(rules);
        if keys.is_empty() || !self.config.uses_app_defaults() {
            return;
        }
        let Some(current) = app_defaults(self.backend.as_ref()).await else {
            return;
        };
        let known = std::mem::replace(&mut *lock(&self.defaults), current.clone());

        let text = |value: Option<&Value>| value.map_or_else(|| "none".into(), Value::to_string);
        let changes: Vec<String> = keys
            .iter()
            .map(|key| (key, get_path(&known, key), get_path(&current, key)))
            .filter(|(_, old, new)| old != new)
            .map(|(key, old, new)| format!("{key} {} -> {}", text(old), text(new)))
            .collect();
        if !changes.is_empty() {
            lock(&self.reported_keys).clear();
            self.log.log(&format!("Defaults changed in the app: {}", changes.join(", ")), "data");
        }
    }

    /// Logs a missing key once, until the defaults change or the rules are read again.
    pub(super) fn report_missing_key(&self, message: &str) {
        if lock(&self.reported_keys).insert(message.to_string()) {
            self.log.log(message, "f_error");
        }
    }

    /// Reads the default configuration of the app and the rules file.
    pub fn load_configs(&self) {
        let settings = self.config.settings();
        self.load_defaults();

        match std::fs::read_to_string(&settings.rules_file) {
            Ok(text) => {
                let (rules, problems) = parse_rules(&text);
                for problem in problems {
                    match problem {
                        RuleProblem::Invalid(line) => {
                            self.log.log(&format!("Invalid rule skipped: {line}"), "denied");
                        }
                        RuleProblem::Syntax { line, error } => {
                            self.log.log(&format!("Rule syntax error: {line} ({error})"), "error");
                        }
                    }
                }
                *lock(&self.rules) = Arc::new(rules);
                self.log
                    .log(&format!("Rules loaded from {}", settings.rules_file.display()), "start");
            }
            Err(_) => self
                .log
                .log(&format!("Rules file {} not found", settings.rules_file.display()), "error"),
        }

        self.load_watch_rules();
    }

    /// Reads the watcher rules file; without one, the watcher keeps its original behaviour.
    pub fn load_watch_rules(&self) {
        let path = self.config.settings().watcher_rules_file;
        let text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
            self.log.log(
                &format!("Watcher rules file {} not found, default rules used", path.display()),
                "warning",
            );
            DEFAULT_WATCH_RULES.to_string()
        });
        let (rules, problems) = parse_watch_rules(&text);
        for problem in problems {
            let (line, error) = match problem {
                RuleProblem::Syntax { line, error } => (line, error),
                RuleProblem::Invalid(line) => (line, "invalid".to_string()),
            };
            self.log.log(&format!("Watcher rule skipped: {line} ({error})"), "error");
        }
        if rules.is_empty() {
            self.log.log("No watcher rule: the log watcher will not act", "warning");
        }
        for key in RETIRED_WATCHER_KEYS {
            if std::env::var_os(key).is_some() {
                self.log.log(
                    &format!("{key} is ignored: set it on each watcher rule instead"),
                    "warning",
                );
            }
        }
        self.log.log(
            &format!("{} watcher rule(s) loaded from {}", rules.len(), path.display()),
            "start",
        );
        let moved = {
            let mut current = lock(&self.watch_rules);
            // Nothing to follow at the first reading
            let moved = (!current.is_empty()).then(|| moved_rules(&current, &rules));
            *current = Arc::new(rules);
            moved
        };
        if moved.is_some_and(|moved| lock(&self.watcher).renumber(&moved)) {
            self.save_watcher_state();
        }
    }

    pub(super) fn save_watcher_state(&self) {
        let path = self.config.settings().check_logs_file;
        self.log.log(&format!("Saving logs state to {}", path.display()), "trace");
        let saved = lock(&self.watcher).save(&path);
        if let Err(e) = saved {
            self.log.log(&format!("Error: {e}"), "error");
        }
    }

    pub(super) fn should_stop(&self) -> bool {
        self.stop.is_cancelled() || lock(&self.watcher_stop).is_cancelled()
    }

    pub(super) async fn wait(&self, seconds: u64) -> bool {
        tokio::select! {
            () = self.stop.cancelled() => true,
            () = tokio::time::sleep(Duration::from_secs(seconds)) => false,
        }
    }

    pub async fn run(self: Arc<Self>) {
        self.log.log("Starting Rustatio++ daemon", "start");
        self.load_configs();

        let settings = self.config.settings();
        let mut interval = settings.refresh_interval;
        if interval == 0 {
            let defaults = lock(&self.defaults).clone();
            if defaults.as_object().is_some_and(|o| !o.is_empty()) {
                interval =
                    get_path(&defaults, "scrape_interval").and_then(Value::as_u64).unwrap_or(60);
            }
        }
        let wait_after = interval.saturating_sub(INITIAL_INTERVAL);
        self.log.log(&format!("REFRESH INTERVAL : {}s", wait_after + INITIAL_INTERVAL), "data");

        if settings.logs_watcher {
            self.start_watcher();
        }

        while !self.stop.is_cancelled() {
            if self.backend.health().await {
                break;
            }
            self.log.log(&format!("Rustatio++ not ready. Retry in {INITIAL_INTERVAL}s"), "warning");
            if self.wait(INITIAL_INTERVAL).await {
                return;
            }
        }

        loop {
            if self.wait(INITIAL_INTERVAL).await {
                break;
            }
            let settings = self.config.settings();
            if !settings.logfile.is_empty()
                && settings.logfile != "/dev/null"
                && !Path::new(&settings.logfile).exists()
            {
                self.log.set_file(&settings.logfile);
                self.log.log("Log recreated automatically", "start");
                self.load_configs();
            }

            self.process_rules().await;
            if settings.logs_watcher {
                self.check_expirations().await;
            }

            if self.wait(wait_after).await {
                break;
            }
        }
        self.log.log("Rustatio++ daemon stopped", "finish");
    }
}
