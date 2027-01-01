//! Creation, start, restore, stop and update of a faker.

use super::{
    announce_interval, log_debug, log_info, log_trace, log_warn, ratio, AnnouncePlan,
    AnnounceResponse, Arc, ClientConfig, Completion, Duration, FakerConfig, FakerError, FakerState,
    FakerStats, Instant, PostStopAction, RatioFaker, Result, RngExt, TorrentInfo, TrackerClient,
    TrackerEvent, DEFAULT_ANNOUNCE_INTERVAL,
};

use super::announce::count_text;

/// Size of the blocks the clients download.
const LAST_BLOCK: u64 = 16 * 1024;

impl RatioFaker {
    pub(super) fn stop_ratio_base(config: &FakerConfig) -> Option<(f64, f64)> {
        config
            .stop_at_ratio
            .filter(|_| config.randomize_ratio)
            .map(|ratio| (ratio, config.random_ratio_range_percent))
    }

    pub(super) fn resolve_stop_ratio(config: &mut FakerConfig) {
        if config.randomize_ratio {
            if let Some(base_ratio) = config.stop_at_ratio {
                let effective = if let Some(precomputed) = config.effective_stop_at_ratio {
                    log_info!(
                        "Using pre-computed stop ratio: base={:.4}, effective={:.4}",
                        base_ratio,
                        precomputed
                    );
                    precomputed
                } else {
                    let range = config.random_ratio_range_percent.clamp(0.0, 100.0) / 100.0;
                    let mut rng = rand::rng();
                    let variation: f64 = rng.random::<f64>().mul_add(2.0, -1.0).mul_add(range, 1.0);
                    let computed = (base_ratio * variation * 10000.0).round() / 10000.0;
                    log_info!(
                        "Randomized stop ratio: base={:.4}, range=±{:.0}%, effective={:.4}",
                        base_ratio,
                        config.random_ratio_range_percent,
                        computed
                    );
                    computed
                };
                config.stop_at_ratio = Some(effective);
            }
        }
    }

