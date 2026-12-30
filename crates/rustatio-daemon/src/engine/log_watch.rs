//! Log watcher: triggers on log lines, strikes, expirations and reverts.

use super::{
    format_duration, id_of, id_text, is_action_valid, lock, name_of, name_str, now, state_of,
    tags_of, Arc, CancellationToken, Duration, Engine, HashSet, Instant, LogEvent, Ordering,
    Revert, StreamExt, Trigger, Value, WatchAction, EXPIRATION_CHECK_INTERVAL, RECONNECT_DELAY,
    STREAM_SILENCE,
};

impl Engine {
    pub fn is_watcher_running(&self) -> bool {
        lock(&self.watcher_task).as_ref().is_some_and(|task| !task.is_finished())
    }

    /// `None` while it runs or when it was stopped, the error when it died.
    pub fn watcher_error(&self) -> Option<String> {
        if self.watcher_crashed.load(Ordering::Relaxed) {
            return Some(lock(&self.watcher_error).clone().unwrap_or_else(|| "crashed".into()));
        }
        None
    }

    pub fn start_watcher(self: &Arc<Self>) {
        if self.is_watcher_running() {
            return;
        }
        let token = CancellationToken::new();
        *lock(&self.watcher_stop) = token.clone();
        self.watcher_crashed.store(false, Ordering::Relaxed);

        let engine = Arc::clone(self);
        let inner = tokio::spawn({
            let engine = Arc::clone(&engine);
            async move { engine.watch_logs(token).await }
        });
        let supervisor = tokio::spawn(async move {
            if let Err(error) = inner.await {
                if error.is_panic() {
                    *lock(&engine.watcher_error) = Some(error.to_string());
                    engine.watcher_crashed.store(true, Ordering::Relaxed);
                }
            }
        });
        *lock(&self.watcher_task) = Some(supervisor);
        self.log.log("Log Watcher started", "start");
    }

    pub async fn stop_watcher(&self) {
        if !self.is_watcher_running() {
            return;
        }
        lock(&self.watcher_stop).cancel();
        let task = lock(&self.watcher_task).take();
        if let Some(task) = task {
            let _ = tokio::time::timeout(Duration::from_secs(3), task).await;
        }
        self.log.log("Log Watcher stopped", "finish");
    }

    pub(super) async fn sleep_unless_stopped(
        &self,
        token: &CancellationToken,
        delay: Duration,
    ) -> bool {
        tokio::select! {
            () = self.stop.cancelled() => true,
            () = token.cancelled() => true,
            () = tokio::time::sleep(delay) => false,
        }
    }

    pub(super) async fn watch_logs(self: Arc<Self>, token: CancellationToken) {
        self.log.log("Starting logs_watcher_thread", "trace");
        let mut next_check = Instant::now();
        while !self.should_stop() {
            let started = tokio::time::Instant::now();
            match self.backend.logs().await {
                Ok(mut stream) => loop {
                    let item = tokio::select! {
                        () = self.stop.cancelled() => return,
                        () = token.cancelled() => return,
                        item = tokio::time::timeout(STREAM_SILENCE, stream.next()) => item,
                    };
                    match item {
                        // Nothing for a minute: check the expirations and reconnect
                        Err(_) => {
                            self.check_expirations().await;
                            break;
                        }
                        Ok(None) => break,
                        Ok(Some(Ok(line))) => {
                            // Goes through every torrent: not at each of the many lines
                            if Instant::now() >= next_check {
                                self.check_expirations().await;
                                next_check = Instant::now() + EXPIRATION_CHECK_INTERVAL;
                            }
                            if let Some(data) = line.strip_prefix("data:") {
                                self.handle_log_event(data.trim()).await;
                            }
                        }
                        Ok(Some(Err(error))) => {
                            self.log.log(&format!("logs stream error: {error}"), "trace");
                            break;
                        }
                    }
                },
                Err(error) => {
                    self.log.log(
                        &format!("logs_watcher_thread exception encountered: {error}"),
                        "trace",
                    );
                }
            }
            // A stream that worked for some time is opened again at once: the lines written
            // meanwhile are lost
            if started.elapsed() < RECONNECT_DELAY
                && self.sleep_unless_stopped(&token, RECONNECT_DELAY).await
            {
                return;
            }
        }
    }

