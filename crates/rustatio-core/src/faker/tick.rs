//! One step of the simulation: rates, transfer, idling, progress, ETA and stop conditions.

use super::{
    log_debug, log_info, log_trace, ratio, secs_to_ratio, Duration, FakerConfig, FakerState,
    FakerStats, Instant, PostStopAction, RatioFaker, RngExt, TickInputs, UpdateOutcome,
    HISTORY_LEN,
};

impl RatioFaker {
    pub(super) fn tick(&mut self, now: Instant) -> UpdateOutcome {
        let elapsed = now.duration_since(self.last_update);
        self.last_update = now;

        if self.stats.tracker_error.is_some() {
            self.stats.current_upload_rate = 0.0;
            self.stats.current_download_rate = 0.0;
            // Stopped by the tracker error (TrackerErrorAction::Stop): nothing runs, no seed time
            // and no announce until `recover_tracker` or a manual start
            if matches!(self.stats.state, FakerState::Stopped) {
                return UpdateOutcome {
                    completed: false,
                    stop: false,
                    scrape_due: false,
                    announce_due: false,
                };
            }
            let inputs = self.build_tick_inputs(elapsed);
            Self::apply_derived_updates(&mut self.stats, now, &inputs);
            let announce_due = self.stats.next_announce.is_none_or(|next| now >= next);
            return UpdateOutcome {
                completed: false,
                stop: false,
                scrape_due: false,
                announce_due,
            };
        }

        if self.check_stop_conditions(&self.stats) {
            self.stats.current_upload_rate = 0.0;
            self.stats.current_download_rate = 0.0;
            return UpdateOutcome {
                completed: false,
                stop: true,
                scrape_due: false,
                announce_due: false,
            };
        }

        let inputs = self.build_tick_inputs(elapsed);
        let (base_upload_rate, base_download_rate) = self.calc_base_rates(&inputs);
        let (upload_rate, download_rate) =
            self.apply_randomized_rates(base_upload_rate, base_download_rate, inputs.left);
        let (mut upload_rate, mut download_rate, is_idling, idling_reason) =
            Self::apply_idling_rules(&inputs, upload_rate, download_rate);

        // Preserve idling state if stop condition was met with post_stop_action=Idle
        let (is_idling, idling_reason) = if self.stats.stop_condition_met
            && self.config.post_stop_action == PostStopAction::Idle
        {
            upload_rate = 0.0;
            download_rate = 0.0;
            (true, Some("stop_condition_met".to_string()))
        } else {
            (is_idling, idling_reason)
        };

        self.stats.is_idling = is_idling;
        self.stats.idling_reason = idling_reason;

        let completed = Self::apply_rate_and_transfer_updates(
            &mut self.stats,
            upload_rate,
            download_rate,
            inputs.elapsed,
        );

        Self::apply_derived_updates(&mut self.stats, now, &inputs);

        self.compute_tick_outcome(&self.stats, now, &inputs, completed)
    }

    pub(super) fn build_tick_inputs(&self, elapsed: Duration) -> TickInputs {
        let stats = &self.stats;
        let elapsed_secs = stats.elapsed_time.saturating_sub(self.session_base).as_secs();

        TickInputs {
            elapsed,
            elapsed_secs,
            left: stats.left,
            seeders: stats.seeders_known.then_some(stats.seeders),
            leechers: stats.leechers_known.then_some(stats.leechers),
            announce_count: stats.announce_count,
            torrent_size: self.torrent.total_size,
            start_time: self.start_time,
            elapsed_offset: self.elapsed_offset,
            session_base: self.session_base,
            config: self.config.clone(),
        }
    }

    pub(super) fn calc_base_rates(&self, inputs: &TickInputs) -> (f64, f64) {
        let config = &inputs.config;
        let rate = |start: f64, target: Option<f64>| {
            if !config.progressive_rates {
                return start;
            }
            let target = target.unwrap_or(start);
            self.calculate_progressive_rate(
                Self::ramp_start(start, target),
                target,
                inputs.elapsed_secs,
                config.progressive_duration,
            )
        };

        (
            rate(config.upload_rate, config.target_upload_rate),
            rate(config.download_rate, config.target_download_rate),
        )
    }

    /// A target equal to the configured rate means "climb to this rate": start from half of it,
    /// so the configured rate stays the one that rules and screens show.
    pub(super) fn ramp_start(rate: f64, target: f64) -> f64 {
        if (target - rate).abs() < f64::EPSILON {
            rate * 0.5
        } else {
            rate
        }
    }

