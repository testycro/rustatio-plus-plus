//! Instances: creation, import, lookup, tags, summaries and deletion.

use super::{
    broadcast, build_summary, guard, now_timestamp, AppState, Arc, AtomicBool, AtomicU16,
    EventBroadcaster, ExistingInstanceState, FakerConfig, FakerInstance, FakerState, FakerStats,
    HashMap, InstanceBuildContext, InstanceEvent, InstanceInfo, InstanceSource, InstanceSummary,
    Path, PeerListenerStatus, Persistence, PostStopAction, RatioFaker, RatioFakerHandle, RwLock,
    TorrentInfo, TorrentSummary,
};

impl AppState {
    pub fn new(data_dir: &str) -> Self {
        let (log_sender, _) = broadcast::channel(256);
        let (instance_sender, _) = broadcast::channel(1024);
        Self {
            instances: Arc::new(RwLock::new(HashMap::new())),
            log_sender,
            instance_sender,
            persistence: Arc::new(Persistence::new(data_dir)),
            default_config: Arc::new(RwLock::new(None)),
            default_preset: Arc::new(RwLock::new(None)),
            watch_settings: Arc::new(RwLock::new(None)),
            custom_presets: Arc::new(RwLock::new(Vec::new())),
            http_client: Arc::new(RwLock::new(
                rustatio_core::proxy::build_client(None).unwrap_or_default(),
            )),
            proxy_settings: Arc::new(RwLock::new(None)),
            peer_sharing: Arc::default(),
            forwarded_port: Arc::new(AtomicU16::new(0)),
            server_vpn_port_sync: std::env::var("VPN_PORT_SYNC").is_ok_and(|v| {
                matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
            }),
            peer_listener: Arc::new(RwLock::new(None)),
            peer_listener_status: Arc::new(RwLock::new(PeerListenerStatus::default())),
            final_state_saved: Arc::new(AtomicBool::new(false)),
            save_lock: Arc::default(),
            save_scheduled: Arc::default(),
            watch: Arc::default(),
        }
    }

    pub fn attach_watch(&self, watch: Arc<RwLock<crate::services::watch::WatchService>>) {
        let _ = self.watch.set(watch);
    }

    /// After an update: deletes the instance that has just reached its limit, when that is what
    /// must be done then. Its torrent file of the watch folder is archived, then deleted, when the
    /// instance asks for it. Returns whether it was deleted.
    pub async fn delete_if_over(&self, id: &str, faker: &RatioFakerHandle) -> bool {
        let over = faker.with_stats(|stats| {
            stats.state == FakerState::Stopped
                && stats.stop_condition_met
                && stats.post_stop_action == PostStopAction::DeleteInstance
        });
        if !over {
            return false;
        }
        let found = self.instances.read().await.get(id).map(|instance| {
            let config = &instance.config;
            let archive =
                config.archive_on_delete.then(|| config.archive_dir.clone().unwrap_or_default());
            let delete_file = config.delete_torrent_file;
            (instance.summary.name.clone(), instance.summary.info_hash, archive, delete_file)
        });
        let Some((name, info_hash, archive, delete_file)) = found else {
            return false;
        };

        // Archive first: when it fails the instance and its file are kept, so nothing is lost
        if let Some(dir) = &archive {
            if let Err(e) = self.archive_finished(&info_hash, dir.trim(), delete_file).await {
                tracing::warn!(
                    "Limit reached by '{name}', but its torrent file could not be archived \
                     (instance and file kept): {e}"
                );
                return false;
            }
        }
        if let Err(e) = self.delete_instance(id, true).await {
            tracing::warn!("Failed to delete finished instance '{name}': {e}");
            return false;
        }
        tracing::info!("Limit reached: instance '{name}' deleted");
        if let Some(watch) = self.watch.get() {
            let watch = watch.read().await;
            if delete_file {
                // Nothing is left here once moved to the archive
                if let Err(e) = watch.remove_files_by_info_hash(&info_hash, None).await {
                    tracing::warn!("Torrent file of '{name}' still in the watch folder: {e}");
                }
            } else {
                // The folder forgets it with its instance, as with a single delete
                watch.remove_info_hash(&info_hash).await;
            }
        }
        true
    }

