//! Instances as the engine sees them: lookup, local copy, tags and grid actions.

use super::{
    id_of, id_text, json, lock, name_str, tags_of, Engine, HashSet, Instant, Method, Value,
};

impl Engine {
    /// The torrent of an entry of the log watcher: by id, else by name.
    pub(super) fn find(&self, key: &str) -> Option<Value> {
        let list = lock(&self.instances);
        list.iter()
            .find(|i| id_text(&id_of(i)) == key)
            .or_else(|| list.iter().find(|i| name_str(i) == key))
            .cloned()
    }

    /// The watcher used to know the torrents by their name: what it saved then goes to the id of
    /// the torrent. When several have that name, to the one that has the tags of the watcher.
    pub(super) fn adopt_names(&self) {
        let mut renamed = false;
        {
            let list = lock(&self.instances);
            let mut watcher = lock(&self.watcher);
            let ids: HashSet<String> = list.iter().map(|i| id_text(&id_of(i))).collect();
            let names: Vec<String> =
                watcher.tags.keys().filter(|key| !ids.contains(*key)).cloned().collect();
            for name in names {
                let state = &watcher.tags[&name];
                let put: Vec<&String> = state
                    .active
                    .iter()
                    .flat_map(|active| &active.tags)
                    .chain(state.tagged.iter().flat_map(|tagged| &tagged.tags))
                    .collect();
                let tagged = |i: &&Value| tags_of(i).iter().any(|tag| put.contains(&tag));
                let same = || list.iter().filter(|i| name_str(i) == name);
                if let Some(instance) = same().find(tagged).or_else(|| same().next()) {
                    watcher.rename(&name, &id_text(&id_of(instance)));
                    renamed = true;
                }
            }
        }
        if renamed {
            self.save_watcher_state();
        }
    }

    /// Puts our modified copy of an instance back with the others.
    pub(super) fn store(&self, instance: &Value) {
        let id = instance.get("id");
        if let Some(slot) = lock(&self.instances).iter_mut().find(|i| i.get("id") == id) {
            *slot = instance.clone();
        }
    }

    pub(super) fn set_state(instance: &mut Value, state: &str) {
        if let Some(stats) =
            instance.as_object_mut().map(|o| o.entry("stats").or_insert_with(|| json!({})))
        {
            if let Some(stats) = stats.as_object_mut() {
                stats.insert("state".into(), json!(state));
            }
        }
    }

    /// Adds and removes tags (through the app and on our copy). `true` when something changed.
    pub(super) async fn update_tags(
        &self,
        instance: &mut Value,
        add: &[String],
        remove: &[String],
    ) -> bool {
        let existing = tags_of(instance);
        let add: Vec<String> = add.iter().filter(|t| !existing.contains(t)).cloned().collect();
        let remove: Vec<String> = remove.iter().filter(|t| existing.contains(t)).cloned().collect();
        if add.is_empty() && remove.is_empty() {
            return false;
        }
        let payload = json!({ "ids": [id_of(instance)], "add_tags": add, "remove_tags": remove });
        if self.backend.request(Method::Post, "grid/tag", Some(payload)).await.is_none() {
            return false;
        }
        let mut tags: Vec<String> = existing.into_iter().filter(|t| !remove.contains(t)).collect();
        tags.extend(add);
        instance["tags"] = json!(tags);
        self.store(instance);
        true
    }

    pub(super) async fn grid_action(&self, instance: &mut Value, action: &str) -> bool {
        let payload = json!({ "ids": [id_of(instance)] });
        let endpoint = format!("grid/{action}");
        let Some(response) = self.backend.request(Method::Post, &endpoint, Some(payload)).await
        else {
            return false;
        };
        // The app answers "success" even when the only torrent asked for failed
        let failed = response.pointer("/data/failed").and_then(Value::as_array);
        if failed.is_some_and(|failed| !failed.is_empty()) {
            return false;
        }
        Self::set_state(instance, if action == "pause" { "Paused" } else { "Running" });
        self.store(instance);
        true
    }

    /// Reads the instances of the app. The number of instances, `None` when the app did not
    /// answer (the list we have is then kept).
    pub(super) async fn fetch_instances(&self) -> Option<usize> {
        let started = Instant::now();
        let response = self.backend.request(Method::Get, "instances", None).await?;
        let list_time = started.elapsed();
        let list = response.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
        let count = list.len();
        *lock(&self.instances) = list;
        self.adopt_names();
        *lock(&self.read_time) = list_time;
        Some(count)
    }

    /// `faker/<id>/start`, with the torrent and no change of its configuration.
    pub(super) async fn start_instance(&self, instance: &mut Value) -> bool {
        let id = id_of(instance);
        let payload = json!({
            "torrent": instance.get("torrent").cloned().unwrap_or_else(|| json!({})),
            "config": {},
        });
        let path = format!("faker/{}/start", id_text(&id));
        if self.backend.request(Method::Post, &path, Some(payload)).await.is_none() {
            return false;
        }
        Self::set_state(instance, "Running");
        self.store(instance);
        true
    }

    pub(super) async fn stop_instance(&self, instance: &mut Value) -> bool {
        let path = format!("faker/{}/stop", id_text(&id_of(instance)));
        if self.backend.request(Method::Post, &path, None).await.is_none() {
            return false;
        }
        Self::set_state(instance, "Stopped");
        self.store(instance);
        true
    }
}
