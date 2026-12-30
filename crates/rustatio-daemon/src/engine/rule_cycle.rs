//! One cycle of the rules: evaluation, actions, deletion and archiving.

use super::{
    age_limit, announce_of, assignment_value, fields_of, free_name, get_path, id_of, id_text,
    info_hash_hex, is_action_valid, json, lock, name_of, quote, split_list, state_of, tags_of,
    Engine, EvalContext, Instant, Method, Path, Rule, Value,
};

impl Engine {
    pub async fn process_rules(&self) {
        self.log.log("Starting process_rules cycle", "trace");
        let Some(count) = self.fetch_instances().await else {
            self.log.log("process_rules aborted: no response from instances endpoint", "trace");
            return;
        };
        if count == 0 {
            return;
        }
        let mut stale = false;
        let mut fetched = Instant::now();

        let rules = lock(&self.rules).clone();
        self.refresh_defaults(&rules).await;
        let defaults = lock(&self.defaults).clone();
        let settings = self.config.settings();
        let Some(sample) = fields_of(&lock(&self.instances)) else {
            return;
        };

        for rule in rules.iter() {
            // The instances may have been changed by hand meanwhile: they are read again after a
            // rule that was much slower than usual, and when they get too old
            if stale || fetched.elapsed() > age_limit(*lock(&self.read_time)) {
                self.fetch_instances().await;
                stale = false;
                fetched = Instant::now();
            }
            let started = Instant::now();
            let mut acted = false;
            if !self.validate_rule_keys(rule, &sample, &defaults) {
                continue;
            }
            let count = lock(&self.instances).len();
            for index in 0..count {
                if self.stop.is_cancelled() {
                    return;
                }
                // The instance is only read under the lock (nothing is awaited there): it is
                // copied when a rule matches, not once per rule and per instance
                let (mut instance, used) = {
                    let list = lock(&self.instances);
                    let Some(current) = list.get(index) else {
                        break;
                    };
                    if current.get("_deleted").and_then(Value::as_bool).unwrap_or(false) {
                        continue;
                    }
                    if !is_action_valid(&rule.action, &state_of(current)) {
                        continue;
                    }
                    if settings.tor_keep_last && self.is_last_of_tracker(&list, current, rule) {
                        continue;
                    }

                    let mut used = Vec::new();
                    let context = EvalContext { instance: current, defaults: &defaults };
                    if !rule.expr.eval(&context, &mut lock(&self.random), &mut used) {
                        continue;
                    }
                    (current.clone(), used)
                };
                acted = true;
                self.apply_action(&mut instance, rule, &used, &defaults, &settings).await;
            }
            if lock(&self.rule_times).record(started.elapsed(), acted) {
                stale = true;
            }
        }
    }

    /// `TOR_KEEP_LAST`: a `stop` or `delete` is skipped for the last instance of its tracker.
    pub(super) fn is_last_of_tracker(&self, list: &[Value], current: &Value, rule: &Rule) -> bool {
        if !matches!(rule.action.as_str(), "stop" | "delete") {
            return false;
        }
        let announce = announce_of(current);
        let deleted = |i: &Value| i.get("_deleted").and_then(Value::as_bool).unwrap_or(false);
        let same = list.iter().filter(|i| !deleted(i) && announce_of(i) == announce).count();
        if same > 1 {
            return false;
        }
        self.log.log(
            &format!(
                "TOR_KEEP_LAST triggered: skipping action '{}' for instance {}.",
                rule.action,
                id_of(current)
            ),
            "trace",
        );
        true
    }

    pub(super) fn validate_rule_keys(&self, rule: &Rule, sample: &Value, defaults: &Value) -> bool {
        for key in &rule.default_keys {
            if get_path(defaults, key).is_none() {
                self.report_missing_key(&format!(
                    "default_config key 'default_config.{key}' not found"
                ));
                return false;
            }
        }
        for key in &rule.instance_keys {
            if !crate::rules::has_field(sample, key) {
                self.report_missing_key(&format!("Instance key '{key}' not found"));
                return false;
            }
        }
        true
    }