    pub(super) fn apply_randomized_rates(
        &self,
        base_upload_rate: f64,
        base_download_rate: f64,
        left: u64,
    ) -> (f64, f64) {
        let upload_rate = self.apply_randomization(base_upload_rate);
        let download_rate =
            if left == 0 { 0.0 } else { self.apply_randomization(base_download_rate) };

        (upload_rate, download_rate)
    }

    pub(super) fn apply_idling_rules(
        inputs: &TickInputs,
        upload_rate: f64,
        download_rate: f64,
    ) -> (f64, f64, bool, Option<String>) {
        let mut upload = upload_rate;
        let mut download = download_rate;
        let mut is_idling = false;
        let mut idling_reason = None;

        let config = &inputs.config;

        // An unknown count (`None`) is not 0: the tracker did not send it yet
        if config.idle_when_no_leechers && inputs.leechers == Some(0) {
            log_debug!(
                "Idling: no leechers to upload to (announce_count={})",
                inputs.announce_count
            );
            upload = 0.0;
            is_idling = true;
            idling_reason = Some("no_leechers".to_string());
        }

        if config.idle_when_no_seeders && inputs.seeders == Some(0) && inputs.left > 0 {
            log_debug!(
                "Idling: no seeders to download from (left={}, announce_count={})",
                inputs.left,
                inputs.announce_count
            );
            download = 0.0;
            if !is_idling {
                is_idling = true;
                idling_reason = Some("no_seeders".to_string());
            }
        }

        (upload, download, is_idling, idling_reason)
    }

    pub(super) fn apply_rate_and_transfer_updates(
        stats: &mut FakerStats,
        upload_rate: f64,
        download_rate: f64,
        elapsed: Duration,
    ) -> bool {
        Self::update_rate_stats(stats, upload_rate, download_rate);

        let upload_delta = (upload_rate * 1024.0 * elapsed.as_secs_f64()) as u64;
        let download_delta = (download_rate * 1024.0 * elapsed.as_secs_f64()) as u64;

        log_trace!(
            "Update: elapsed={:.2}s, upload_rate={:.2} KB/s, download_rate={:.2} KB/s, upload_delta={} bytes",
            elapsed.as_secs_f64(),
            upload_rate,
            download_rate,
            upload_delta
        );

        Self::update_transfer_stats(stats, upload_delta, download_delta)
    }

    pub(super) fn apply_derived_updates(stats: &mut FakerStats, now: Instant, inputs: &TickInputs) {
        // Seeding only if the torrent was whole when the step began: the step that ends the
        // download was spent downloading. Counted before the progress, which is computed on it.
        if inputs.left == 0 {
            let elapsed = inputs.elapsed_offset + now.duration_since(inputs.start_time);
            stats.seeding_time += elapsed.saturating_sub(stats.elapsed_time);
        }
        Self::update_derived_stats_with_size(
            stats,
            now,
            inputs.torrent_size,
            &inputs.config,
            inputs.start_time,
            inputs.elapsed_offset,
            inputs.session_base,
        );
    }

    pub(super) fn compute_tick_outcome(
        &self,
        stats: &FakerStats,
        now: Instant,
        inputs: &TickInputs,
        completed: bool,
    ) -> UpdateOutcome {
        let stop = self.check_stop_conditions(stats);

        let scrape_due = !self.scrape_refused
            && self.scrape_retry_at.is_none_or(|retry_at| now >= retry_at)
            && (self.scrape_soon
                || now.duration_since(self.last_scrape).as_secs() >= inputs.config.scrape_interval)
            && crate::protocol::supports_scrape(self.torrent.get_tracker_url());

        let announce_due = stats.next_announce.is_some_and(|next_announce| now >= next_announce);

        UpdateOutcome { completed, stop, scrape_due, announce_due }
    }

    /// Apply randomization to a rate if enabled
    pub(super) fn apply_randomization(&self, base_rate: f64) -> f64 {
        if self.config.randomize_rates {
            let mut rng = rand::rng();
            let range = self.config.random_range_percent / 100.0;
            let variation = 1.0 + rng.random::<f64>().mul_add(range * 2.0, -range);
            base_rate * variation
        } else {
            base_rate
        }
    }

    /// Update rate statistics and history
    pub(super) fn update_rate_stats(stats: &mut FakerStats, upload_rate: f64, download_rate: f64) {
        stats.current_upload_rate = upload_rate;
        stats.current_download_rate = download_rate;

        // Record timestamp for this data point (Unix millis)
        let timestamp = Self::current_timestamp_millis();
        Self::add_to_history(&mut stats.history_timestamps, timestamp);

        Self::add_to_history(&mut stats.upload_rate_history, upload_rate);
        Self::add_to_history(&mut stats.download_rate_history, download_rate);
    }

