use super::instance::FakerInstance;
use super::lifecycle::instance_label;
use super::lifecycle::InstanceLifecycle;
use super::state::AppState;
use rustatio_core::{FakerState, FakerStats, RatioFakerHandle};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, RwLock};

pub struct Scheduler {
    shutdown_tx: Option<mpsc::Sender<()>>,
    task_handle: Option<tokio::task::JoinHandle<()>>,
}

impl Scheduler {
    pub const fn new() -> Self {
        Self { shutdown_tx: None, task_handle: None }
    }

    pub fn start(
        &mut self,
        state: AppState,
        instances: Arc<RwLock<HashMap<String, FakerInstance>>>,
    ) {
        if self.task_handle.is_some() {
            return;
        }

        let (shutdown_tx, shutdown_rx) = mpsc::channel(1);
        let handle = tokio::spawn(scheduler_loop(state, instances, shutdown_rx));

        self.shutdown_tx = Some(shutdown_tx);
        self.task_handle = Some(handle);

        tracing::info!("Centralized scheduler started");
    }

    pub async fn shutdown(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(()).await;
        }
        if let Some(handle) = self.task_handle.take() {
            let _ = tokio::time::timeout(Duration::from_secs(5), handle).await;
        }
        tracing::info!("Centralized scheduler stopped");
    }
}

/// How long a tick waits for the updates it started. Most finish at once; an update waiting
/// for a tracker (announce or retry, up to the request timeout) is collected at a later tick
/// and never holds up the other instances.
const COLLECT_WINDOW: Duration = Duration::from_secs(3);

async fn scheduler_loop(
    state: AppState,
    instances: Arc<RwLock<HashMap<String, FakerInstance>>>,
    mut shutdown_rx: mpsc::Receiver<()>,
) {
    let update_interval = Duration::from_secs(5);
    let save_interval = Duration::from_secs(30);
    let mut last_save = Instant::now();
    let mut updates = PendingUpdates::new();

    tracing::info!("Scheduler loop started");

    loop {
        tokio::select! {
            _ = shutdown_rx.recv() => {
                tracing::info!("Scheduler received shutdown signal");
                break;
            }
            () = tokio::time::sleep(update_interval) => {
                updates.spawn_due(&state, &instances).await;
                let (dirty, updated) = updates.collect(COLLECT_WINDOW).await;

                if !updated.is_empty() {
                    state.emit_instance_summaries(&updated).await;
                }

                // One write even when a runtime change falls on the periodic save
                if dirty || last_save.elapsed() >= save_interval {
                    if let Err(e) = state.save_state().await {
                        tracing::warn!("Scheduler: failed to save state: {}", e);
                    }
                    last_save = Instant::now();
                }
            }
        }
    }

    tracing::info!("Scheduler loop stopped");
}

/// Result of one update: `None` when it failed, else whether the persisted state changed.
type UpdateDone = (String, Option<bool>);

/// Instance updates run as their own tasks. An instance whose previous update is still running
/// (tracker not answering) is skipped until it is done.
struct PendingUpdates {
    in_flight: HashSet<String>,
    /// When each instance is updated next, from its update interval (5 s by default, one tick)
    due: HashMap<String, Instant>,
    done_tx: mpsc::UnboundedSender<UpdateDone>,
    done_rx: mpsc::UnboundedReceiver<UpdateDone>,
}

impl PendingUpdates {
    fn new() -> Self {
        let (done_tx, done_rx) = mpsc::unbounded_channel();
        Self { in_flight: HashSet::new(), due: HashMap::new(), done_tx, done_rx }
    }

    async fn spawn_due(
        &mut self,
        state: &AppState,
        instances: &Arc<RwLock<HashMap<String, FakerInstance>>>,
    ) {
        let items: Vec<(String, Arc<RatioFakerHandle>, u64)> = {
            let guard = instances.read().await;
            self.due.retain(|id, _| guard.contains_key(id));
            guard
                .iter()
                .map(|(id, inst)| {
                    let interval = inst.config.update_interval_seconds;
                    (id.clone(), Arc::clone(&inst.faker), interval)
                })
                .collect()
        };
        let now = Instant::now();

        for (id, faker, interval) in items {
            if self.in_flight.contains(&id) {
                continue;
            }

            let before = faker.with_stats(PersistedMarkers::from_stats);
            let should_update = before.state == FakerState::Running;
            let should_retry = before.state == FakerState::Stopped
                && before.tracker_error.as_deref() == Some("Tracker unavailable")
                && faker.tracker_retry_due_now().await;

            if !should_update && !should_retry {
                // Started again: updated at the next tick
                self.due.remove(&id);
                continue;
            }
            // An interval made shorter counts at once
            let interval = Duration::from_secs(interval.max(1));
            let wait = self.due.get(&id).map(|due| due.saturating_duration_since(now));
            if should_update && wait.is_some_and(|wait| !wait.is_zero() && wait <= interval) {
                continue;
            }
            self.due.insert(id.clone(), now + interval);

            self.in_flight.insert(id.clone());
            let job = UpdateJob { id, faker, before, retry: should_retry };
            let state = state.clone();
            let instances = Arc::clone(instances);
            let done_tx = self.done_tx.clone();
            tokio::spawn(async move {
                let changed = update_instance(&state, &instances, &job).await;
                let _ = done_tx.send((job.id, changed));
            });
        }
    }