    pub(super) async fn archive_finished(
        &self,
        info_hash: &[u8; 20],
        dir: &str,
        delete_file: bool,
    ) -> Result<(), String> {
        let Some(watch) = self.watch.get() else {
            return Ok(());
        };
        let watch = watch.read().await;
        if !watch.has_file(info_hash).await {
            return Ok(());
        }
        if dir.is_empty() {
            return Err("no archive folder is chosen".to_string());
        }
        let dir = Path::new(dir);
        guard::check_allowed_target_dir(dir, &guard::allowed_roots())?;
        if !delete_file {
            return watch.copy_to_archive(info_hash, dir).await;
        }
        watch.remove_files_by_info_hash(info_hash, Some(dir)).await.map(|_| ())
    }

    #[allow(clippy::unused_self)]
    pub fn next_instance_id(&self) -> String {
        nanoid::nanoid!(10)
    }

    pub async fn instance_exists(&self, id: &str) -> bool {
        self.instances.read().await.contains_key(id)
    }

    pub async fn create_instance(
        &self,
        id: &str,
        torrent: TorrentInfo,
        config: FakerConfig,
    ) -> Result<(), String> {
        let mut config = config;
        self.apply_forwarded_port_to_config(&mut config);
        let context = InstanceBuildContext::new(id, torrent, config, InstanceSource::Manual);
        self.create_instance_internal(context).await
    }

    pub async fn create_idle_instance(&self, id: &str, torrent: TorrentInfo) -> Result<(), String> {
        let config = self.get_effective_default_config().await;
        let context = InstanceBuildContext::new(id, torrent, config, InstanceSource::Manual);
        let torrent = Arc::clone(&context.torrent);
        self.create_instance_internal(context).await?;

        self.emit_instance_event(InstanceEvent::Created {
            id: id.to_string(),
            torrent_name: torrent.name.clone(),
            info_hash: hex::encode(torrent.info_hash),
            auto_started: false,
        });

        Ok(())
    }

    pub async fn create_instance_with_event(
        &self,
        id: &str,
        torrent: TorrentInfo,
        config: FakerConfig,
        auto_started: bool,
    ) -> Result<(), String> {
        let mut config = config;
        self.apply_forwarded_port_to_config(&mut config);
        let context = InstanceBuildContext::new(id, torrent, config, InstanceSource::WatchFolder);
        let torrent = Arc::clone(&context.torrent);
        self.add_instance(context, Vec::new()).await?;
        self.save_soon();

        self.emit_instance_event(InstanceEvent::Created {
            id: id.to_string(),
            torrent_name: torrent.name.clone(),
            info_hash: hex::encode(torrent.info_hash),
            auto_started,
        });

        Ok(())
    }

    pub(super) async fn create_instance_internal(
        &self,
        context: InstanceBuildContext,
    ) -> Result<(), String> {
        self.add_instance(context, Vec::new()).await?;

        if let Err(e) = self.save_state().await {
            tracing::warn!("Failed to save state after creating instance: {}", e);
        }

        Ok(())
    }

    /// Build an instance and keep it in memory, without saving. An empty `tags` leaves the tags
    /// of the instance it replaces, if any.
    pub(super) async fn add_instance(
        &self,
        context: InstanceBuildContext,
        tags: Vec<String>,
    ) -> Result<(), String> {
        let label = context.summary.name.clone();
        let id = context.id.clone();
        rustatio_core::logger::with_instance(&id, label, async move {
            if let Some(existing_id) =
                self.duplicate_instance_id(&context.id, &context.torrent.info_hash).await
            {
                return Err(format!(
                    "Duplicate torrent skipped: already imported as instance {existing_id}"
                ));
            }

            let id = context.id.clone();
            let existing = self.collect_existing_instance_state(&context).await;
            let faker_config = Self::build_faker_config(&context, &existing);
            let mut instance = self.build_instance(context, faker_config, existing).await?;
            if !tags.is_empty() {
                instance.tags = tags;
            }
            // Another torrent on an instance that runs: the tracker is told that the first one stops
            let replaced = {
                let mut instances = self.instances.write().await;
                // Added by someone else while this one was being prepared
                let hash = instance.torrent_info_hash;
                if let Some(existing_id) = Self::duplicate_in(&instances, &id, &hash) {
                    return Err(format!(
                        "Duplicate torrent skipped: already imported as instance {existing_id}"
                    ));
                }
                instances.insert(id.clone(), instance)
            };
            if let Some(replaced) = replaced {
                Self::stop_removed(&id, replaced);
            }
            Ok(())
        })
        .await
    }