    /// Update transfer stats (uploaded, downloaded, left). Returns true if just completed.
    #[allow(clippy::unused_self)]
    pub(super) fn update_transfer_stats(
        stats: &mut FakerStats,
        upload_delta: u64,
        download_delta: u64,
    ) -> bool {
        stats.uploaded += upload_delta;
        stats.session_uploaded += upload_delta;

        if stats.left > 0 {
            let actual_download = download_delta.min(stats.left);
            stats.downloaded += actual_download;
            stats.session_downloaded += actual_download;
            stats.left = stats.left.saturating_sub(actual_download);

            stats.left == 0
        } else {
            false
        }
    }

    /// Update derived statistics (ratio, elapsed time, average rates, progress)
    #[allow(clippy::too_many_arguments)]
    pub(super) fn update_derived_stats_with_size(
        stats: &mut FakerStats,
        now: Instant,
        torrent_size: u64,
        config: &FakerConfig,
        start_time: Instant,
        elapsed_offset: Duration,
        session_base: Duration,
    ) {
        // Cumulative ratio (for display in Total Stats)
        let completed = torrent_size.saturating_sub(stats.left);
        let current_ratio = ratio(stats.uploaded, completed);
        stats.ratio = current_ratio;
        Self::add_to_history(&mut stats.ratio_history, current_ratio);

        // Session ratio: the uploads of the session over the same bytes
        stats.session_ratio = ratio(stats.session_uploaded, completed);

        stats.elapsed_time = elapsed_offset + now.duration_since(start_time);

        // Torrent completion percentage
        stats.torrent_completion = if torrent_size > 0 {
            ((torrent_size - stats.left) as f64 / torrent_size as f64) * 100.0
        } else {
            100.0
        };

        stats.session_time = stats.elapsed_time.saturating_sub(session_base);
        let session_secs = stats.session_time.as_secs_f64();
        if session_secs > 0.0 {
            stats.average_upload_rate = (stats.session_uploaded as f64 / 1024.0) / session_secs;
            stats.average_download_rate = (stats.session_downloaded as f64 / 1024.0) / session_secs;
        }

        Self::update_progress_and_eta_with_size(stats, config, torrent_size);
    }

    /// Add a value to a history vec, keeping only the last [`HISTORY_LEN`] items
    pub(super) fn add_to_history<T>(history: &mut Vec<T>, value: T) {
        if history.len() >= HISTORY_LEN {
            history.drain(..=history.len() - HISTORY_LEN);
        }
        history.push(value);
    }

    /// Get current timestamp in milliseconds (cross-platform)
    /// A torrent held idle by a stop condition goes on when the new settings no longer stop it
    /// (limit raised or removed). Until then it would stay idle for good.
    pub(super) fn release_lifted_limit(&mut self) {
        let active = !matches!(self.stats.state, FakerState::Stopped | FakerState::Stopping);
        if !active || !self.stats.stop_condition_met {
            return;
        }
        let holds = self.config.post_stop_action == PostStopAction::Idle;
        if holds && Self::limit_reached(&self.config, &self.stats) {
            return;
        }
        // Lifted, or no longer held: the next update applies the new action
        log_info!("The torrent is no longer held by its stop condition");
        self.stats.stop_condition_met = false;
        if self.stats.idling_reason.as_deref() == Some("stop_condition_met") {
            self.stats.is_idling = false;
            self.stats.idling_reason = None;
        }
    }

    pub(super) fn limit_reached(config: &FakerConfig, stats: &FakerStats) -> bool {
        config.stop_at_ratio.is_some_and(|target| stats.ratio >= target - 0.001)
            || config.stop_at_uploaded.is_some_and(|target| stats.uploaded >= target)
            || config.stop_at_downloaded.is_some_and(|target| stats.downloaded >= target)
            || config.stop_at_seed_time.is_some_and(|target| stats.seeding_time.as_secs() >= target)
    }

