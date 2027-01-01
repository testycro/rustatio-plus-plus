//! Saving and loading of the state file, start of the restored instances and shutdown.

use super::{
    now_timestamp, AppState, Arc, Duration, EventBroadcaster, FakerConfig, FakerInstance,
    FakerState, FakerStats, HashMap, InstanceEvent, InstanceLifecycle, Ordering, PersistedInstance,
    PersistedRuntime, PersistedState, PostStopAction, RatioFaker, RatioFakerHandle, SAVE_DELAY,
    SHUTDOWN_STOP_TIMEOUT,
};

impl AppState {
    pub async fn load_saved_state(&self) -> Result<usize, String> {
        let saved = self.persistence.load().await;

        if let Some(config) = saved.default_config.clone() {
            *self.default_config.write().await = Some(config);
            tracing::info!("Restored default config from saved state");
        }

        if let Some(preset) = saved.default_preset.clone() {
            *self.default_preset.write().await = Some(preset);
        }

        // Client definitions live in the state file next to default_config. When
        // absent (first start / older state.json), the built-in ones are used and
        // get written out on the next save so they can be edited (add/remove clients).
        if let Some(definitions) = saved.clients.clone() {
            let accepted = rustatio_core::set_client_definitions(definitions);
            tracing::info!("Restored {accepted} client definition(s) from saved state");
        }

        if let Some(settings) = saved.watch_settings.clone() {
            *self.watch_settings.write().await = Some(settings);
            tracing::info!("Restored watch settings from saved state");
        }

        *self.peer_sharing.write().await = saved.peer_sharing;

        if let Some(settings) = saved.proxy_settings.clone() {
            let proxy = settings.is_configured().then_some(&settings);
            match rustatio_core::proxy::build_client(proxy) {
                Ok(client) => {
                    rustatio_core::proxy::set_in_use(&settings);
                    *self.http_client.write().await = client;
                    *self.proxy_settings.write().await = Some(settings);
                    tracing::info!("Restored proxy settings from saved state");
                }
                Err(err) => {
                    // Kept and shown as they are, to be corrected: the traffic that must go
                    // through the proxy never leaves without it
                    tracing::error!(
                        "The saved proxy cannot be used, no tracker is contacted until its \
                         settings are corrected or it is turned off: {err}"
                    );
                    rustatio_core::proxy::set_in_use(&settings);
                    *self.http_client.write().await = rustatio_core::proxy::blocked_client()
                        .expect("a client with a constant proxy");
                    *self.proxy_settings.write().await = Some(settings);
                }
            }
        }

        if !saved.custom_presets.is_empty() {
            *self.custom_presets.write().await = saved.custom_presets.clone();
            tracing::info!(
                "Restored {} custom preset(s) from saved state",
                saved.custom_presets.len()
            );
        }

        let mut restored_count = 0;
        let mut auto_start_ids = Vec::new();

        // First pass: insert all instances so they appear immediately in the UI
        for (id, persisted) in &saved.instances {
            tracing::info!(
                "Restoring instance {} ({}) - state: {:?}",
                id,
                persisted.torrent.name,
                persisted.state
            );

            let mut config = persisted.config.clone();
            self.apply_forwarded_port_to_config(&mut config);
            let mut faker_config = config.clone();
            let runtime = persisted.runtime.as_ref();
            // Ended while its last announce was on its way, before it was deleted: it runs again,
            // and is deleted at once by its limit
            let to_delete = matches!(persisted.state, FakerState::Stopping)
                && persisted.config.post_stop_action == PostStopAction::DeleteInstance
                && runtime.is_some_and(|rt| rt.stop_condition_met);
            let saved_state = if to_delete { FakerState::Running } else { persisted.state };
            faker_config.initial_uploaded =
                runtime.map_or(persisted.cumulative_uploaded, |rt| rt.uploaded);
            faker_config.initial_downloaded =
                runtime.map_or(persisted.cumulative_downloaded, |rt| rt.downloaded);
            faker_config.initial_elapsed_secs =
                runtime.map_or(persisted.config.initial_elapsed_secs, |rt| rt.elapsed_secs);
            faker_config.initial_seeding_secs =
                runtime.map_or(persisted.config.initial_seeding_secs, |rt| rt.seeding_secs);
            // The random target already drawn (and shown), not a new one at each start
            if faker_config.randomize_ratio && faker_config.stop_at_ratio.is_some() {
                faker_config.effective_stop_at_ratio = runtime
                    .and_then(|rt| rt.effective_stop_at_ratio)
                    .or(faker_config.effective_stop_at_ratio);
            }

            let summary = Arc::new(persisted.torrent.clone());
            let torrent = Arc::new(persisted.torrent.to_info());

            match RatioFaker::new(
                Arc::clone(&torrent),
                faker_config,
                Some(self.http_client().await),
            ) {
                Ok(faker) => {
                    // Without the values of its last run (saved by an older version), the
                    // faker goes on from its saved totals, times and completion: the config of
                    // the instance alone holds none of them
                    let restored_stats = runtime.map_or_else(
                        || {
                            let mut stats = faker.stats_snapshot();
                            stats.state = saved_state;
                            stats
                        },
                        |value| {
                            let mut stats = Self::stats_from_runtime(
                                value,
                                saved_state,
                                persisted.config.post_stop_action,
                            );
                            stats.stop_condition_met &= !to_delete;
                            stats
                        },
                    );

                    let instance = FakerInstance {
                        faker: Arc::new(RatioFakerHandle::new(faker)),
                        torrent,
                        summary,
                        config,
                        torrent_info_hash: persisted.torrent.info_hash,
                        cumulative_uploaded: persisted.cumulative_uploaded,
                        cumulative_downloaded: persisted.cumulative_downloaded,
                        created_at: persisted.created_at,
                        source: persisted.source,
                        tags: persisted.tags.clone(),
                    };

                    instance.faker.restore_snapshot(restored_stats).await;

                    self.instances.write().await.insert(id.clone(), instance);

                    self.emit_instance_event(InstanceEvent::Created {
                        id: id.clone(),
                        torrent_name: persisted.torrent.name.clone(),
                        info_hash: hex::encode(persisted.torrent.info_hash),
                        auto_started: false,
                    });

                    if matches!(saved_state, FakerState::Starting | FakerState::Running) {
                        auto_start_ids.push(id.clone());
                    }

                    restored_count += 1;
                }
                Err(e) => {
                    tracing::error!("Failed to restore instance {}: {}", id, e);
                }
            }
        }

        if restored_count > 0 {
            tracing::info!("Restored {} instances from saved state", restored_count);
        }

        // Second pass: auto-start instances that were previously running, in the background.
        // Each start announces to its tracker and a tracker that is down makes it wait for the
        // request timeout: done here, one after the other, it kept the server from listening
        // (no UI, no logs) for as long as (torrents in error x timeout). They are shown as
        // starting meanwhile, and the requests to one tracker are paced by the tracker gate.
        if !auto_start_ids.is_empty() {
            tracing::info!(
                "Auto-starting {} instance(s) in the background...",
                auto_start_ids.len()
            );
            self.mark_pending_starts(&auto_start_ids).await;
            let state = self.clone();
            tokio::spawn(async move { state.auto_start_instances(auto_start_ids).await });
        }

        Ok(restored_count)
    }