    pub async fn get_stats(&self, id: &str) -> Result<FakerStats, String> {
        let faker = {
            let instances = self.instances.read().await;
            let instance = instances.get(id).ok_or("Instance not found")?;
            Arc::clone(&instance.faker)
        };
        let stats = faker.stats_snapshot();
        Ok(stats)
    }

    pub async fn get_instance_torrent(&self, id: &str) -> Result<TorrentInfo, String> {
        let instances = self.instances.read().await;
        let instance = instances.get(id).ok_or("Instance not found")?;
        Ok((*instance.torrent).clone())
    }

    pub async fn get_instance_summary(&self, id: &str) -> Result<TorrentSummary, String> {
        let instances = self.instances.read().await;
        let instance = instances.get(id).ok_or("Instance not found")?;
        Ok((*instance.summary).clone())
    }

    pub async fn delete_instance(&self, id: &str, force: bool) -> Result<(), String> {
        self.remove_instance_inner(id, force).await?;

        self.save_soon();

        self.refresh_peer_listener_port().await;

        Ok(())
    }

    /// Delete several instances and persist once, after all removals.
    ///
    /// A bulk delete used to call [`Self::delete_instance`] per id, which
    /// persisted on every removal and produced hundreds of concurrent writes to
    /// the same file. Removing first and saving once keeps the write cost
    /// constant and avoids the `#166` state-file corruption.
    pub async fn delete_instances(
        &self,
        ids: &[String],
        force: bool,
    ) -> (Vec<String>, Vec<(String, String)>) {
        let mut succeeded = Vec::new();
        let mut failed = Vec::new();

        for id in ids {
            match self.remove_instance_inner(id, force).await {
                Ok(true) => succeeded.push(id.clone()),
                Ok(false) => failed.push((id.clone(), format!("Instance {id} not found"))),
                Err(e) => failed.push((id.clone(), e)),
            }
        }

        if !succeeded.is_empty() {
            if let Err(e) = self.save_state().await {
                tracing::warn!("Failed to save state after bulk deleting instances: {}", e);
            }
        }

        self.refresh_peer_listener_port().await;

        (succeeded, failed)
    }

    /// Tell the tracker that an instance deleted or replaced has stopped, in the background: a
    /// tracker that is down takes up to its timeout to answer, and neither the caller nor the
    /// list of the instances may wait for it.
    pub(super) fn stop_removed(id: &str, instance: FakerInstance) {
        let label = instance.summary.name.clone();
        tokio::spawn(rustatio_core::logger::with_instance(id, label, async move {
            let _ = instance.faker.stop().await;
        }));
    }

    /// Remove one instance from memory without persisting. Returns whether it
    /// was present. Callers that need durability must call `save_state` once
    /// after their batch.
    pub(super) async fn remove_instance_inner(
        &self,
        id: &str,
        force: bool,
    ) -> Result<bool, String> {
        if !force {
            let instances = self.instances.read().await;
            if let Some(instance) = instances.get(id) {
                if instance.source == InstanceSource::WatchFolder {
                    return Err(
                        "Cannot delete watch folder instance. Delete the torrent file from the watch folder instead, or use force delete."
                            .to_string(),
                    );
                }
            }
        }

        let removed = self.instances.write().await.remove(id);
        let found = removed.is_some();
        if let Some(instance) = removed {
            Self::stop_removed(id, instance);
            self.emit_instance_event(InstanceEvent::Deleted { id: id.to_string() });
        }

        Ok(found)
    }

    pub async fn list_instances(&self) -> Vec<InstanceInfo> {
        let instances = self.instances.read().await;
        let mut result = Vec::new();

        for (id, instance) in instances.iter() {
            let stats = instance.faker.stats_snapshot();

            result.push(InstanceInfo {
                id: id.clone(),
                torrent: Arc::clone(&instance.summary),
                config: instance.config.clone(),
                stats,
                created_at: instance.created_at,
                source: instance.source,
                tags: instance.tags.clone(),
            });
        }

        result
    }

