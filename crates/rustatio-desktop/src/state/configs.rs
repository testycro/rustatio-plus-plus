//! Changes of the configuration of instances (trackers included).

use super::{
    AppState, Arc, FakerConfig, FakerState, Ordering, TorrentInfo, TrackerEditError,
    TrackerEditResponse,
};

/// The initial upload ("already uploaded") is a starting point: it can be chosen until something
/// is sent. `uploaded` is what the instance has sent so far, `previous` the initial upload it had.
pub const fn nothing_sent(uploaded: u64, previous: u64) -> bool {
    uploaded == 0 || uploaded == previous
}

/// Refuses the values that no torrent can have, as the server does. Only the settings that change
/// are checked: a value saved by an older version never blocks the change of another one.
#[allow(clippy::float_cmp)] // Changed or not, whatever the difference
fn check_changes(before: &FakerConfig, after: &FakerConfig) -> Result<(), String> {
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
    /// Applies `edit` to the torrent of each instance, and to its torrent file of the watch folder
    /// with `update_files`. An instance with nothing to change is in no list of the answer.
    pub async fn edit_trackers(
        &self,
        ids: Vec<u32>,
        update_files: bool,
        edit: impl Fn(&TorrentInfo) -> Result<Option<TorrentInfo>, String> + Send,
    ) -> Result<TrackerEditResponse, String> {
        let mut result = TrackerEditResponse::default();
        let mut edited = Vec::new();
        let mut fakers = self.fakers.write().await;

        for id in ids {
            let Some(instance) = fakers.get_mut(&id) else {
                let error = format!("Instance {id} not found");
                result.failed.push(TrackerEditError { id, error });
                continue;
            };
            match edit(&instance.torrent) {
                Ok(Some(torrent)) => {
                    instance.summary = Arc::new(instance.summary.with_trackers_of(&torrent));
                    instance.torrent = Arc::new(torrent);
                    instance.faker.set_torrent(Arc::clone(&instance.torrent)).await;
                    edited.push(Arc::clone(&instance.torrent));
                    result.succeeded.push(id);
                }
                Ok(None) => {}
                Err(error) => result.failed.push(TrackerEditError { id, error }),
            }
        }
        drop(fakers);

        if !edited.is_empty() {
            self.save_state().await?;
        }
        if update_files {
            let watch = self.watch.read().await;
            if let Some(watch) = watch.as_ref() {
                for torrent in edited {
                    match watch.write_trackers(&torrent).await {
                        Ok(count) => result.files += count,
                        Err(e) => result.file_errors.push(e),
                    }
                }
            }
        }
        Ok(result)
    }

    /// Change some settings of an instance, running or not. The others are kept as they are now.
    pub async fn change_config(
        &self,
        instance_id: u32,
        changes: &serde_json::Value,
    ) -> Result<(), String> {
        let mut fakers = self.fakers.write().await;
        let instance = fakers
            .get_mut(&instance_id)
            .ok_or_else(|| format!("Instance {instance_id} not found"))?;

        let mut current = instance.config.clone();
        current.completion_percent = instance.faker.with_stats(|stats| stats.torrent_completion);
        let config = current.with_changes(changes).map_err(|e| format!("Invalid config: {e}"))?;
        check_changes(&current, &config)?;

        // As on the server: the initial upload is taken until something is sent
        let uploaded = instance.faker.with_stats(|stats| stats.uploaded);
        if changes.get("initial_uploaded").is_some()
            && nothing_sent(uploaded, instance.config.initial_uploaded)
            && uploaded != config.initial_uploaded
        {
            instance.faker.set_initial_uploaded(config.initial_uploaded).await;
            instance.cumulative_uploaded = config.initial_uploaded;
        }

        let mut faker_config = config.clone();
        faker_config.initial_uploaded = instance.cumulative_uploaded;
        faker_config.initial_downloaded = instance.cumulative_downloaded;
        // In its log context: a change of client is told there, and to the tracker
        let id = instance_id.to_string();
        let name = &instance.summary.name;
        let label = if name.is_empty() { id.clone() } else { name.clone() };
        let http_client = self.http_client().await;
        let update = instance.faker.update_config(faker_config, Some(http_client));
        rustatio_core::logger::with_instance(&id, label, update)
            .await
            .map_err(|e| format!("Failed to update faker config: {e}"))?;
        instance.config = config;
        self.config_changes.fetch_add(1, Ordering::Release);
        Ok(())
    }

    pub async fn apply_instance_config(
        &self,
        instance_id: u32,
        config: FakerConfig,
    ) -> Result<(), String> {
        let old_config = {
            let mut fakers = self.fakers.write().await;
            let instance = fakers
                .get_mut(&instance_id)
                .ok_or_else(|| format!("Instance {instance_id} not found"))?;

            let stats = instance.faker.stats_snapshot();
            if matches!(
                stats.state,
                FakerState::Running | FakerState::Starting | FakerState::Paused
            ) {
                return Err("Cannot update config while faker is running".to_string());
            }

            let old_config = instance.config.clone();
            let old_uploaded = (stats.uploaded, instance.cumulative_uploaded);
            let mut faker_config = config.clone();
            faker_config.initial_uploaded = instance.cumulative_uploaded;
            faker_config.initial_downloaded = instance.cumulative_downloaded;
            instance
                .faker
                .update_config(faker_config, Some(self.http_client().await))
                .await
                .map_err(|e| format!("Failed to update faker config: {e}"))?;
            if nothing_sent(stats.uploaded, old_config.initial_uploaded)
                && stats.uploaded != config.initial_uploaded
            {
                instance.faker.set_initial_uploaded(config.initial_uploaded).await;
                instance.cumulative_uploaded = config.initial_uploaded;
            }
            instance.config = config.clone();
            (old_config, old_uploaded)
        };
        let (old_config, (old_uploaded, old_cumulative)) = old_config;

        if let Err(err) = self.save_state().await {
            let mut fakers = self.fakers.write().await;
            if let Some(instance) = fakers.get_mut(&instance_id) {
                instance.config = old_config.clone();
                if instance.cumulative_uploaded != old_cumulative {
                    instance.faker.set_initial_uploaded(old_uploaded).await;
                    instance.cumulative_uploaded = old_cumulative;
                }
                let mut faker_config = old_config;
                faker_config.initial_uploaded = instance.cumulative_uploaded;
                faker_config.initial_downloaded = instance.cumulative_downloaded;
                instance
                    .faker
                    .update_config(faker_config, Some(self.http_client().await))
                    .await
                    .map_err(|e| {
                        format!("{err}; rollback failed while restoring previous config: {e}")
                    })?;
            }

            return Err(err);
        }

        self.refresh_peer_listener_port().await;

        Ok(())
    }
}
