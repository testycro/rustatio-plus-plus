//! Tracker errors: degraded mode, retries and their delays.

use super::{
    log_warn, Duration, FakerError, FakerState, FakerStats, Instant, RatioFaker, Result,
    TrackerError, TrackerErrorAction, TRACKER_RECOVERY_SCHEDULE_SECS, TRACKER_RETRY_SCHEDULE_SECS,
};

impl RatioFaker {
    pub(crate) fn current_timestamp_millis() -> u64 {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use std::time::{SystemTime, UNIX_EPOCH};
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
        }
        #[cfg(target_arch = "wasm32")]
        {
            js_sys::Date::now() as u64
        }
    }

    pub(super) fn tracker_error_is_retryable(message: &str) -> bool {
        message == "Tracker unavailable"
    }

    pub(super) fn tracker_retry_delay_secs(action: TrackerErrorAction, attempt: u32) -> u64 {
        let schedule: &[u64] = match action {
            TrackerErrorAction::Retry => &TRACKER_RETRY_SCHEDULE_SECS,
            TrackerErrorAction::Stop => &TRACKER_RECOVERY_SCHEDULE_SECS,
        };
        let idx = attempt.saturating_sub(1) as usize;
        schedule.get(idx).copied().unwrap_or_else(|| *schedule.last().unwrap_or(&30))
    }

    pub(super) fn arm_tracker_retry(&mut self) {
        self.stats.tracker_retry_attempt = self.stats.tracker_retry_attempt.saturating_add(1);
        let delay_secs = Self::tracker_retry_delay_secs(
            self.config.tracker_error_action,
            self.stats.tracker_retry_attempt,
        );
        self.stats.tracker_retry_at_ms =
            Some(Self::current_timestamp_millis().saturating_add(delay_secs.saturating_mul(1000)));
    }

    pub(super) const fn clear_tracker_retry(&mut self) {
        self.stats.tracker_retry_attempt = 0;
        self.stats.tracker_retry_at_ms = None;
    }

    pub(super) fn seed_tracker_retry_if_needed(&mut self) {
        if self.stats.tracker_retry_at_ms.is_none()
            && self.stats.tracker_error.as_deref().is_some_and(Self::tracker_error_is_retryable)
        {
            self.arm_tracker_retry();
        }
    }

    pub(super) fn tracker_retry_due(&self, now_ms: u64) -> bool {
        self.stats.tracker_retry_at_ms.is_some_and(|retry_at_ms| now_ms >= retry_at_ms)
    }

    pub(super) fn tracker_error_message(error: &TrackerError) -> String {
        let message = match error {
            TrackerError::TrackerFailure(reason) | TrackerError::InvalidResponse(reason) => {
                if Self::is_missing_torrent_message(reason) {
                    "Torrent not found on tracker"
                } else {
                    "Tracker unavailable"
                }
            }
            TrackerError::HttpError(_)
            | TrackerError::BencodeError(_)
            | TrackerError::UrlError(_)
            | TrackerError::ScrapeStatus(_) => "Tracker unavailable",
        };

        message.to_string()
    }

    pub(super) fn is_missing_torrent_message(message: &str) -> bool {
        let message = message.to_ascii_lowercase();
        message.contains("torrent not found")
            || message.contains("not registered")
            || message.contains("unregistered torrent")
            || message.contains("unknown torrent")
            || message.contains("torrent deleted")
            || message.contains("torrent does not exist")
    }

    pub(super) fn mark_tracker_degraded(&mut self, message: &str) {
        self.stats.tracker_error = Some(message.to_string());
        self.arm_tracker_retry();

        let delay_secs = Self::tracker_retry_delay_secs(
            self.config.tracker_error_action,
            self.stats.tracker_retry_attempt,
        );
        self.stats.next_announce = Some(Instant::now() + Duration::from_secs(delay_secs));
        self.stats.is_idling = false;
        self.stats.idling_reason = None;
        self.stats.current_upload_rate = 0.0;
        self.stats.current_download_rate = 0.0;
        log_warn!(
            "Tracker issue ({}): faker keeps running, announce retry #{} in {}s",
            message,
            self.stats.tracker_retry_attempt,
            delay_secs
        );
    }

    /// Original behaviour ([`TrackerErrorAction::Stop`]): the faker is stopped. A retryable error
    /// arms an automatic recovery (see `recover_tracker`), the others need a manual restart.
    pub(super) fn mark_tracker_invalid(&mut self, message: &str) {
        self.stats.tracker_error = Some(message.to_string());
        if Self::tracker_error_is_retryable(message) {
            self.arm_tracker_retry();
        } else {
            self.clear_tracker_retry();
        }
        self.stats.state = FakerState::Stopped;
        self.stats.is_idling = false;
        self.stats.idling_reason = None;
        self.stats.current_upload_rate = 0.0;
        self.stats.current_download_rate = 0.0;
        self.stats.next_announce = None;
        self.stats.last_announce = None;
        log_warn!("Stopping faker because tracker issue requires attention: {}", message);
    }

    pub(super) fn apply_tracker_error(&mut self, error: &FakerError) {
        if let FakerError::TrackerError(tracker_error) = error {
            let message = Self::tracker_error_message(tracker_error);
            match self.config.tracker_error_action {
                TrackerErrorAction::Retry => {
                    log_warn!("Tracker issue requires attention: {}", message);
                    self.mark_tracker_degraded(&message);
                }
                TrackerErrorAction::Stop => self.mark_tracker_invalid(&message),
            }
        }
    }

    pub(super) fn clear_tracker_error(&mut self) {
        self.stats.tracker_error = None;
        self.clear_tracker_retry();
    }

    pub fn tracker_retry_due_now(&self) -> bool {
        self.tracker_retry_due(Self::current_timestamp_millis())
    }

    pub fn can_retry_tracker(&self) -> bool {
        matches!(self.stats.state, FakerState::Stopped)
            && self.stats.tracker_error.as_deref().is_some_and(Self::tracker_error_is_retryable)
    }

    pub fn recover_tracker(&mut self) -> Result<()> {
        if !self.can_retry_tracker() {
            return Err(FakerError::InvalidState("tracker retry not available".to_string()));
        }

        self.epoch += 1;
        // The same session goes on: the automatic recovery is not a start. The time stopped by
        // the error does not count.
        let session = (
            self.stats.session_uploaded,
            self.stats.session_downloaded,
            self.stats.session_ratio,
            self.stats.session_time,
            self.stats.average_upload_rate,
            self.stats.average_download_rate,
        );
        self.reset_session_state_for_start(false);
        (
            self.stats.session_uploaded,
            self.stats.session_downloaded,
            self.stats.session_ratio,
            self.stats.session_time,
            self.stats.average_upload_rate,
            self.stats.average_download_rate,
        ) = session;
        self.rebase_timers_from_elapsed(Instant::now());
        // The session was counted until the error: it goes on from there
        self.session_base = self.stats.elapsed_time.saturating_sub(self.stats.session_time);
        Ok(())
    }

    /// Re-arm a session stopped by a tracker error and announce it (without this announce it
    /// would stay "starting")
    pub async fn recover_tracker_and_announce(&mut self) -> Result<FakerStats> {
        self.recover_tracker()?;
        let result = self.build_periodic_announce_plan().execute().await;
        self.apply_start_result(result);
        Ok(self.stats_snapshot())
    }
}