    pub async fn get_instance_info_for_delete(
        &self,
        id: &str,
    ) -> Option<(InstanceSource, [u8; 20])> {
        let instances = self.instances.read().await;
        instances.get(id).map(|inst| (inst.source, inst.torrent_info_hash))
    }

    pub async fn find_instance_by_info_hash(&self, info_hash: &[u8; 20]) -> Option<String> {
        let instances = self.instances.read().await;
        for (id, instance) in instances.iter() {
            if &instance.torrent_info_hash == info_hash {
                return Some(id.clone());
            }
        }
        None
    }

    pub async fn duplicate_instance_id(&self, id: &str, info_hash: &[u8; 20]) -> Option<String> {
        Self::duplicate_in(&*self.instances.read().await, id, info_hash)
    }

    pub(super) fn duplicate_in(
        instances: &HashMap<String, FakerInstance>,
        id: &str,
        info_hash: &[u8; 20],
    ) -> Option<String> {
        instances
            .iter()
            .find(|(other, instance)| *other != id && &instance.torrent_info_hash == info_hash)
            .map(|(other, _)| other.clone())
    }

    pub async fn update_instance_source(
        &self,
        id: &str,
        source: InstanceSource,
    ) -> Result<(), String> {
        let mut instances = self.instances.write().await;
        let instance = instances.get_mut(id).ok_or("Instance not found")?;
        instance.source = source;
        drop(instances);

        self.save_soon();
        Ok(())
    }

    pub async fn update_instance_source_by_info_hash(
        &self,
        info_hash: &[u8; 20],
        source: InstanceSource,
    ) -> Result<(), String> {
        let Some(id) = self.find_instance_by_info_hash(info_hash).await else {
            return Ok(());
        };
        self.update_instance_source(&id, source).await
    }

    pub async fn update_instance_tags(&self, id: &str, tags: Vec<String>) -> Result<(), String> {
        let mut instances = self.instances.write().await;
        let instance = instances.get_mut(id).ok_or("Instance not found")?;
        instance.tags = tags;
        drop(instances);

        self.save_soon();
        self.emit_instance_summaries(&[id.to_string()]).await;
        Ok(())
    }

    pub async fn grid_update_tags(
        &self,
        ids: &[String],
        add_tags: &[String],
        remove_tags: &[String],
    ) -> Result<usize, String> {
        let mut instances = self.instances.write().await;
        let mut updated = 0;
        let mut updated_ids = Vec::new();

        for id in ids {
            if let Some(instance) = instances.get_mut(id) {
                for tag in add_tags {
                    if !instance.tags.contains(tag) {
                        instance.tags.push(tag.clone());
                    }
                }
                instance.tags.retain(|t| !remove_tags.contains(t));
                updated += 1;
                updated_ids.push(id.clone());
            }
        }

        drop(instances);
        if updated > 0 {
            self.save_soon();
            self.emit_instance_summaries(&updated_ids).await;
        }
        Ok(updated)
    }

    pub async fn list_instance_summaries(&self) -> Vec<InstanceSummary> {
        let instances = self.instances.read().await;
        let mut result = Vec::with_capacity(instances.len());

        for (id, instance) in instances.iter() {
            result.push(instance.faker.with_stats(|stats| build_summary(id, instance, stats)));
        }

        result
    }

    // Build summaries for a specific set of ids, without cloning full stats snapshots.
    pub async fn instance_summaries_for(&self, ids: &[String]) -> Vec<InstanceSummary> {
        let instances = self.instances.read().await;
        ids.iter()
            .filter_map(|id| {
                instances.get(id).map(|instance| {
                    instance.faker.with_stats(|stats| build_summary(id, instance, stats))
                })
            })
            .collect()
    }

    // Push a summaries batch to SSE subscribers; skipped when nobody is listening.
    pub async fn emit_instance_summaries(&self, ids: &[String]) {
        if ids.is_empty() || self.instance_sender.receiver_count() == 0 {
            return;
        }
        let summaries = self.instance_summaries_for(ids).await;
        if !summaries.is_empty() {
            self.emit_instance_event(InstanceEvent::Summaries { instances: summaries });
        }
    }