    pub(super) fn purge_random(&self, used: &[String]) {
        lock(&self.random).clear(used);
    }

    #[allow(clippy::too_many_lines, clippy::too_many_arguments)]
    pub(super) async fn apply_action(
        &self,
        instance: &mut Value,
        rule: &Rule,
        used: &[String],
        defaults: &Value,
        settings: &crate::config::Settings,
    ) {
        let id = id_of(instance);
        let assign = rule.assign.as_str();
        let dry = settings.dry_run;
        self.log.log(&format!("Rule applied: {}", rule.raw), "task");
        self.log.log(&format!("Torrent name : {}", name_of(instance)), "f_data");

        match rule.action.as_str() {
            "addtags" | "removetags" => {
                let adding = rule.action == "addtags";
                let wanted = split_list(assign);
                let existing = tags_of(instance);
                let changes: Vec<String> =
                    wanted.into_iter().filter(|t| existing.contains(t) != adding).collect();
                if changes.is_empty() {
                    return;
                }
                let (add, remove) = if adding { (changes, vec![]) } else { (vec![], changes) };
                if dry {
                    let verb = if adding { "add tags to" } else { "remove tags from" };
                    self.log.log(
                        &format!("Would {verb} ID='{id}' TAGS='{add:?}{remove:?}'"),
                        "f_recycle",
                    );
                } else if self.update_tags(instance, &add, &remove).await {
                    let done = if adding { "added" } else { "removed" };
                    self.log.log(&format!("Tags {done} ({assign})"), "f_success");
                    self.purge_random(used);
                } else {
                    let verb = if adding { "add" } else { "remove" };
                    self.log.log(
                        &format!("Failed to {verb} tags ({assign}) for instance {id}"),
                        "f_error",
                    );
                }
            }
            "update" => {
                let Some((left, right)) = assign.split_once('=') else {
                    self.log.log(&format!("update: invalid assign '{assign}'"), "warning");
                    return;
                };
                let Some(key) = left.trim().strip_prefix("config.") else {
                    self.log.log(&format!("update: invalid assign '{assign}'"), "warning");
                    return;
                };
                let key = key.trim().to_string();
                let value = assignment_value(right.trim().trim_end_matches(';'), defaults);

                // Only the change: the instance was read some time ago, sending all its settings
                // back would undo what was changed in the app since
                let payload = json!({ key.as_str(): value.clone() });
                if dry {
                    self.log.log(
                        &format!("Would patch config ID='{id}' PAYLOAD='{payload}'"),
                        "f_recycle",
                    );
                } else if self
                    .backend
                    .request(
                        Method::Patch,
                        &format!("instances/{}/config", id_text(&id)),
                        Some(payload),
                    )
                    .await
                    .is_some()
                {
                    if !instance.get("config").is_some_and(Value::is_object) {
                        instance["config"] = json!({});
                    }
                    instance["config"][key.as_str()] = value;
                    self.store(instance);
                    self.log.log(&format!("Patch succeeded ({assign})"), "f_success");
                    self.purge_random(used);
                } else {
                    self.log.log("Patch failed", "f_error");
                }
            }
            "start" => {
                let payload = json!({
                    "torrent": instance.get("torrent").cloned().unwrap_or_else(|| json!({})),
                    "config": {},
                });
                if dry {
                    self.log.log(&format!("Would start ID='{id}'"), "f_recycle");
                } else if self
                    .backend
                    .request(Method::Post, &format!("faker/{}/start", id_text(&id)), Some(payload))
                    .await
                    .is_some()
                {
                    Self::set_state(instance, "Running");
                    self.store(instance);
                    self.log.log("Start succeeded", "f_success");
                    self.purge_random(used);
                }
            }
            action @ ("stop" | "pause" | "resume") => {
                if dry {
                    self.log.log(&format!("Would {action} ID='{id}'"), "f_recycle");
                    return;
                }
                let done = if action == "stop" {
                    let endpoint = format!("faker/{}/stop", id_text(&id));
                    let done = self.backend.request(Method::Post, &endpoint, None).await.is_some();
                    if done {
                        Self::set_state(instance, "Stopped");
                        self.store(instance);
                    }
                    done
                } else {
                    self.grid_action(instance, action).await
                };
                if done {
                    let mut label = action.to_string();
                    label[..1].make_ascii_uppercase();
                    self.log.log(&format!("{label} succeeded"), "f_success");
                    self.purge_random(used);
                }
            }
            "delete" => self.delete(instance, assign, used, settings).await,
            _ => {}
        }
    }