    /// One line of the log stream of the app (`{"level", "message"}`).
    pub async fn handle_log_event(&self, json_text: &str) {
        let Ok(mut event) = serde_json::from_str::<LogEvent>(json_text) else {
            return;
        };
        if !event.message.contains('[') {
            return;
        }
        let params = self.params();
        let timestamp = now();
        let rules = lock(&self.watch_rules).clone();

        // Only the torrent of the line is copied (not every torrent at each line), and outside
        // the lock of the watcher
        let Some((name, _)) = crate::watcher::extract_bracket(&event.message) else {
            return;
        };
        let torrent = {
            let list = lock(&self.instances);
            let found = event.instance_id.as_ref().map_or_else(
                || list.iter().find(|i| name_str(i) == name),
                |id| list.iter().find(|i| id_text(&id_of(i)) == *id),
            );
            found.cloned()
        };
        if event.instance_id.is_none() {
            event.instance_id = torrent.as_ref().map(|i| id_text(&id_of(i)));
        }
        let lookup = |_: &str| torrent.clone();

        let outcome = lock(&self.watcher).on_event(&event, &lookup, &rules, &params, timestamp);
        if outcome.save {
            self.save_watcher_state();
        }
        let key = event.instance_id.unwrap_or_else(|| name.clone());
        // Tags first, then the pause or stop (which has its own)
        for trigger in outcome.tagging.iter().chain(&outcome.trigger) {
            if !self.watcher_act(&key, trigger).await {
                lock(&self.watcher).action_failed(&key, &name, trigger, timestamp);
                self.save_watcher_state();
            }
        }
    }

    pub async fn check_expirations(&self) {
        let timestamp = now();
        let params = self.params();
        let outcome = {
            let instances = lock(&self.instances);
            if instances.is_empty() {
                return;
            }
            let known: HashSet<String> = instances.iter().map(|i| id_text(&id_of(i))).collect();
            drop(instances);
            lock(&self.watcher).expire(&known, &params, timestamp)
        };
        if outcome.save {
            self.save_watcher_state();
        }
        for revert in outcome.revert {
            self.log.log("Watcher action ended. Try to undo it and remove tags", "watcher");
            if let Some(left) = self.watcher_revert(&revert).await {
                let name = self.find(&left.torrent).map_or_default(|i| name_of(&i));
                lock(&self.watcher).revert_failed(left, &name, now());
                self.save_watcher_state();
            }
        }
    }

    /// Does what a watcher rule asks to the torrent `key` (see [`Self::find`]). `false` when it
    /// could not be done.
    pub(super) async fn watcher_act(&self, key: &str, trigger: &Trigger) -> bool {
        // A torrent added since the last pass of the rules is not in the list yet
        let mut found = self.find(key);
        if found.is_none() {
            self.fetch_instances().await;
            found = self.find(key);
        }
        let Some(mut instance) = found else {
            self.log.log(&format!("Watcher: torrent '{key}' not found"), "error");
            return false;
        };
        let tag = name_of(&instance);
        let state = state_of(&instance);
        let action = trigger.action.as_str();
        if !is_action_valid(action, &state) {
            self.log
                .log(&format!("Watcher {action} skipped for '{tag}' (state: {state})"), "trace");
            return false;
        }
        let settings = self.config.settings();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let lasting = if trigger.duration > 0.0 {
            format!("for {}", format_duration(trigger.duration as u64))
        } else {
            "for good".to_string()
        };
        self.log.log(
            &format!(
                "Watcher rule R{} matched (x{}). Try to {action} {lasting} and add tags",
                trigger.rule, trigger.strikes
            ),
            "watcher",
        );
        self.log.log(&format!("Torrent name : {tag}"), "f_marked");
        self.log.log(&trigger.detail, "f_data");

        let tags = trigger.tags.join(", ");
        if settings.dry_run {
            self.log.log(&format!("Would {action} '{tag}' and addtags '{tags}'"), "f_recycle");
            return true;
        }
        let done = match trigger.action {
            WatchAction::Pause => self.grid_action(&mut instance, "pause").await,
            WatchAction::Stop => self.stop_instance(&mut instance).await,
            WatchAction::AddTags => true,
        };
        if !done {
            self.log.log(&format!("Watcher {action} failed"), "f_error");
            return false;
        }
        if trigger.action != WatchAction::AddTags {
            let mut label = action.to_string();
            label[..1].make_ascii_uppercase();
            self.log.log(&format!("{label} succeeded"), "f_success");
        }
        if self.update_tags(&mut instance, &trigger.tags, &[]).await {
            self.log.log(&format!("Tags applied ({tags})"), "f_success");
        }
        // A pause or a stop is done, with or without its tags
        let applied = tags_of(&instance);
        trigger.action != WatchAction::AddTags || trigger.tags.iter().all(|t| applied.contains(t))
    }