    /// Create a new `RatioFaker`.
    ///
    /// * `torrent` — shared torrent metadata (`Arc` avoids duplicating large data per instance).
    /// * `config` — faker configuration (rates, stop conditions, etc.).
    /// * `http_client` — if `Some`, reuses the provided `reqwest::Client`.
    pub fn new(
        torrent: Arc<TorrentInfo>,
        config: FakerConfig,
        http_client: Option<reqwest::Client>,
    ) -> Result<Self> {
        log_debug!(
            "Creating RatioFaker for '{}' (size: {} bytes)",
            torrent.name,
            torrent.total_size
        );
        log_trace!(
            "Config: upload_rate={} KB/s, download_rate={} KB/s, client={:?}",
            config.upload_rate,
            config.download_rate,
            config.client_type
        );

        // Create client configuration
        let client_config = ClientConfig::get(&config.client_type, config.client_version.clone());

        // Generate session identifiers
        let peer_id = client_config.generate_peer_id();
        let key = ClientConfig::generate_key();

        log_trace!("Generated peer_id: {}, key: {}", peer_id, key);

        // Create tracker client
        let tracker_client = TrackerClient::new(client_config, http_client)
            .map_err(|e| FakerError::ConfigError(e.to_string()))?;

        let mut config = config;
        let stop_ratio_base = Self::stop_ratio_base(&config);
        Self::resolve_stop_ratio(&mut config);

        // Calculate how much of THIS torrent is already downloaded
        let completion = config.completion_percent.clamp(0.0, 100.0) / 100.0;
        let torrent_downloaded = (torrent.total_size as f64 * completion) as u64;
        let left = torrent.total_size.saturating_sub(torrent_downloaded);

        let mut stats = FakerStats {
            // Cumulative stats from previous sessions
            uploaded: config.initial_uploaded,
            downloaded: config.initial_downloaded,
            ratio: ratio(config.initial_uploaded, torrent.total_size - left),

            // Torrent state
            left,
            torrent_completion: if torrent.total_size > 0 {
                ((torrent.total_size - left) as f64 / torrent.total_size as f64) * 100.0
            } else {
                100.0
            },
            seeders: 0,
            leechers: 0,
            seeders_known: false,
            leechers_known: false,
            state: FakerState::Stopped,

            // Idle state
            is_idling: false,
            idling_reason: None,
            tracker_error: None,
            tracker_retry_attempt: 0,
            tracker_retry_at_ms: None,
            extra_trackers: Vec::new(),
            completion_due: false,

            // Session stats (starts fresh at 0)
            session_uploaded: 0,
            session_downloaded: 0,
            session_ratio: 0.0,
            session_time: Duration::ZERO,
            elapsed_time: Duration::from_secs(config.initial_elapsed_secs),
            seeding_time: Duration::from_secs(config.initial_seeding_secs),

            // Rates
            current_upload_rate: 0.0,
            current_download_rate: 0.0,
            average_upload_rate: 0.0,
            average_download_rate: 0.0,

            // Progress
            upload_progress: 0.0,
            download_progress: 0.0,
            ratio_progress: 0.0,
            seed_time_progress: 0.0,

            // Effective targets
            effective_stop_at_ratio: config.stop_at_ratio,

            // ETA
            eta_ratio: None,
            eta_uploaded: None,
            eta_seed_time: None,
            eta_download_completion: None,

            // History
            upload_rate_history: Vec::new(),
            download_rate_history: Vec::new(),
            ratio_history: Vec::new(),
            history_timestamps: Vec::new(),

            // Internal
            last_announce: None,
            next_announce: None,
            announce_count: 0,

            stop_condition_met: false,
            post_stop_action: config.post_stop_action,
        };

        // The limits are on the totals: their progress is known before any start (a torrent
        // restored stopped or paused shows it at once)
        Self::update_progress_and_eta_with_size(&mut stats, &config, torrent.total_size);

        let elapsed_offset = Duration::from_secs(config.initial_elapsed_secs);

        Ok(Self {
            torrent,
            config,
            tracker_client: Arc::new(tracker_client),
            stats,
            peer_id,
            key,
            tracker_id: None,
            start_time: Instant::now(),
            elapsed_offset,
            last_update: Instant::now(),
            // The session starts now: what came before belongs to the totals (a torrent restored
            // in pause, then resumed, starts its session from 0)
            session_base: elapsed_offset,
            announce_interval: DEFAULT_ANNOUNCE_INTERVAL,
            last_scrape: Instant::now(),
            scrape_retry_at: None,
            scrape_refused: false,
            scrape_soon: false,
            stop_ratio_base,
            epoch: 0,
            announced: false,
            completion: Completion::Told,
            left_clients: Vec::new(),
            client_hello: None,
            restore_pending: false,
            known_peers: Vec::new(),
            extra_peers: Vec::new(),
        })
    }

    /// Start the ratio faking session
    pub async fn start(&mut self) -> Result<()> {
        if let Some(plan) = self.begin_start() {
            let result = plan.execute().await;
            self.apply_start_result(result);
        }
        Ok(())
    }

    pub(super) fn begin_start(&mut self) -> Option<AnnouncePlan> {
        if matches!(self.stats.state, FakerState::Running | FakerState::Starting) {
            return None;
        }

        log_info!("Starting ratio faker for torrent: {}", self.torrent.name);
        if matches!(self.stats.state, FakerState::Stopped) {
            self.refresh_client();
        }
        self.epoch += 1;
        self.restore_pending = false;
        // The end of the download that the tracker did not get is told after this "started"
        if self.stats.left > 0 {
            self.completion = Completion::Told;
        } else if self.completion == Completion::Sending {
            self.completion = Completion::Due;
        }

        self.reset_session_state_for_start(true);
        self.forget_peer_counts();
        self.allow_scrape();
        self.begin_session(Instant::now());
        // The limits are on the totals: their progress does not start again from 0
        Self::update_progress_and_eta_with_size(
            &mut self.stats,
            &self.config,
            self.torrent.total_size,
        );

        Some(self.build_announce_plan(TrackerEvent::Started))
    }

    /// The values of the session (since the last start or restart of the application).
    pub(super) const fn clear_session(stats: &mut FakerStats) {
        stats.session_uploaded = 0;
        stats.session_downloaded = 0;
        stats.session_ratio = 0.0;
        stats.session_time = Duration::ZERO;
        stats.average_upload_rate = 0.0;
        stats.average_download_rate = 0.0;
    }

