//! Saving of the state file and stop of all the instances at exit.

use super::{
    persistence, AppState, Arc, DefaultHasher, Duration, FakerState, Hash, HashMap, Hasher,
    Ordering, PersistedInstance, PersistedState,
};

impl AppState {
    pub async fn build_persisted_state(&self) -> PersistedState {
        let fakers = self.fakers.read().await;
        let next_id = *self.next_instance_id.read().await;
        let now = persistence::now_timestamp();

        let mut instances = HashMap::new();
        for (id, instance) in fakers.iter() {
            let stats = instance.faker.stats_snapshot();
            let mut config = instance.config.clone();
            config.completion_percent = stats.torrent_completion;
            config.initial_elapsed_secs = stats.elapsed_time.as_secs();
            config.initial_seeding_secs = stats.seeding_time.as_secs();
            // The random target already drawn, not a new one at each start
            if config.randomize_ratio && config.stop_at_ratio.is_some() {
                config.effective_stop_at_ratio = stats.effective_stop_at_ratio;
            }
            instances.insert(
                *id,
                PersistedInstance {
                    id: *id,
                    torrent: (*instance.summary).clone(),
                    config,
                    cumulative_uploaded: stats.uploaded,
                    cumulative_downloaded: stats.downloaded,
                    state: stats.state,
                    created_at: instance.created_at,
                    updated_at: now,
                    tags: instance.tags.clone(),
                    from_watch_folder: matches!(
                        instance.source,
                        rustatio_watch::InstanceSource::WatchFolder
                    ),
                    tracker_error: stats.tracker_error,
                    completion_due: stats.completion_due,
                    stop_condition_met: stats.stop_condition_met,
                },
            );
        }

        let default_config = self.default_config.read().await.clone();
        let default_preset_settings = self.default_preset_settings.read().await.clone();
        let watch_settings = self.watch_settings.read().await.clone();
        let proxy_settings = self.proxy_settings.read().await.clone();
        let peer_sharing = self.peer_sharing().await;
        let daemon_settings = self.daemon_settings.read().await.clone();

        PersistedState {
            instances,
            next_instance_id: next_id,
            default_config,
            default_preset_settings,
            clients: Some(rustatio_core::client_definitions()),
            watch_settings,
            proxy_settings,
            peer_sharing,
            daemon_settings,
            version: rustatio_core::SEEDING_SAVE_VERSION,
        }
    }

    pub fn build_persisted_state_blocking(&self) -> PersistedState {
        let fakers = self.fakers.blocking_read();
        let next_id = *self.next_instance_id.blocking_read();
        let now = persistence::now_timestamp();

        let mut instances = HashMap::new();
        for (id, instance) in fakers.iter() {
            let stats = instance.faker.stats_snapshot();
            let mut config = instance.config.clone();
            config.completion_percent = stats.torrent_completion;
            config.initial_elapsed_secs = stats.elapsed_time.as_secs();
            config.initial_seeding_secs = stats.seeding_time.as_secs();
            // The random target already drawn, not a new one at each start
            if config.randomize_ratio && config.stop_at_ratio.is_some() {
                config.effective_stop_at_ratio = stats.effective_stop_at_ratio;
            }
            instances.insert(
                *id,
                PersistedInstance {
                    id: *id,
                    torrent: (*instance.summary).clone(),
                    config,
                    cumulative_uploaded: stats.uploaded,
                    cumulative_downloaded: stats.downloaded,
                    state: stats.state,
                    created_at: instance.created_at,
                    updated_at: now,
                    tags: instance.tags.clone(),
                    from_watch_folder: matches!(
                        instance.source,
                        rustatio_watch::InstanceSource::WatchFolder
                    ),
                    tracker_error: stats.tracker_error,
                    completion_due: stats.completion_due,
                    stop_condition_met: stats.stop_condition_met,
                },
            );
        }

        let default_config = self.default_config.blocking_read().clone();
        let default_preset_settings = self.default_preset_settings.blocking_read().clone();
        let watch_settings = self.watch_settings.blocking_read().clone();
        let proxy_settings = self.proxy_settings.blocking_read().clone();
        let peer_sharing = *self.peer_sharing.blocking_read();
        let daemon_settings = self.daemon_settings.blocking_read().clone();

        PersistedState {
            instances,
            next_instance_id: next_id,
            default_config,
            default_preset_settings,
            clients: Some(rustatio_core::client_definitions()),
            watch_settings,
            proxy_settings,
            peer_sharing,
            daemon_settings,
            version: rustatio_core::SEEDING_SAVE_VERSION,
        }
    }

    pub async fn save_state(&self) -> Result<(), String> {
        let _guard = self.save_lock.lock().await;
        if self.final_state_saved.load(Ordering::Acquire) {
            return Ok(());
        }
        let persisted = self.build_persisted_state().await;
        persistence::save_state(&persisted)
    }

    /// A number that changes when an instance is added or removed, or when its state, its tags or
    /// its settings change. The totals do not count.
    pub async fn change_marker(&self) -> u64 {
        // Added up: the order of the map does not matter
        let changes = self.config_changes.load(Ordering::Acquire);
        self.fakers.read().await.iter().fold(changes, |sum: u64, (id, instance)| {
            let mut hasher = DefaultHasher::new();
            id.hash(&mut hasher);
            std::mem::discriminant(&instance.faker.state()).hash(&mut hasher);
            instance.tags.hash(&mut hasher);
            sum.wrapping_add(hasher.finish())
        })
    }

    /// The save of the exit: the later ones are ignored.
    pub fn save_final_state_blocking(&self) -> Result<(), String> {
        self.final_state_saved.store(true, Ordering::Release);
        let _guard = self.save_lock.blocking_lock();
        persistence::save_state(&self.build_persisted_state_blocking())
    }

    /// Counts the time and transfers of the running torrents since their last update (see
    /// [`rustatio_core::RatioFaker::settle`]), before the final save.
    pub async fn settle_all(&self) {
        let fakers: Vec<_> =
            self.fakers.read().await.values().map(|instance| Arc::clone(&instance.faker)).collect();
        for faker in fakers {
            faker.settle().await;
        }
    }

    /// Tells the trackers that the active torrents stop, as a client does when it is closed.
    /// All at once (paced per tracker), for at most `limit`.
    pub async fn stop_all(&self, limit: Duration) {
        let mut stops = tokio::task::JoinSet::new();
        for instance in self.fakers.read().await.values() {
            let faker = Arc::clone(&instance.faker);
            if matches!(
                faker.state(),
                FakerState::Starting | FakerState::Running | FakerState::Paused
            ) {
                stops.spawn(async move { faker.stop().await });
            }
        }
        let count = stops.len();
        let all = async { while stops.join_next().await.is_some() {} };
        if tokio::time::timeout(limit, all).await.is_err() {
            log::warn!("Some trackers did not answer the stop announce in time");
        } else {
            log::info!("{count} active instance(s) stopped");
        }
    }
}