    pub(super) fn check_stop_conditions(&self, stats: &FakerStats) -> bool {
        // Don't re-trigger if already met
        if stats.stop_condition_met {
            return false;
        }

        // Check ratio target (cumulative across all sessions)
        if let Some(target_ratio) = self.config.stop_at_ratio {
            if stats.ratio >= target_ratio - 0.001 {
                log_info!(
                    "Target ratio reached: {:.3} >= {:.3} (cumulative)",
                    stats.ratio,
                    target_ratio
                );
                return true;
            }
        }

        // Check uploaded target (cumulative across all sessions)
        if let Some(target_uploaded) = self.config.stop_at_uploaded {
            if stats.uploaded >= target_uploaded {
                log_info!(
                    "Target uploaded reached: {} >= {} bytes (cumulative)",
                    stats.uploaded,
                    target_uploaded
                );
                return true;
            }
        }

        // Check downloaded target (cumulative across all sessions)
        if let Some(target_downloaded) = self.config.stop_at_downloaded {
            if stats.downloaded >= target_downloaded {
                log_info!(
                    "Target downloaded reached: {} >= {} bytes (cumulative)",
                    stats.downloaded,
                    target_downloaded
                );
                return true;
            }
        }

        // Check seed time target: the time run with the whole torrent, across all sessions
        if let Some(target_seed_time) = self.config.stop_at_seed_time {
            if stats.seeding_time.as_secs() >= target_seed_time {
                log_info!(
                    "Target seed time reached: {}s >= {}s",
                    stats.seeding_time.as_secs(),
                    target_seed_time
                );
                return true;
            }
        }

        false
    }

    /// Calculate progressive rate (linear interpolation)
    #[allow(clippy::unused_self)]
    pub(super) fn calculate_progressive_rate(
        &self,
        start_rate: f64,
        target_rate: f64,
        elapsed_secs: u64,
        duration_secs: u64,
    ) -> f64 {
        if elapsed_secs >= duration_secs {
            return target_rate;
        }

        let progress = elapsed_secs as f64 / duration_secs as f64;
        (target_rate - start_rate).mul_add(progress, start_rate)
    }

    /// Update progress percentages and ETAs
    pub(super) fn update_progress_and_eta_with_size(
        stats: &mut FakerStats,
        config: &FakerConfig,
        torrent_size: u64,
    ) {
        // The limits stop on the totals, and so do their progress and time left: the session only
        // gives the average rates
        // Upload progress
        if let Some(target) = config.stop_at_uploaded {
            stats.upload_progress = ((stats.uploaded as f64 / target as f64) * 100.0).min(100.0);

            // Calculate ETA
            if stats.average_upload_rate > 0.0 {
                let remaining = target.saturating_sub(stats.uploaded);
                let eta_secs = (remaining as f64 / 1024.0) / stats.average_upload_rate;
                stats.eta_uploaded = Duration::try_from_secs_f64(eta_secs).ok();
            }
        } else {
            stats.upload_progress = 0.0;
            stats.eta_uploaded = None;
        }

        // Download progress
        if let Some(target) = config.stop_at_downloaded {
            stats.download_progress =
                ((stats.downloaded as f64 / target as f64) * 100.0).min(100.0);
        } else {
            stats.download_progress = 0.0;
        }

        // Ratio progress (use cumulative ratio for progress tracking)
        if let Some(target_ratio) = config.stop_at_ratio {
            stats.ratio_progress = ((stats.ratio / target_ratio) * 100.0).min(100.0);

            // Calculate ETA for ratio (based on cumulative stats)
            let up = stats.average_upload_rate * 1024.0;
            let down = stats.average_download_rate * 1024.0;
            if up > 0.0 && torrent_size > 0 {
                stats.eta_ratio = secs_to_ratio(target_ratio, stats, torrent_size, up, down)
                    .and_then(|secs| Duration::try_from_secs_f64(secs).ok());
            }
        } else {
            stats.ratio_progress = 0.0;
            stats.eta_ratio = None;
        }

        // Seed time progress: only the time with the whole torrent counts, so nothing is counted
        // down while it downloads
        if let Some(target_time) = config.stop_at_seed_time {
            let seeded = stats.seeding_time.as_secs();
            stats.seed_time_progress = if target_time == 0 {
                100.0
            } else {
                ((seeded as f64 / target_time as f64) * 100.0).min(100.0)
            };

            stats.eta_seed_time =
                (stats.left == 0).then(|| Duration::from_secs(target_time.saturating_sub(seeded)));
        } else {
            stats.seed_time_progress = 0.0;
            stats.eta_seed_time = None;
        }

        // Download completion ETA (time until torrent fully downloaded)
        if stats.left > 0 && stats.average_download_rate > 0.0 {
            let eta_secs = (stats.left as f64 / 1024.0) / stats.average_download_rate;
            stats.eta_download_completion = Duration::try_from_secs_f64(eta_secs).ok();
        } else {
            stats.eta_download_completion = None;
        }
    }
}