    pub(super) fn reset_session_state_for_start(&mut self, clear_tracker_retry: bool) {
        Self::clear_session(&mut self.stats);
        self.stats.current_upload_rate = 0.0;
        self.stats.current_download_rate = 0.0;
        self.stats.upload_progress = 0.0;
        self.stats.download_progress = 0.0;
        self.stats.ratio_progress = 0.0;
        self.stats.seed_time_progress = 0.0;
        self.stats.eta_ratio = None;
        self.stats.eta_uploaded = None;
        self.stats.eta_seed_time = None;
        self.stats.eta_download_completion = None;
        self.stats.upload_rate_history.clear();
        self.stats.download_rate_history.clear();
        self.stats.ratio_history.clear();
        self.stats.history_timestamps.clear();
        self.stats.last_announce = None;
        self.stats.next_announce = None;
        self.stats.announce_count = 0;
        self.stats.stop_condition_met = false;
        self.stats.is_idling = false;
        self.stats.idling_reason = None;
        self.stats.tracker_error = None;
        if clear_tracker_retry {
            self.clear_tracker_retry();
        }
        self.stats.state = FakerState::Starting;
    }

    pub(super) const fn rebase_timers_from_elapsed(&mut self, now: Instant) {
        self.start_time = now;
        self.elapsed_offset = self.stats.elapsed_time;
        self.last_update = now;
    }

    pub(super) const fn begin_session(&mut self, now: Instant) {
        self.session_base = self.stats.elapsed_time;
        self.start_time = now;
        self.elapsed_offset = self.stats.elapsed_time;
        self.last_update = now;
    }

    /// The stop conditions are checked before the first update of the stats.
    pub(super) fn refresh_ratio(&mut self) {
        let completed = self.torrent.total_size.saturating_sub(self.stats.left);
        self.stats.ratio = ratio(self.stats.uploaded, completed);
    }

    /// What was already sent before this application, chosen by the user.
    pub(super) fn set_initial_uploaded(&mut self, uploaded: u64) {
        self.stats.uploaded = uploaded;
        self.refresh_ratio();
        self.refresh_limits();
    }

    /// Progress and time left of the stop conditions, from the totals of now.
    pub(super) fn refresh_limits(&mut self) {
        let size = self.torrent.total_size;
        Self::update_progress_and_eta_with_size(&mut self.stats, &self.config, size);
    }

