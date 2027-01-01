//! Stats, identity and settings of a faker: read access and changes while it runs.

use super::{
    Arc, Completion, Duration, FakerConfig, FakerError, FakerState, FakerStats, RatioFaker, Result,
    TorrentInfo, TrackerClient,
};

impl RatioFaker {
    /// Get current stats
    pub fn get_stats(&self) -> FakerStats {
        self.stats.clone()
    }

    /// Non-async stats snapshot (for synchronous exit-save contexts)
    pub fn stats_snapshot(&self) -> FakerStats {
        FakerStats { completion_due: self.completion != Completion::Told, ..self.stats.clone() }
    }

    pub fn peer_id(&self) -> &str {
        &self.peer_id
    }

    pub fn info_hash(&self) -> [u8; 20] {
        self.torrent.info_hash
    }

    /// Replace the torrent after its trackers were edited. Nothing is sent: the new URL is used
    /// from the next announce that was already planned. A tracker that never saw this session is
    /// then told "started"; one that only got another passkey keeps the session going.
    pub fn set_torrent(&mut self, torrent: Arc<TorrentInfo>) {
        let previous = std::mem::replace(&mut self.torrent, torrent);
        // Another tracker, or another passkey, may accept what the former one refused
        if previous.get_tracker_url() != self.torrent.get_tracker_url() {
            self.allow_scrape();
        }
        self.forget_left_tracker(previous.get_tracker_url());
    }

    /// Nothing known from `tracker_url` is kept once the torrent has another tracker. Also called
    /// after its answers: the trackers may have been edited while one was on its way.
    pub(super) fn forget_left_tracker(&mut self, tracker_url: &str) {
        let host = crate::grid::primary_tracker_host;
        if host(tracker_url) != host(self.torrent.get_tracker_url()) {
            self.tracker_id = None;
            self.stats.last_announce = None;
            self.announced = false;
            // The peers of a tracker are not shared once it is left
            self.known_peers.clear();
        }
    }

    /// Update the faker's configuration in-place without recreating the entire struct.
    ///
    /// This avoids re-allocating the `reqwest::Client` and other internal state.
    /// Only recreates the `TrackerClient` if the client changed (which changes peer ID / User-Agent).
    /// The announces of that change are sent by [`Self::announce_client_change`].
    pub fn update_config(
        &mut self,
        config: FakerConfig,
        http_client: Option<reqwest::Client>,
    ) -> Result<()> {
        let mut config = config;
        // Before the change of client, which counts the transfers since the last update: the
        // completion received was read before them
        let known_completion = self.stats.torrent_completion;
        if let Some(client_config) = self.replacing_client(&config) {
            self.replace_client(client_config, http_client)?;
        }

        // Recompute left/torrent_completion when completion_percent is really changed, so it
        // takes effect without having to recreate the faker. Otherwise the bytes left are kept:
        // changing another setting must not move a running download backwards.
        let completion = config.completion_percent.clamp(0.0, 100.0);
        if (completion - known_completion).abs() > 1e-9 {
            let size = self.torrent.total_size;
            let downloaded = (size as f64 * (completion / 100.0)) as u64;
            self.stats.left = size.saturating_sub(downloaded);
            self.stats.torrent_completion = if size > 0 {
                ((size - self.stats.left) as f64 / size as f64) * 100.0
            } else {
                100.0
            };
            self.refresh_ratio();
            // Not complete any more: nothing is left to tell
            if self.stats.left > 0 {
                self.completion = Completion::Told;
            }
        }

        // Same stop ratio settings: keep the target already drawn, instead of a new one each time
        // any setting changes
        let base = Self::stop_ratio_base(&config);
        if base.is_some()
            && base == self.stop_ratio_base
            && config.effective_stop_at_ratio.is_none()
        {
            config.effective_stop_at_ratio = self.config.stop_at_ratio;
        }
        self.stop_ratio_base = base;
        Self::resolve_stop_ratio(&mut config);
        self.stats.effective_stop_at_ratio = config.stop_at_ratio;
        self.stats.post_stop_action = config.post_stop_action;

        self.config = config;
        self.release_lifted_limit();
        // A torrent that does not run has no update to show the progress towards the new limits
        self.refresh_limits();
        Ok(())
    }

    /// Replace the HTTP client used for tracker traffic.
    ///
    /// Used when the global proxy settings change so running instances pick up
    /// the new client without losing their peer id or session state.
    pub fn set_http_client(&mut self, http_client: Option<reqwest::Client>) -> Result<()> {
        // The client of the session, not the one its settings would give now: with another default
        // version since, the User-Agent would no longer be the one of the peer ID
        let client_config = self.tracker_client.client_config().clone();
        self.tracker_client = Arc::new(
            TrackerClient::new(client_config, http_client)
                .map_err(|e| FakerError::ConfigError(e.to_string()))?,
        );
        // Refused to the former address, maybe not to this one
        self.allow_scrape();
        Ok(())
    }

    /// Build a stats snapshot from config without cloning runtime stats
    pub const fn stats_from_config(config: &FakerConfig) -> FakerStats {
        FakerStats {
            uploaded: config.initial_uploaded,
            downloaded: config.initial_downloaded,
            // Not known without the size of the torrent (see `restore_runtime`)
            ratio: 0.0,
            left: 0,
            torrent_completion: config.completion_percent.clamp(0.0, 100.0),
            seeders: 0,
            leechers: 0,
            seeders_known: false,
            leechers_known: false,
            state: FakerState::Stopped,
            is_idling: false,
            idling_reason: None,
            tracker_error: None,
            tracker_retry_attempt: 0,
            tracker_retry_at_ms: None,
            extra_trackers: Vec::new(),
            completion_due: false,
            session_uploaded: 0,
            session_downloaded: 0,
            session_ratio: 0.0,
            session_time: Duration::ZERO,
            elapsed_time: Duration::from_secs(config.initial_elapsed_secs),
            seeding_time: Duration::from_secs(config.initial_seeding_secs),
            current_upload_rate: 0.0,
            current_download_rate: 0.0,
            average_upload_rate: 0.0,
            average_download_rate: 0.0,
            upload_progress: 0.0,
            download_progress: 0.0,
            ratio_progress: 0.0,
            seed_time_progress: 0.0,
            effective_stop_at_ratio: config.stop_at_ratio,
            eta_ratio: None,
            eta_uploaded: None,
            eta_seed_time: None,
            eta_download_completion: None,
            upload_rate_history: Vec::new(),
            download_rate_history: Vec::new(),
            ratio_history: Vec::new(),
            history_timestamps: Vec::new(),
            last_announce: None,
            next_announce: None,
            announce_count: 0,
            stop_condition_met: false,
            post_stop_action: config.post_stop_action,
        }
    }

    pub const fn port(&self) -> u16 {
        self.config.port
    }

    pub const fn announce_count(&self) -> u32 {
        self.stats.announce_count
    }

    /// Borrow the current stats (no copy of the histories)
    pub const fn stats(&self) -> &FakerStats {
        &self.stats
    }

    /// Current state of the session
    pub const fn state(&self) -> FakerState {
        self.stats.state
    }

    /// Get torrent info
    pub const fn get_torrent(&self) -> &Arc<TorrentInfo> {
        &self.torrent
    }
}