    /// Undoes what the watcher did to a torrent: resume, start, and remove its tags. Gives what
    /// could not be done.
    pub(super) async fn watcher_revert(&self, revert: &Revert) -> Option<Revert> {
        let mut instance = self.find(&revert.torrent)?;
        let name = name_of(&instance);
        self.log.log(&format!("Torrent name : {name}"), "f_marked");
        let undo = revert.action.revert();
        let tags = revert.tags.join(", ");
        if self.config.settings().dry_run {
            self.log.log(&format!("Would {undo} '{name}' and removetags '{tags}'"), "f_recycle");
            // Its tags are there: done before the dry run, it is undone once the dry run is off
            let applied = tags_of(&instance);
            return revert.tags.iter().any(|tag| applied.contains(tag)).then(|| revert.clone());
        }

        let state = state_of(&instance);
        let undone = match revert.action {
            WatchAction::Pause if is_action_valid("resume", &state) => {
                Some(self.grid_action(&mut instance, "resume").await)
            }
            WatchAction::Stop if is_action_valid("start", &state) => {
                Some(self.start_instance(&mut instance).await)
            }
            _ => None,
        };
        match undone {
            Some(true) => {
                let mut label = undo.to_string();
                label[..1].make_ascii_uppercase();
                self.log.log(&format!("{label} succeeded"), "f_success");
            }
            Some(false) => self.log.log(&format!("{undo} failed"), "f_error"),
            None => {}
        }
        if self.update_tags(&mut instance, &[], &revert.tags).await {
            self.log.log(&format!("Tags removed ({tags})"), "f_success");
        }

        let applied = tags_of(&instance);
        let tags: Vec<String> =
            revert.tags.iter().filter(|tag| applied.contains(tag)).cloned().collect();
        // Running again: only its tags are left
        let action = if undone == Some(false) { revert.action } else { WatchAction::AddTags };
        (undone == Some(false) || !tags.is_empty()).then(|| Revert {
            torrent: revert.torrent.clone(),
            action,
            tags,
            rule: revert.rule,
        })
    }

    /// Forgets the strikes of a torrent, removes the tags of the watcher and undoes its action
    /// (resume a paused torrent, start a torrent the watcher stopped).
    pub async fn clear_strike_and_resume(&self, tag: &str) -> bool {
        let cleared = lock(&self.watcher).clear(tag);
        if let Some(state) = &cleared {
            self.save_watcher_state();
            let name = if state.name.is_empty() { tag } else { &state.name };
            self.log.log(&format!("Strikes manually cleared for tag : {name}"), "warning");
        }
        let Some(mut instance) = self.find(tag) else {
            return false;
        };
        let id = id_of(&instance);
        let (active, tagged) = cleared.map_or_default(|state| (state.active, state.tagged));

        let mut watcher_tags = active.as_ref().map_or_default(|active| active.tags.clone());
        watcher_tags.extend(tagged.into_iter().flat_map(|tagged| tagged.tags));
        let tags: Vec<String> = tags_of(&instance)
            .into_iter()
            .filter(|t| t.starts_with("Err ") || watcher_tags.contains(t))
            .collect();
        if !tags.is_empty() && self.update_tags(&mut instance, &[], &tags).await {
            self.log.log(
                &format!("Tags deleted ({}) for instance ID : {id}", tags.join(", ")),
                "f_success",
            );
        }

        let state = state_of(&instance);
        if active.is_some_and(|active| active.action == WatchAction::Stop)
            && is_action_valid("start", &state)
        {
            if self.start_instance(&mut instance).await {
                self.log.log(&format!("Start sent for instance ID : {id}"), "f_success");
                return true;
            }
            return false;
        }
        if !is_action_valid("resume", &state) {
            self.log
                .log(&format!("Resume skipped for instance ID : {id} (state: {state})"), "trace");
            return true;
        }
        if self.grid_action(&mut instance, "resume").await {
            self.log.log(&format!("Resume sent for instance ID : {id}"), "f_success");
            return true;
        }
        false
    }

    pub fn watcher_snapshot(&self) -> Value {
        lock(&self.watcher).snapshot(&self.params(), now())
    }
}
