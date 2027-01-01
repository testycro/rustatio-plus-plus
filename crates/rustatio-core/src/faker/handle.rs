//! Shared handle on a faker for the native builds: the announces run without holding the
//! lock, and the stats are published to the readers.

use super::{
    handle_is_connectable, log_info, peer_id_to_array, watch, AnnouncePlan, AnnounceRequest,
    AnnounceResponse, Arc, ExtraTracker, FakerConfig, FakerError, FakerState, FakerStats, Instant,
    Mutex, PostStopAction, RatioFaker, Result, SocketAddr, TorrentInfo, TrackerClient,
    TrackerEvent, UpdateOutcome,
};

/// A client as the trackers see it: one that was replaced can still say it leaves.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone)]
pub struct Identity {
    tracker_client: Arc<TrackerClient>,
    peer_id: String,
    key: String,
}

#[cfg(not(target_arch = "wasm32"))]
impl PartialEq for Identity {
    fn eq(&self, other: &Self) -> bool {
        self.peer_id == other.peer_id
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone)]
pub struct RatioFakerHandle {
    pub(super) inner: Arc<Mutex<RatioFaker>>,
    pub(super) stats_tx: watch::Sender<FakerStats>,
    pub(super) stats_rx: watch::Receiver<FakerStats>,
    /// The announces of the client changes, one change after the other
    pub(super) client_changes: Arc<Mutex<()>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl RatioFakerHandle {
    pub fn new(faker: RatioFaker) -> Self {
        let stats = faker.stats_snapshot();
        let (stats_tx, stats_rx) = watch::channel(stats);
        Self {
            inner: Arc::new(Mutex::new(faker)),
            stats_tx,
            stats_rx,
            client_changes: Arc::default(),
        }
    }

    pub fn stats_snapshot(&self) -> FakerStats {
        self.stats_rx.borrow().clone()
    }

    /// Read the latest stats without cloning the full snapshot (histories included).
    pub fn with_stats<R>(&self, f: impl FnOnce(&FakerStats) -> R) -> R {
        let stats = self.stats_rx.borrow();
        f(&stats)
    }

    /// Latest published state, without copying the stats.
    pub fn state(&self) -> FakerState {
        self.stats_rx.borrow().state
    }

    /// Publish the faker's current stats to the readers of this handle.
    pub(super) fn publish(&self, faker: &RatioFaker) {
        let _ = self.stats_tx.send(faker.stats_snapshot());
    }

    /// Runs `work` in its own task, with the log context of the caller. An action that waits for
    /// a tracker must reach its end: a request dropped on the way (page closed, timeout of the
    /// client) would leave the session "starting" or "stopping" for ever.
    pub(super) async fn detached<T, F>(work: F) -> Result<T>
    where
        T: Send + 'static,
        F: std::future::Future<Output = Result<T>> + Send + 'static,
    {
        tokio::spawn(crate::logger::with_current_instance(work))
            .await
            .map_err(|e| FakerError::InvalidState(format!("task failed: {e}")))?
    }

    pub async fn start(&self) -> Result<()> {
        let this = self.clone();
        Self::detached(async move { this.run_start().await }).await
    }

    /// Starts the session, or takes back one that ran before the restart of the application (see
    /// [`Self::mark_pending_start`]).
    pub async fn start_or_restore(&self) -> Result<()> {
        let restore = {
            let guard = self.inner.lock().await;
            guard.restore_pending && matches!(guard.stats.state, FakerState::Starting)
        };
        if restore {
            self.restore_running().await
        } else {
            self.start().await
        }
    }

    pub(super) async fn run_start(&self) -> Result<()> {
        let (plan, epoch) = {
            let mut guard = self.inner.lock().await;
            let plan = guard.begin_start();
            self.publish(&guard);
            (plan, guard.epoch)
        };

        if let Some(plan) = plan {
            let result = plan.execute().await;
            let mut guard = self.inner.lock().await;
            if guard.epoch != epoch {
                return Ok(());
            }
            guard.apply_start_result(result);
            guard.forget_left_tracker(&plan.tracker_url);
            self.publish(&guard);
        }
        Ok(())
    }

    pub async fn set_torrent(&self, torrent: Arc<TorrentInfo>) {
        let mut guard = self.inner.lock().await;
        guard.set_torrent(torrent);
        self.publish(&guard);
    }

    pub async fn recover_tracker(&self) -> Result<FakerStats> {
        let this = self.clone();
        Self::detached(async move { this.run_recover_tracker().await }).await
    }

    pub(super) async fn run_recover_tracker(&self) -> Result<FakerStats> {
        let (plan, epoch) = {
            let mut guard = self.inner.lock().await;
            guard.recover_tracker()?;
            self.publish(&guard);
            (guard.build_periodic_announce_plan(), guard.epoch)
        };

        let result = plan.execute().await;
        let mut guard = self.inner.lock().await;
        if guard.epoch != epoch {
            return Ok(guard.stats_snapshot());
        }
        guard.apply_start_result(result);
        guard.forget_left_tracker(&plan.tracker_url);
        let stats = guard.stats_snapshot();
        let _ = self.stats_tx.send(stats.clone());
        Ok(stats)
    }

    pub async fn stop(&self) -> Result<()> {
        let this = self.clone();
        Self::detached(async move {
            let plan = {
                let mut guard = this.inner.lock().await;
                let plan = guard.begin_stop();
                this.publish(&guard);
                plan
            };
            if let Some(plan) = plan {
                this.finish_stop(plan).await;
                // The "stopped" of a client replaced just before must leave too
                let _sent = this.client_changes.lock().await;
            } else {
                // Already stopping: done when that stop is
                let mut stats = this.stats_rx.clone();
                let _ = stats.wait_for(|s| s.state != FakerState::Stopping).await;
            }
            Ok(())
        })
        .await
    }

    /// Stops the session, then reads its totals. Read before the stop, they could miss an
    /// update whose announce was still pending: its transfers are published with its answer.
    pub async fn stop_with_totals(&self) -> Result<FakerStats> {
        self.stop().await?;
        Ok(self.stats_snapshot())
    }

    /// Sends the "stopped" announce and ends the session.
    pub(super) async fn finish_stop(&self, plan: AnnouncePlan) {
        let result = plan.execute().await;
        let mut guard = self.inner.lock().await;
        // A start issued while the announce was pending wins
        if matches!(guard.stats.state, FakerState::Stopping) {
            guard.apply_stop_result(result);
        }
        self.publish(&guard);
    }

    /// See [`RatioFaker::settle`]: before the state is saved at the end of the application.
    pub async fn settle(&self) {
        let mut guard = self.inner.lock().await;
        guard.settle();
        self.publish(&guard);
    }

    pub async fn pause(&self) -> Result<()> {
        let mut guard = self.inner.lock().await;
        let result = guard.pause();
        self.publish(&guard);
        result
    }

    pub async fn resume(&self) -> Result<()> {
        let mut guard = self.inner.lock().await;
        let result = guard.resume();
        self.publish(&guard);
        result
    }

    /// See [`RatioFaker::pause_active`].
    pub async fn pause_active(&self) -> Result<()> {
        let mut guard = self.inner.lock().await;
        let result = guard.pause_active();
        self.publish(&guard);
        result
    }

    /// See [`RatioFaker::resume_paused`].
    pub async fn resume_paused(&self) -> Result<()> {
        let mut guard = self.inner.lock().await;
        let result = guard.resume_paused();
        self.publish(&guard);
        result
    }

    pub async fn restore_running(&self) -> Result<()> {
        let this = self.clone();
        Self::detached(async move { this.run_restore().await }).await
    }

    pub(super) async fn run_restore(&self) -> Result<()> {
        let (plan, epoch) = {
            let mut guard = self.inner.lock().await;
            // Stopped or paused while waiting for its turn: do not bring it back
            if !matches!(guard.stats.state, FakerState::Starting | FakerState::Running) {
                return Ok(());
            }
            guard.epoch += 1;
            let plan = guard.begin_restore_running();
            (plan, guard.epoch)
        };

        let result = plan.execute().await;
        let mut guard = self.inner.lock().await;
        if guard.epoch != epoch {
            return Ok(());
        }
        guard.apply_start_result(result);
        guard.forget_left_tracker(&plan.tracker_url);
        self.publish(&guard);
        Ok(())
    }

    pub async fn restore_snapshot(&self, stats: FakerStats) {
        let mut guard = self.inner.lock().await;
        guard.restore_runtime(stats);
        self.publish(&guard);
    }

    /// Restored running session whose announce is queued (see [`Self::restore_running`]): it is
    /// shown as starting and the schedulers, which only update running sessions, leave it alone
    /// until then (no second announce in parallel). Returns whether it was marked.
    pub async fn mark_pending_start(&self) -> bool {
        let mut guard = self.inner.lock().await;
        let marked = matches!(guard.stats.state, FakerState::Running);
        if marked {
            guard.stats.state = FakerState::Starting;
            guard.restore_pending = true;
            self.publish(&guard);
        }
        marked
    }

    /// `epoch` is the one of the update that met the condition: a start, a pause or a stop asked
    /// since then wins.
    pub(super) async fn apply_post_stop_action(&self, epoch: u64) {
        let mut guard = self.inner.lock().await;
        if guard.epoch != epoch {
            return;
        }
        match guard.config.post_stop_action {
            PostStopAction::Idle => {
                log_info!("Stop condition met, idling (post_stop_action=idle)");
                guard.stats.stop_condition_met = true;
                guard.stats.is_idling = true;
                guard.stats.idling_reason = Some("stop_condition_met".to_string());
                guard.stats.current_upload_rate = 0.0;
                guard.stats.current_download_rate = 0.0;
            }
            PostStopAction::StopSeeding | PostStopAction::DeleteInstance => {
                log_info!("Stop condition met, stopping faker");
                guard.stats.stop_condition_met = true;
                let plan = guard.begin_stop();
                self.publish(&guard);
                drop(guard);
                if let Some(plan) = plan {
                    self.finish_stop(plan).await;
                }
            }
        }
    }

    /// Regular update: transfer stats, scrape and periodic announce when due.
    pub async fn update(&self) -> Result<()> {
        self.run_update(true).await
    }

    /// Like [`Self::update`] but never sends the periodic announce.
    pub async fn update_stats_only(&self) -> Result<()> {
        self.run_update(false).await
    }

    pub(super) async fn run_update(&self, with_announce: bool) -> Result<()> {
        let now = Instant::now();
        let (outcome, epoch) = {
            let mut guard = self.inner.lock().await;
            // The caller's snapshot may be outdated (stopped or paused since)
            if !matches!(guard.stats.state, FakerState::Running) {
                return Ok(());
            }
            let mut outcome = guard.tick(now);
            outcome.announce_due &= !guard.client_hello_pending();
            // Before the tracker is asked: a change of settings or a save made while it answers
            // would otherwise take the bytes left from before this step
            self.publish(&guard);
            (outcome, guard.epoch)
        };

        let announce_due = with_announce && outcome.announce_due;
        if outcome.completed || outcome.scrape_due || outcome.stop || announce_due {
            let this = self.clone();
            return Self::detached(async move {
                this.finish_update(now, outcome, announce_due, epoch).await;
                Ok(())
            })
            .await;
        }

        Ok(())
    }

    /// The part of an update that talks to the tracker.
    pub(super) async fn finish_update(
        &self,
        now: Instant,
        outcome: UpdateOutcome,
        announce_due: bool,
        epoch: u64,
    ) {
        let completed = if outcome.completed {
            let mut guard = self.inner.lock().await;
            // Stopped since: the tracker already knows that this session left
            let plan = (!matches!(guard.stats.state, FakerState::Stopping | FakerState::Stopped)
                && !guard.completed_must_wait(now))
            .then(|| guard.begin_completed());
            self.publish(&guard);
            plan
        } else {
            None
        };
        if let Some(plan) = completed {
            let result = plan.execute().await;
            let mut guard = self.inner.lock().await;
            guard.apply_completed_announce_result(result);
            guard.forget_left_tracker(&plan.tracker_url);
        }

        if outcome.scrape_due {
            let plan = self.inner.lock().await.build_scrape_plan();
            let result = plan.execute().await;
            let mut guard = self.inner.lock().await;
            if guard.epoch == epoch && guard.is_scraping(&plan) {
                guard.apply_scrape_result(&result, now);
            }
        }

        // A scrape error may have stopped the faker (TrackerErrorAction::Stop)
        let stopped = {
            let guard = self.inner.lock().await;
            guard.epoch != epoch || matches!(guard.stats.state, FakerState::Stopped)
        };

        if announce_due && !stopped {
            let plan = self.inner.lock().await.build_periodic_announce_plan();
            let result = plan.execute().await;
            let mut guard = self.inner.lock().await;
            if guard.epoch == epoch {
                guard.apply_periodic_announce_result(result);
                guard.forget_left_tracker(&plan.tracker_url);
            }
        }

        if outcome.stop && !stopped {
            self.apply_post_stop_action(epoch).await;
        }

        self.publish(&*self.inner.lock().await);
    }

    pub async fn scrape(&self) -> Result<crate::protocol::ScrapeResponse> {
        let (plan, epoch) = {
            let guard = self.inner.lock().await;
            (guard.build_scrape_plan(), guard.epoch)
        };
        let result = plan.execute().await;
        let now = Instant::now();
        let mut guard = self.inner.lock().await;
        if guard.epoch == epoch && guard.is_scraping(&plan) {
            guard.apply_scrape_result(&result, now);
        }
        self.publish(&guard);
        result
    }

    pub async fn update_config(
        &self,
        config: FakerConfig,
        http_client: Option<reqwest::Client>,
    ) -> Result<()> {
        let mut guard = self.inner.lock().await;
        let result = guard.update_config(config, http_client);
        self.publish(&guard);
        if guard.client_change_pending() {
            // Many instances may change at once, under the lock of their list: the trackers are
            // told in the background
            let this = self.clone();
            tokio::spawn(crate::logger::with_current_instance(async move {
                this.announce_client_change().await;
            }));
        }
        result
    }

    /// See [`RatioFaker::announce_client_change`].
    async fn announce_client_change(&self) {
        let _turn = self.client_changes.lock().await;
        let left = self.inner.lock().await.take_left_clients();
        for plan in left {
            let result = plan.execute().await;
            self.inner.lock().await.apply_left_client_result(result);
        }

        let (plan, epoch) = {
            let mut guard = self.inner.lock().await;
            (guard.begin_client_hello(), guard.epoch)
        };
        if let Some(plan) = plan {
            let result = plan.execute().await;
            let mut guard = self.inner.lock().await;
            if guard.epoch != epoch {
                return;
            }
            guard.apply_client_hello(result);
            guard.forget_left_tracker(&plan.tracker_url);
            self.publish(&guard);
        }
    }

    pub async fn set_initial_uploaded(&self, uploaded: u64) {
        let mut guard = self.inner.lock().await;
        guard.set_initial_uploaded(uploaded);
        self.publish(&guard);
    }

    /// Replace the HTTP client used for tracker traffic.
    pub async fn set_http_client(&self, http_client: Option<reqwest::Client>) -> Result<()> {
        let mut guard = self.inner.lock().await;
        guard.set_http_client(http_client)
    }

    pub async fn can_retry_tracker(&self) -> bool {
        let guard = self.inner.lock().await;
        guard.can_retry_tracker()
    }

    pub async fn tracker_retry_due_now(&self) -> bool {
        let guard = self.inner.lock().await;
        guard.tracker_retry_due_now()
    }

    pub async fn peer_id(&self) -> String {
        let guard = self.inner.lock().await;
        guard.peer_id().to_string()
    }

    pub async fn peer_id_bytes(
        &self,
    ) -> std::result::Result<[u8; 20], crate::protocol::PeerProtocolError> {
        let peer_id = self.peer_id().await;
        peer_id_to_array(&peer_id)
    }

    pub async fn info_hash(&self) -> [u8; 20] {
        let guard = self.inner.lock().await;
        guard.info_hash()
    }

    pub async fn torrent_name(&self) -> String {
        self.inner.lock().await.torrent.name.clone()
    }

    /// Peers of the last answer of each tracker
    pub async fn known_peers(&self) -> Vec<SocketAddr> {
        let guard = self.inner.lock().await;
        let extra = guard.extra_peers.iter().flat_map(|(_, peers)| peers);
        guard.known_peers.iter().chain(extra).copied().collect()
    }

    pub async fn set_extra_peers(&self, tracker_url: &str, peers: Vec<SocketAddr>) {
        let mut guard = self.inner.lock().await;
        guard.extra_peers.retain(|(url, _)| url != tracker_url);
        guard.extra_peers.push((tracker_url.to_string(), peers));
    }

    /// Shows where another tracker than the first one stands
    pub async fn set_extra_tracker(&self, tracker: &ExtraTracker) {
        if self.with_stats(|stats| stats.extra_trackers.contains(tracker)) {
            return;
        }
        let mut guard = self.inner.lock().await;
        let shown = &mut guard.stats.extra_trackers;
        match shown.iter_mut().find(|known| known.url == tracker.url) {
            Some(known) => known.clone_from(tracker),
            None => shown.push(tracker.clone()),
        }
        self.publish_extra_trackers(&guard);
    }

    #[cfg(test)]
    pub(crate) async fn change_unpublished(&self, uploaded: u64) {
        self.inner.lock().await.stats.uploaded = uploaded;
    }

    /// Only these: the rest may be in the middle of an announce, and is published with its answer.
    fn publish_extra_trackers(&self, faker: &RatioFaker) {
        self.stats_tx
            .send_modify(|stats| stats.extra_trackers.clone_from(&faker.stats.extra_trackers));
    }

    /// Forgets the peers and the state of the trackers that are not in this list
    pub async fn keep_extra_peers(&self, tracker_urls: &[String]) {
        let mut guard = self.inner.lock().await;
        guard.extra_peers.retain(|(url, _)| tracker_urls.contains(url));
        let shown = guard.stats.extra_trackers.len();
        guard.stats.extra_trackers.retain(|tracker| tracker_urls.contains(&tracker.url));
        if guard.stats.extra_trackers.len() != shown {
            self.publish_extra_trackers(&guard);
        }
    }

    /// Trackers to announce to in addition to the first one: none while the torrent does not run.
    /// A paused torrent keeps them, as it keeps its session with the first one: it does not
    /// announce, and it does not tell them it stopped either.
    pub async fn extra_trackers(&self) -> Vec<String> {
        let guard = self.inner.lock().await;
        if matches!(guard.stats.state, FakerState::Running | FakerState::Idle | FakerState::Paused)
        {
            guard.torrent.extra_trackers()
        } else {
            Vec::new()
        }
    }

    /// Who the torrent is now for the trackers
    pub async fn identity(&self) -> Identity {
        let guard = self.inner.lock().await;
        Identity {
            tracker_client: Arc::clone(&guard.tracker_client),
            peer_id: guard.peer_id.clone(),
            key: guard.key.clone(),
        }
    }

    /// Announce to another tracker than the first one, without any effect on the session
    pub async fn announce_as(
        &self,
        identity: &Identity,
        tracker_url: &str,
        event: TrackerEvent,
    ) -> std::result::Result<AnnounceResponse, crate::protocol::TrackerError> {
        let (client, request) = {
            let guard = self.inner.lock().await;
            let request = AnnounceRequest {
                tracker_id: None,
                peer_id: identity.peer_id.clone(),
                key: Some(identity.key.clone()),
                ..guard.build_announce_request(event)
            };
            (Arc::clone(&identity.tracker_client), request)
        };
        let _slot = crate::tracker_gate::acquire(tracker_url).await;
        client.announce(tracker_url, &request).await
    }

    pub async fn effective_port(&self) -> u16 {
        let guard = self.inner.lock().await;
        guard.port()
    }

    pub async fn set_runtime_port(&self, port: u16) {
        let mut guard = self.inner.lock().await;
        guard.config.port = port;
        self.publish(&guard);
    }

    /// Peer exchange would give the members of a private tracker to anyone who connects
    pub async fn is_public(&self) -> bool {
        self.inner.lock().await.torrent.is_public()
    }

    pub async fn is_peer_connectable(&self) -> bool {
        let guard = self.inner.lock().await;
        handle_is_connectable(guard.stats.state)
    }
}