    /// Create one instance of a bulk import, with its tags. It is not saved: the caller calls
    /// [`Self::save_state`] once after the whole batch, instead of rewriting the state file for
    /// each torrent.
    pub async fn import_instance(
        &self,
        mut context: InstanceBuildContext,
        tags: Vec<String>,
    ) -> Result<(), String> {
        self.apply_forwarded_port_to_config(&mut context.config);
        self.add_instance(context, tags).await
    }

    pub(super) async fn collect_existing_instance_state(
        &self,
        context: &InstanceBuildContext,
    ) -> ExistingInstanceState {
        let torrent_info_hash = context.torrent.info_hash;
        let instances = self.instances.read().await;
        if let Some(existing) = instances.get(&context.id) {
            if existing.torrent_info_hash == torrent_info_hash {
                // It is about to be replaced: nothing is counted after its totals are read, the
                // tracker would be told less by the new one than by its "stopped"
                let _ = existing.faker.pause_active().await;
                let read = |stats: &FakerStats| {
                    (
                        stats.uploaded,
                        stats.downloaded,
                        stats.elapsed_time.as_secs(),
                        stats.seeding_time.as_secs(),
                        stats.torrent_completion,
                    )
                };
                let (uploaded, downloaded, elapsed_secs, seeding_secs, completion) =
                    existing.faker.with_stats(read);
                return ExistingInstanceState {
                    cumulative_uploaded: uploaded,
                    cumulative_downloaded: downloaded,
                    elapsed_secs,
                    seeding_secs,
                    created_at: existing.created_at,
                    source: existing.source,
                    tags: existing.tags.clone(),
                    completion_percent: Some(completion),
                };
            }
        }

        ExistingInstanceState {
            cumulative_uploaded: 0,
            cumulative_downloaded: 0,
            elapsed_secs: 0,
            seeding_secs: 0,
            created_at: now_timestamp(),
            source: context.source,
            tags: Vec::new(),
            completion_percent: None,
        }
    }

    pub(super) fn build_faker_config(
        context: &InstanceBuildContext,
        existing: &ExistingInstanceState,
    ) -> FakerConfig {
        let mut faker_config = context.config.clone();
        Self::apply_cumulative_totals(
            &mut faker_config,
            existing.cumulative_uploaded,
            existing.cumulative_downloaded,
        );
        faker_config.initial_elapsed_secs =
            faker_config.initial_elapsed_secs.max(existing.elapsed_secs);
        faker_config.initial_seeding_secs =
            faker_config.initial_seeding_secs.max(existing.seeding_secs);

        if let Some(completion) = existing.completion_percent {
            faker_config.completion_percent = completion;
        }
        faker_config
    }

    pub(super) async fn build_instance(
        &self,
        context: InstanceBuildContext,
        faker_config: FakerConfig,
        existing: ExistingInstanceState,
    ) -> Result<FakerInstance, String> {
        let torrent_info_hash = context.torrent.info_hash;
        let faker = RatioFaker::new(
            Arc::clone(&context.torrent),
            faker_config,
            Some(self.http_client().await),
        )
        .map_err(|e| e.to_string())?;

        Ok(FakerInstance {
            faker: Arc::new(RatioFakerHandle::new(faker)),
            torrent: context.torrent,
            summary: context.summary,
            config: context.config,
            torrent_info_hash,
            cumulative_uploaded: existing.cumulative_uploaded,
            cumulative_downloaded: existing.cumulative_downloaded,
            created_at: existing.created_at,
            source: existing.source,
            tags: existing.tags,
        })
    }

    pub async fn delete_instance_by_info_hash(&self, info_hash: &[u8; 20]) -> Result<(), String> {
        let Some(id) = self.find_instance_by_info_hash(info_hash).await else {
            return Ok(());
        };

        let removed = self.instances.write().await.remove(&id);

        if let Some(instance) = removed {
            Self::stop_removed(&id, instance);
            tracing::info!("Deleted instance {} (torrent file removed from watch folder)", id);
            self.emit_instance_event(InstanceEvent::Deleted { id: id.clone() });
        }

        self.save_soon();

        self.refresh_peer_listener_port().await;

        Ok(())
    }
}
