//! Changes of the configuration of instances (trackers included).

use super::{
    AppState, Arc, FakerConfig, FakerState, Ordering, TorrentInfo, TrackerEditError,
    TrackerEditResponse,
};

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

        let mut faker_config = config.clone();
        faker_config.initial_uploaded = instance.cumulative_uploaded;
        faker_config.initial_downloaded = instance.cumulative_downloaded;
        instance
            .faker
            .update_config(faker_config, Some(self.http_client().await))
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
            instance
                .faker
                .update_config(config.clone(), Some(self.http_client().await))
                .await
                .map_err(|e| format!("Failed to update faker config: {e}"))?;
            instance.config = config.clone();
            old_config
        };

        if let Err(err) = self.save_state().await {
            let mut fakers = self.fakers.write().await;
            if let Some(instance) = fakers.get_mut(&instance_id) {
                instance.config = old_config.clone();
                instance
                    .faker
                    .update_config(old_config, Some(self.http_client().await))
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
