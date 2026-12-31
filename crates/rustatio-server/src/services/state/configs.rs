//! Changes of the configuration of instances (one or several, trackers included).

use super::{AppState, Arc, FakerConfig, FakerInstance, TorrentInfo, TrackerEdit, Value};
use crate::services::events::{EventBroadcaster, InstanceConfigUpdate, InstanceEvent};
use crate::services::lifecycle::label_of;

/// Refuses the values that no torrent can have. Only the settings that change are checked: a value
/// saved by an older version never blocks the change of another one.
#[allow(clippy::float_cmp)] // Changed or not, whatever the difference
pub fn check_changes(before: &FakerConfig, after: &FakerConfig) -> Result<(), String> {
    use rustatio_core::validation::{validate_percentage, validate_port, validate_rate};
    if after.port != before.port {
        validate_port(after.port).map_err(|e| e.to_string())?;
    }
    if after.upload_rate != before.upload_rate {
        validate_rate(after.upload_rate, "upload_rate").map_err(|e| e.to_string())?;
    }
    if after.download_rate != before.download_rate {
        validate_rate(after.download_rate, "download_rate").map_err(|e| e.to_string())?;
    }
    if after.completion_percent != before.completion_percent {
        validate_percentage(after.completion_percent, "completion_percent")
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

impl AppState {
    /// Change some settings of an instance (all of them with a full configuration).
    pub async fn change_instance_config(&self, id: &str, changes: &Value) -> Result<(), String> {
        let mut instances = self.instances.write().await;
        let instance = instances.get_mut(id).ok_or("Instance not found")?;
        self.change_config(id, instance, changes).await?;
        drop(instances);

        self.save_soon();

        self.refresh_peer_listener_port().await;
        self.emit_config_updates(&[id.to_string()]).await;

        Ok(())
    }

    /// Pushes the settings of `ids` to the SSE subscribers; skipped when nobody is listening.
    pub(super) async fn emit_config_updates(&self, ids: &[String]) {
        if ids.is_empty() || self.instance_sender.receiver_count() == 0 {
            return;
        }
        let updates: Vec<_> = {
            let instances = self.instances.read().await;
            ids.iter()
                .filter_map(|id| {
                    instances.get(id).map(|instance| InstanceConfigUpdate {
                        id: id.clone(),
                        config: instance.config.clone(),
                    })
                })
                .collect()
        };
        if !updates.is_empty() {
            self.emit_instance_event(InstanceEvent::Updated { instances: updates });
        }
    }

    /// Applies `edit` to the torrent of each instance, and to its torrent file of the watch folder
    /// with `update_files`. An instance with nothing to change is in no list of the answer.
    pub async fn edit_trackers(
        &self,
        ids: &[String],
        update_files: bool,
        edit: impl Fn(&TorrentInfo) -> Result<Option<TorrentInfo>, String>,
    ) -> TrackerEdit {
        let mut result = TrackerEdit::default();
        let mut edited = Vec::new();
        let mut instances = self.instances.write().await;

        for id in ids {
            let Some(instance) = instances.get_mut(id) else {
                result.failed.push((id.clone(), format!("Instance {id} not found")));
                continue;
            };
            match edit(&instance.torrent) {
                Ok(Some(torrent)) => {
                    instance.summary = Arc::new(instance.summary.with_trackers_of(&torrent));
                    instance.torrent = Arc::new(torrent);
                    instance.faker.set_torrent(Arc::clone(&instance.torrent)).await;
                    edited.push(Arc::clone(&instance.torrent));
                    result.succeeded.push(id.clone());
                }
                Ok(None) => {}
                Err(e) => result.failed.push((id.clone(), e)),
            }
        }
        drop(instances);

        if !result.succeeded.is_empty() {
            self.save_soon();
            self.emit_instance_summaries(&result.succeeded).await;
        }
        if let (true, Some(watch)) = (update_files, self.watch.get()) {
            let watch = watch.read().await;
            for torrent in edited {
                match watch.write_trackers(&torrent).await {
                    Ok(count) => result.files += count,
                    Err(e) => result.file_errors.push(e),
                }
            }
        }
        result
    }

    /// The changes are merged into the current configuration while the instances are locked: the
    /// daemon, the Statistics page and the forms never undo each other's changes.
    pub(super) async fn change_config(
        &self,
        id: &str,
        instance: &mut FakerInstance,
        changes: &Value,
    ) -> Result<(), String> {
        let mut current = instance.config.clone();
        current.completion_percent = instance.faker.with_stats(|stats| stats.torrent_completion);
        let mut config =
            current.with_changes(changes).map_err(|e| format!("Invalid config: {e}"))?;
        check_changes(&current, &config)?;
        self.apply_forwarded_port_to_config(&mut config);

        // The initial upload is a starting point: it can be chosen until something is sent
        let uploaded = instance.faker.with_stats(|stats| stats.uploaded);
        let nothing_sent = uploaded == 0 || uploaded == instance.config.initial_uploaded;
        if changes.get("initial_uploaded").is_some()
            && nothing_sent
            && uploaded != config.initial_uploaded
        {
            instance.faker.set_initial_uploaded(config.initial_uploaded).await;
            instance.cumulative_uploaded = config.initial_uploaded;
        }

        let mut faker_config = config.clone();
        Self::apply_cumulative_totals(
            &mut faker_config,
            instance.cumulative_uploaded,
            instance.cumulative_downloaded,
        );
        // In its log context: a change of client is told there, and to the tracker
        let http_client = self.http_client().await;
        let update = instance.faker.update_config(faker_config, Some(http_client));
        rustatio_core::logger::with_instance(id, label_of(instance, id), update)
            .await
            .map_err(|e| format!("Failed to update faker config: {e}"))?;
        instance.config = config;
        Ok(())
    }

    /// Each entry holds the settings to change (see [`Self::change_instance_config`]).
    pub async fn bulk_update_configs(
        &self,
        entries: Vec<(String, Value)>,
    ) -> (Vec<String>, Vec<(String, String)>) {
        let mut succeeded = Vec::new();
        let mut failed = Vec::new();
        let mut instances = self.instances.write().await;

        for (id, changes) in entries {
            let Some(instance) = instances.get_mut(&id) else {
                failed.push((id.clone(), format!("Instance {id} not found")));
                continue;
            };
            match self.change_config(&id, instance, &changes).await {
                Ok(()) => succeeded.push(id),
                Err(e) => failed.push((id, e)),
            }
        }

        drop(instances);

        if !succeeded.is_empty() {
            if let Err(e) = self.save_state().await {
                tracing::warn!("Failed to save state after bulk config update: {}", e);
            }
        }

        self.refresh_peer_listener_port().await;
        self.emit_config_updates(&succeeded).await;

        (succeeded, failed)
    }
}