    pub(super) async fn delete(
        &self,
        instance: &mut Value,
        assign: &str,
        used: &[String],
        settings: &crate::config::Settings,
    ) {
        let id = id_of(instance);
        let dry = settings.dry_run;

        if assign.contains("instance") {
            if dry {
                self.log.log(&format!("Would delete ID='{id}'"), "f_recycle");
            } else if self
                .backend
                .request(Method::Delete, &format!("instances/{}?force=true", id_text(&id)), None)
                .await
                .is_some()
            {
                instance["_deleted"] = json!(true);
                self.store(instance);
                self.log.log("Delete succeeded", "f_success");
                self.purge_random(used);
            }
        }

        let archive = assign.contains("archive");
        let watchfile = assign.contains("watchfile");
        if !(archive || watchfile) {
            return;
        }
        let hash = info_hash_hex(instance);
        if hash.is_empty() {
            return;
        }
        let files = self.backend.request(Method::Get, "watch/files", None).await;
        let files = files
            .as_ref()
            .and_then(|r| r.get("data"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        for file in
            files.iter().filter(|f| f.get("info_hash").and_then(Value::as_str) == Some(&hash))
        {
            let filename = file.get("filename").and_then(Value::as_str).unwrap_or_default();
            let path = file.get("path").and_then(Value::as_str).unwrap_or_default();

            // An empty folder turns the archive off. Otherwise the file is only deleted once its
            // copy is made: it would be lost for good
            let kept = archive
                && !settings.archive_folder.is_empty()
                && !self.archive_file(filename, path, settings);
            if watchfile && kept {
                self.log.log(&format!("File '{filename}' not archived: not deleted"), "f_error");
            } else if watchfile {
                if dry {
                    self.log
                        .log(&format!("Would delete file '{filename}' at '{path}'"), "f_recycle");
                } else if self
                    .backend
                    .request(Method::Delete, &format!("watch/files?path={}", quote(filename)), None)
                    .await
                    .is_some()
                {
                    self.log.log("Delete succeeded", "f_success");
                } else {
                    self.log.log("Failed to delete file", "f_error");
                }
            }
        }
    }

    /// Copies a torrent file to the archive folder, under another name when its own is taken.
    /// Whether the copy is made (or would be, in a dry run).
    pub(super) fn archive_file(
        &self,
        filename: &str,
        path: &str,
        settings: &crate::config::Settings,
    ) -> bool {
        let Some(base) = Path::new(filename).file_name() else {
            return false;
        };
        let folder = Path::new(&settings.archive_folder);
        let destination = free_name(folder, base);
        if settings.dry_run {
            self.log.log(
                &format!("Would archive file '{filename}' to '{}'", destination.display()),
                "f_recycle",
            );
            return true;
        }
        let copied = std::fs::create_dir_all(folder)
            .and_then(|()| std::fs::copy(path, &destination).map(|_| ()));
        match copied {
            Ok(()) => {
                self.log.log(&format!("Torrent archived {}", destination.display()), "f_saving");
                true
            }
            Err(error) => {
                // No half-written copy (full disk): the name was free, the file is ours
                let _ = std::fs::remove_file(&destination);
                self.log.log(&format!("Failed to archive {path}: {error}"), "f_error");
                false
            }
        }
    }
}