    pub fn restore_runtime(&mut self, mut stats: FakerStats) {
        let now = Instant::now();

        stats.post_stop_action = self.config.post_stop_action;
        stats.last_announce = None;
        stats.next_announce = None;

        if matches!(stats.state, FakerState::Starting) {
            stats.state = FakerState::Running;
        }
        // Saved while its stop announce was still pending (shutdown cut short): the session is
        // over, it must not stay "stopping" forever
        if matches!(stats.state, FakerState::Stopping) {
            stats.state = FakerState::Stopped;
        }

        // A restart of the application starts a new session, whatever the state of the torrent:
        // the session, its averages and the climb of progressive rates start again from 0
        Self::clear_session(&mut stats);
        self.session_base = stats.elapsed_time;
        self.completion = if stats.completion_due && stats.left == 0 {
            Completion::Due
        } else {
            Completion::Told
        };
        self.stats = stats;
        self.refresh_ratio();
        Self::update_progress_and_eta_with_size(
            &mut self.stats,
            &self.config,
            self.torrent.total_size,
        );
        self.seed_tracker_retry_if_needed();
        self.rebase_timers_from_elapsed(now);
        self.tracker_id = None;
        self.announce_interval = DEFAULT_ANNOUNCE_INTERVAL;
        self.last_scrape = now;
        self.allow_scrape();
        self.scrape_soon = false;
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn begin_restore_running(&mut self) -> AnnouncePlan {
        log_info!("Restoring active ratio faker for torrent: {}", self.torrent.name);

        self.restore_pending = false;
        // "Starting" until the answer, as for a start: it may wait long for its turn
        self.stats.state = FakerState::Starting;
        self.forget_peer_counts();

        self.build_announce_plan(TrackerEvent::Started)
    }

    pub(super) fn apply_start_result(&mut self, result: Result<AnnounceResponse>) {
        match result {
            Ok(response) => {
                self.clear_tracker_error();
                self.announce_interval = announce_interval(response.interval);
                self.tracker_id = response.tracker_id;

                self.known_peers = response.peers;
                self.apply_announced_peer_counts(response.complete, response.incomplete);
                self.stats.last_announce = Some(Instant::now());
                self.plan_next_announce();
                self.stats.announce_count += 1;

                log_info!(
                    "Started successfully. Seeders: {}, Leechers: {}, Interval: {}s",
                    count_text(response.complete),
                    count_text(response.incomplete),
                    response.interval
                );
            }
            Err(e) => {
                self.apply_tracker_error(&e);
                if matches!(self.stats.state, FakerState::Stopped) {
                    log_warn!("Initial announce failed, stopping faker: {}", e);
                } else {
                    log_warn!("Initial announce failed, will retry on next cycle: {}", e);
                    if self.stats.tracker_error.is_none() {
                        self.stats.next_announce = Some(Instant::now() + Duration::from_secs(30));
                    }
                }
            }
        }

        // It runs from now on: the time waiting for the tracker (or for its turn, when many
        // torrents start at once) is neither run time nor time to transfer
        if matches!(self.stats.state, FakerState::Starting) {
            self.rebase_timers_from_elapsed(Instant::now());
        }
        if !matches!(self.stats.state, FakerState::Stopped) {
            self.stats.state = FakerState::Running;
        }
    }

    /// Counts the time and the transfers since the last update: before a pause, a stop or the end
    /// of the application, up to 5 s of them were lost. Nothing is added to a session that does
    /// not run (paused, stopped, starting).
    pub fn settle(&mut self) {
        self.settle_at(Instant::now());
    }

    pub(super) fn settle_at(&mut self, now: Instant) {
        if matches!(self.stats.state, FakerState::Running | FakerState::Idle) {
            let left = self.stats.left;
            let outcome = self.tick(now);
            if outcome.completed {
                self.keep_last_block(left);
            }
        }
    }

    /// The download ended in a step that announces nothing (pause, stop, change of client): its
    /// last block is left for the next update, which tells the tracker "completed".
    fn keep_last_block(&mut self, left: u64) {
        // Never more than what was left: the totals already announced do not go back
        let block = LAST_BLOCK.min(left);
        self.stats.left = block;
        self.stats.downloaded = self.stats.downloaded.saturating_sub(block);
        self.stats.session_downloaded = self.stats.session_downloaded.saturating_sub(block);
        let size = self.torrent.total_size;
        self.stats.torrent_completion = ((size - block) as f64 / size as f64) * 100.0;
        self.refresh_ratio();
        Self::update_progress_and_eta_with_size(&mut self.stats, &self.config, size);
    }

    /// Stop the ratio faking session
    pub async fn stop(&mut self) -> Result<()> {
        if let Some(plan) = self.begin_stop() {
            let result = plan.execute().await;
            self.apply_stop_result(result);
        }
        Ok(())
    }

    pub(super) fn begin_stop(&mut self) -> Option<AnnouncePlan> {
        if matches!(self.stats.state, FakerState::Stopped) {
            log_debug!("Already stopped, skipping stop");
            // Stopped by a tracker error: a manual stop also cancels the automatic recovery
            self.epoch += 1;
            self.clear_tracker_error();
            return None;
        }

        // The "stopped" announce is on its way: the tracker is not told twice
        if matches!(self.stats.state, FakerState::Stopping) {
            return None;
        }

        log_info!("Stopping ratio faker");

        self.settle();
        self.epoch += 1;
        // Not only the retry: the error alone arms it again after a restart, and the torrent
        // would start by itself
        self.clear_tracker_error();
        self.stats.state = FakerState::Stopping;

        Some(self.build_announce_plan(TrackerEvent::Stopped))
    }

    pub(super) fn apply_stop_result(&mut self, result: Result<AnnounceResponse>) {
        match result {
            Ok(_) => {
                self.stats.announce_count += 1;
                log_info!("Stop announce sent successfully");
            }
            Err(e) => {
                log_warn!("Stop announce failed (tracker will time out peer): {}", e);
            }
        }

        self.stats.state = FakerState::Stopped;
        self.stats.is_idling = false;
        self.stats.idling_reason = None;
        self.stats.current_upload_rate = 0.0;
        self.stats.current_download_rate = 0.0;
        self.stats.next_announce = None;
    }

    pub(super) async fn apply_post_stop_action(&mut self) -> Result<()> {
        self.stats.stop_condition_met = true;
        match self.config.post_stop_action {
            PostStopAction::Idle => {
                log_info!("Stop condition met, idling (post_stop_action=idle)");
                self.stats.is_idling = true;
                self.stats.idling_reason = Some("stop_condition_met".to_string());
                self.stats.current_upload_rate = 0.0;
                self.stats.current_download_rate = 0.0;
            }
            PostStopAction::StopSeeding | PostStopAction::DeleteInstance => {
                log_info!("Stop condition met, stopping faker");
                self.stop().await?;
            }
        }
        Ok(())
    }

    /// Update the fake stats (call this periodically)
    pub async fn update(&mut self) -> Result<()> {
        self.run_update(true).await
    }

    pub(super) async fn run_update(&mut self, with_announce: bool) -> Result<()> {
        let now = Instant::now();
        let outcome = self.tick(now);

        if outcome.completed && !self.completed_must_wait(now) {
            let result = self.begin_completed().execute().await;
            self.apply_completed_announce_result(result);
        }

        if outcome.scrape_due {
            let result = self.build_scrape_plan().execute().await;
            self.apply_scrape_result(&result, now);
        }

        // A scrape error may have stopped the faker (TrackerErrorAction::Stop)
        let stopped = matches!(self.stats.state, FakerState::Stopped);

        if with_announce && outcome.announce_due && !stopped && !self.client_hello_pending() {
            let result = self.build_periodic_announce_plan().execute().await;
            self.apply_periodic_announce_result(result);
        }

        if outcome.stop && !stopped {
            self.apply_post_stop_action().await?;
        }

        Ok(())
    }

    /// A failure of the "completed" announce does not stop the session: the next announce says it.
    pub(super) fn apply_completed_announce_result(&mut self, result: Result<AnnounceResponse>) {
        match result {
            Ok(response) => {
                if self.completion == Completion::Announcing {
                    self.completion = Completion::Told;
                }
                self.known_peers = response.peers;
                self.apply_announced_peer_counts(response.complete, response.incomplete);
                self.stats.announce_count += 1;
            }
            Err(e) => {
                if self.stats.left == 0 {
                    self.completion = Completion::Due;
                }
                log_warn!("Completion announce failed, sent again with the next one: {}", e);
            }
        }
    }

    /// Update only the stats without announcing to tracker (for live updates)
    pub async fn update_stats_only(&mut self) -> Result<()> {
        self.run_update(false).await
    }

    /// Pause the faker
    pub fn pause(&mut self) -> Result<()> {
        log_info!("Pausing ratio faker");
        self.settle();
        self.epoch += 1;
        self.stats.state = FakerState::Paused;
        self.stats.is_idling = false;
        self.stats.idling_reason = None;
        self.stats.current_upload_rate = 0.0;
        self.stats.current_download_rate = 0.0;
        Ok(())
    }

    /// Resume the faker
    pub fn resume(&mut self) -> Result<()> {
        log_info!("Resuming ratio faker");
        self.epoch += 1;
        let now = Instant::now();
        self.stats.state = FakerState::Running;
        self.rebase_timers_from_elapsed(now);
        if self.dropped_by_tracker(now) {
            log_info!("Long pause: the tracker has dropped this peer, it starts again");
            // Same peer ID, but a new session for the tracker: the next announce is a "started"
            self.tracker_id = None;
            self.stats.last_announce = None;
            self.stats.next_announce = Some(now);
        } else if self.stats.next_announce.is_none() {
            self.stats.next_announce = Some(now);
        }
        Ok(())
    }

    /// Like [`Self::pause`], asked from outside: only a session that runs can be paused (a stopped
    /// one would then be resumed without ever starting).
    pub fn pause_active(&mut self) -> Result<()> {
        match self.stats.state {
            FakerState::Running | FakerState::Starting | FakerState::Idle => self.pause(),
            FakerState::Paused => Ok(()),
            FakerState::Stopping | FakerState::Stopped => {
                Err(FakerError::InvalidState("the instance is not running".to_string()))
            }
        }
    }

    /// Like [`Self::resume`], asked from outside: only a paused session can be resumed.
    pub fn resume_paused(&mut self) -> Result<()> {
        match self.stats.state {
            FakerState::Paused => self.resume(),
            FakerState::Running | FakerState::Starting | FakerState::Idle => Ok(()),
            FakerState::Stopping | FakerState::Stopped => {
                Err(FakerError::InvalidState("the instance is not paused".to_string()))
            }
        }
    }
}