    /// Updates finished so far (waiting at most `window` for the ones still running).
    async fn collect(&mut self, window: Duration) -> (bool, Vec<String>) {
        let deadline = tokio::time::Instant::now() + window;
        let mut dirty = false;
        let mut updated = Vec::new();

        while !self.in_flight.is_empty() {
            let Ok(Some((id, changed))) =
                tokio::time::timeout_at(deadline, self.done_rx.recv()).await
            else {
                break;
            };
            self.in_flight.remove(&id);
            if let Some(changed) = changed {
                dirty |= changed;
                updated.push(id);
            }
        }

        (dirty, updated)
    }
}

struct UpdateJob {
    id: String,
    faker: Arc<RatioFakerHandle>,
    /// Persisted markers when the update was decided
    before: PersistedMarkers,
    /// Tracker recovery attempt instead of a regular update
    retry: bool,
}

async fn update_instance(
    state: &AppState,
    instances: &Arc<RwLock<HashMap<String, FakerInstance>>>,
    job: &UpdateJob,
) -> Option<bool> {
    let UpdateJob { id, faker, before, retry: should_retry } = job;
    let should_retry = *should_retry;
    let label = instance_label(&*instances.read().await, id);
    let result = rustatio_core::logger::with_instance(id, label, async {
        if should_retry {
            state.recover_tracker_instance(id).await.map(|_| ())
        } else {
            faker.update().await.map_err(|e| e.to_string())
        }
    })
    .await;
    if let Err(e) = result {
        let action = if should_retry { "tracker recovery" } else { "update" };
        tracing::warn!("Scheduler: {} failed for instance {}: {}", action, id, e);
        return None;
    }

    let after = faker.with_stats(|stats| {
        (
            PersistedMarkers::from_stats(stats),
            stats.uploaded,
            stats.downloaded,
            stats.torrent_completion,
        )
    });
    let (after, uploaded, downloaded, completion) = after;
    if let Some(instance) = instances.write().await.get_mut(id) {
        instance.cumulative_uploaded = uploaded;
        instance.cumulative_downloaded = downloaded;
        instance.config.completion_percent = completion;
    }

    if before.state == FakerState::Running && state.delete_if_over(id, faker).await {
        return Some(true);
    }

    Some(after != *before)
}

/// The part of the stats whose change must be saved at once (the rest is saved periodically).
#[derive(PartialEq)]
struct PersistedMarkers {
    state: FakerState,
    stop_condition_met: bool,
    is_idling: bool,
    tracker_error: Option<String>,
    tracker_retry_attempt: u32,
    tracker_retry_at_ms: Option<u64>,
}

impl PersistedMarkers {
    fn from_stats(stats: &FakerStats) -> Self {
        Self {
            state: stats.state,
            stop_condition_met: stats.stop_condition_met,
            is_idling: stats.is_idling,
            tracker_error: stats.tracker_error.clone(),
            tracker_retry_attempt: stats.tracker_retry_attempt,
            tracker_retry_at_ms: stats.tracker_retry_at_ms,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustatio_core::{FakerConfig, TorrentInfo};

    #[tokio::test]
    async fn an_instance_is_updated_at_its_own_interval() -> Result<(), Box<dyn std::error::Error>>
    {
        let temp = tempfile::tempdir()?;
        let state = AppState::new(&temp.path().to_string_lossy());
        for (id, byte, seconds) in [("fast", 1u8, 1u64), ("slow", 2, 60)] {
            let torrent = TorrentInfo {
                info_hash: [byte; 20],
                announce: "https://tracker.test/announce".to_string(),
                announce_list: None,
                name: id.to_string(),
                total_size: 1024,
                piece_length: 256,
                num_pieces: 4,
                creation_date: None,
                comment: None,
                created_by: None,
                is_single_file: true,
                private: None,
                file_count: 1,
                files: Vec::new(),
            };
            let config = FakerConfig { update_interval_seconds: seconds, ..FakerConfig::default() };
            state.create_instance(id, torrent, config).await?;
            let faker = Arc::clone(&state.instances.read().await[id].faker);
            let mut stats = faker.stats_snapshot();
            stats.state = FakerState::Running;
            stats.next_announce = Some(Instant::now() + HOUR);
            stats.last_announce = Some(Instant::now());
            faker.restore_snapshot(stats).await;
        }

        let instances = Arc::clone(&state.instances);
        let mut updates = PendingUpdates::new();
        updates.spawn_due(&state, &instances).await;
        assert_eq!(updates.in_flight.len(), 2, "both at first");
        updates.in_flight.clear();
        tokio::time::sleep(Duration::from_millis(1100)).await;
        updates.spawn_due(&state, &instances).await;
        assert_eq!(updates.in_flight, HashSet::from(["fast".to_string()]));
        Ok(())
    }

    const HOUR: Duration = Duration::from_secs(3600);
}