    /// Restored running instances waiting for their announce: shown as starting, skipped by the
    /// scheduler and by the watch folder auto-start until then.
    pub(super) async fn mark_pending_starts(&self, ids: &[String]) {
        let fakers: Vec<_> = {
            let instances = self.instances.read().await;
            ids.iter()
                .filter_map(|id| instances.get(id))
                .map(|instance| Arc::clone(&instance.faker))
                .collect()
        };
        for faker in fakers {
            faker.mark_pending_start().await;
        }
        self.emit_instance_summaries(ids).await;
    }

    pub(super) async fn auto_start_instances(&self, ids: Vec<String>) {
        let count = ids.len();
        let starts = ids.into_iter().map(|id| async move {
            // Stopped or paused by the user while waiting: leave it alone
            let wanted = self.instances.read().await.get(&id).is_some_and(|instance| {
                matches!(instance.faker.state(), FakerState::Starting | FakerState::Running)
            });
            if !wanted {
                return;
            }
            if let Err(e) = self.start_instance(&id).await {
                tracing::warn!("Failed to auto-start instance {}: {}", id, e);
            }
        });
        futures::future::join_all(starts).await;
        tracing::info!("Auto-start of {} restored instance(s) finished", count);
    }

    /// Saves within [`SAVE_DELAY`], together with every change made meanwhile. For the actions
    /// that often come in number (start, stop, pause, watch folder, and the tags, settings and
    /// deletions of the daemon, sent one by one): the state file holds all the instances, so one
    /// write per instance would be very expensive.
    pub fn save_soon(&self) {
        if self.save_scheduled.swap(true, Ordering::AcqRel) {
            return;
        }
        let state = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(SAVE_DELAY).await;
            // Before the save: a change made while it runs asks for another one
            state.save_scheduled.store(false, Ordering::Release);
            if let Err(e) = state.save_state().await {
                tracing::warn!("Failed to save state: {}", e);
            }
        });
    }

    pub async fn save_state(&self) -> Result<(), String> {
        let _guard = self.save_lock.lock().await;
        // Checked under the lock: the final save may have been asked while waiting for it
        if self.final_state_saved.load(Ordering::Acquire) {
            return Ok(());
        }
        self.write_state(&HashMap::new()).await
    }

    /// Last save of the shutdown. The instances were stopped (stop announce) just before:
    /// each one is saved with the state it had before the shutdown, so that the next start
    /// puts it back as it was (running, paused, stopped...). Values (uploaded, seed time...)
    /// are the current ones.
    pub async fn save_final_state(
        &self,
        states_before_shutdown: &HashMap<String, FakerState>,
    ) -> Result<(), String> {
        self.final_state_saved.store(true, Ordering::Release);
        let _guard = self.save_lock.lock().await;
        self.write_state(states_before_shutdown).await
    }

    pub(super) async fn write_state(
        &self,
        state_overrides: &HashMap<String, FakerState>,
    ) -> Result<(), String> {
        let instances = self.instances.read().await;

        let default_config = self.default_config.read().await.clone();
        let default_preset = self.default_preset.read().await.clone();
        let watch_settings = self.watch_settings.read().await.clone();
        let proxy_settings = self.proxy_settings.read().await.clone();
        let peer_sharing = self.peer_sharing().await;
        let custom_presets = self.custom_presets.read().await.clone();

        let mut persisted = PersistedState {
            instances: HashMap::new(),
            default_config,
            clients: Some(rustatio_core::client_definitions()),
            default_preset,
            watch_settings,
            proxy_settings,
            peer_sharing,
            custom_presets,
            version: rustatio_core::SEEDING_SAVE_VERSION,
        };

        let updated_at = now_timestamp();
        for (id, instance) in instances.iter() {
            let mut config = instance.config.clone();
            let persisted_instance = instance.faker.with_stats(|stats| {
                config.completion_percent = stats.torrent_completion;
                PersistedInstance {
                    id: id.clone(),
                    torrent: (*instance.summary).clone(),
                    config,
                    cumulative_uploaded: stats.uploaded,
                    cumulative_downloaded: stats.downloaded,
                    state: state_overrides.get(id).copied().unwrap_or(stats.state),
                    created_at: instance.created_at,
                    updated_at,
                    source: instance.source,
                    tags: instance.tags.clone(),
                    runtime: Some(Self::runtime_from_stats(stats)),
                }
            });
            persisted.instances.insert(id.clone(), persisted_instance);
        }
        // The file write must not block the instances (scheduler, API) while it runs
        drop(instances);

        self.persistence.save(&persisted).await
    }

    /// Sends the stop announce of the active instances and returns the state each of them had
    /// before (see [`Self::save_final_state`]).
    pub async fn shutdown_all(&self) -> HashMap<String, FakerState> {
        tracing::info!("Stopping all running faker instances...");

        let active: Vec<_> = {
            let instances = self.instances.read().await;
            instances
                .iter()
                .map(|(id, instance)| {
                    (id.clone(), Arc::clone(&instance.faker), instance.faker.state())
                })
                .filter(|(_, _, state)| {
                    matches!(state, FakerState::Starting | FakerState::Running | FakerState::Paused)
                })
                .collect()
        };

        // All at once (paced per tracker): one after the other, a tracker that is down made the
        // shutdown last (instances x timeout), past the grace period of `docker stop`, which then
        // killed the server before the final save.
        let stops = active.iter().map(|(id, faker, _)| async move {
            if let Err(e) = faker.stop().await {
                tracing::warn!("Failed to stop instance {}: {}", id, e);
            }
        });
        if tokio::time::timeout(SHUTDOWN_STOP_TIMEOUT, futures::future::join_all(stops))
            .await
            .is_err()
        {
            tracing::warn!(
                "Some trackers did not answer the stop announce in time, saving the state anyway"
            );
        } else {
            tracing::info!("All faker instances stopped");
        }
        self.refresh_peer_listener_port().await;

        active.into_iter().map(|(id, _, state)| (id, state)).collect()
    }

    pub(super) fn runtime_from_stats(stats: &FakerStats) -> PersistedRuntime {
        PersistedRuntime {
            uploaded: stats.uploaded,
            downloaded: stats.downloaded,
            ratio: stats.ratio,
            left: stats.left,
            torrent_completion: stats.torrent_completion,
            seeders: stats.seeders,
            leechers: stats.leechers,
            seeders_known: stats.seeders_known,
            leechers_known: stats.leechers_known,
            session_uploaded: stats.session_uploaded,
            session_downloaded: stats.session_downloaded,
            session_ratio: stats.session_ratio,
            session_secs: stats.session_time.as_secs(),
            elapsed_secs: stats.elapsed_time.as_secs(),
            seeding_secs: stats.seeding_time.as_secs(),
            current_upload_rate: stats.current_upload_rate,
            current_download_rate: stats.current_download_rate,
            average_upload_rate: stats.average_upload_rate,
            average_download_rate: stats.average_download_rate,
            upload_progress: stats.upload_progress,
            download_progress: stats.download_progress,
            ratio_progress: stats.ratio_progress,
            seed_time_progress: stats.seed_time_progress,
            effective_stop_at_ratio: stats.effective_stop_at_ratio,
            eta_ratio_secs: stats.eta_ratio.map(|value| value.as_secs()),
            eta_uploaded_secs: stats.eta_uploaded.map(|value| value.as_secs()),
            eta_seed_time_secs: stats.eta_seed_time.map(|value| value.as_secs()),
            eta_download_completion_secs: stats
                .eta_download_completion
                .map(|value| value.as_secs()),
            stop_condition_met: stats.stop_condition_met,
            is_idling: stats.is_idling,
            idling_reason: stats.idling_reason.clone(),
            tracker_error: stats.tracker_error.clone(),
            completion_due: stats.completion_due,
            announce_count: stats.announce_count,
        }
    }

    pub(super) fn stats_from_runtime(
        runtime: &PersistedRuntime,
        state: FakerState,
        post_stop_action: rustatio_core::PostStopAction,
    ) -> FakerStats {
        FakerStats {
            uploaded: runtime.uploaded,
            downloaded: runtime.downloaded,
            ratio: runtime.ratio,
            left: runtime.left,
            torrent_completion: runtime.torrent_completion,
            seeders: runtime.seeders,
            leechers: runtime.leechers,
            seeders_known: runtime.seeders_known,
            leechers_known: runtime.leechers_known,
            state,
            is_idling: runtime.is_idling,
            idling_reason: runtime.idling_reason.clone(),
            tracker_error: runtime.tracker_error.clone(),
            tracker_retry_attempt: 0,
            tracker_retry_at_ms: None,
            extra_trackers: Vec::new(),
            completion_due: runtime.completion_due,
            session_uploaded: runtime.session_uploaded,
            session_downloaded: runtime.session_downloaded,
            session_ratio: runtime.session_ratio,
            session_time: Duration::from_secs(runtime.session_secs),
            elapsed_time: Duration::from_secs(runtime.elapsed_secs),
            seeding_time: Duration::from_secs(runtime.seeding_secs),
            current_upload_rate: runtime.current_upload_rate,
            current_download_rate: runtime.current_download_rate,
            average_upload_rate: runtime.average_upload_rate,
            average_download_rate: runtime.average_download_rate,
            upload_progress: runtime.upload_progress,
            download_progress: runtime.download_progress,
            ratio_progress: runtime.ratio_progress,
            seed_time_progress: runtime.seed_time_progress,
            effective_stop_at_ratio: runtime.effective_stop_at_ratio,
            eta_ratio: runtime.eta_ratio_secs.map(Duration::from_secs),
            eta_uploaded: runtime.eta_uploaded_secs.map(Duration::from_secs),
            eta_seed_time: runtime.eta_seed_time_secs.map(Duration::from_secs),
            eta_download_completion: runtime.eta_download_completion_secs.map(Duration::from_secs),
            upload_rate_history: Vec::new(),
            download_rate_history: Vec::new(),
            ratio_history: Vec::new(),
            history_timestamps: Vec::new(),
            last_announce: None,
            next_announce: None,
            announce_count: runtime.announce_count,
            stop_condition_met: runtime.stop_condition_met,
            post_stop_action,
        }
    }

    pub(super) const fn apply_cumulative_totals(
        config: &mut FakerConfig,
        uploaded: u64,
        downloaded: u64,
    ) {
        config.initial_uploaded = uploaded;
        config.initial_downloaded = downloaded;
    }
}
