//! Tracker announces and scrapes: requests, plans and the handling of their answers.

use super::{
    announce_interval, is_forgotten, log_debug, log_info, log_warn, AnnouncePlan, AnnounceRequest,
    AnnounceResponse, Arc, Completion, Duration, FakerError, FakerState, Instant, RatioFaker,
    Result, ScrapePlan, TrackerEvent, SCRAPE_RETRY_DELAY,
};

impl RatioFaker {
    pub(super) fn build_periodic_announce_plan(&mut self) -> AnnouncePlan {
        // "started" until an announce succeeds in this session: also after a restore (resume of
        // a paused torrent, retry), the tracker having received "stopped" at the shutdown
        if self.dropped_by_tracker(Instant::now()) {
            log_info!("No announce for long: the tracker has dropped this peer, it starts again");
            self.tracker_id = None;
            self.stats.last_announce = None;
        }
        let started = self.stats.announce_count == 0 || self.stats.last_announce.is_none();
        let event = if started {
            // The tracker first hears of this peer: "completed" is still to be said after it
            if self.completion == Completion::Sending {
                self.completion = Completion::Due;
            }
            TrackerEvent::Started
        } else if matches!(self.completion, Completion::Told | Completion::Announcing) {
            TrackerEvent::None
        } else {
            self.completion = Completion::Sending;
            TrackerEvent::Completed
        };
        self.build_announce_plan(event)
    }

    /// The last announce that succeeded is too old (long pause, tracker down for long).
    /// The download has just ended, but the tracker does not know this peer yet, or no longer:
    /// "completed" waits for the "started" that is about to be sent.
    pub(super) fn completed_must_wait(&mut self, now: Instant) -> bool {
        let wait = self.client_hello_pending()
            || self.stats.last_announce.is_none()
            || self.dropped_by_tracker(now);
        if wait {
            self.completion = Completion::Due;
        }
        wait
    }

    /// "completed", as soon as the download ends. A save made while the tracker answers keeps that
    /// it is still to be said.
    pub(super) fn begin_completed(&mut self) -> AnnouncePlan {
        self.completion = Completion::Announcing;
        self.build_announce_plan(TrackerEvent::Completed)
    }

    /// When the next announce is due after an answer: at once when "completed" is still to be said.
    pub(super) fn plan_next_announce(&mut self) {
        let now = Instant::now();
        let soon = self.completion == Completion::Due;
        self.stats.next_announce = Some(if soon { now } else { now + self.announce_interval });
    }

    pub(super) fn dropped_by_tracker(&self, now: Instant) -> bool {
        self.stats.last_announce.is_some_and(|last| {
            is_forgotten(now.saturating_duration_since(last), self.announce_interval)
        })
    }

    pub(super) fn build_announce_plan(&mut self, event: TrackerEvent) -> AnnouncePlan {
        self.announced = !matches!(event, TrackerEvent::Stopped);
        AnnouncePlan {
            tracker_client: Arc::clone(&self.tracker_client),
            tracker_url: self.torrent.get_tracker_url().to_string(),
            request: self.build_announce_request(event),
        }
    }

    /// Takes the peer counts of an announce. A count the tracker left out keeps its last value
    /// (some trackers only send the counts in scrapes): reading it as 0 would say the swarm is
    /// empty. While a count was never received, a scrape is asked at once.
    pub(super) const fn apply_announced_peer_counts(
        &mut self,
        seeders: Option<i64>,
        leechers: Option<i64>,
    ) {
        if let Some(seeders) = seeders {
            self.stats.seeders = seeders;
            self.stats.seeders_known = true;
        }
        if let Some(leechers) = leechers {
            self.stats.leechers = leechers;
            self.stats.leechers_known = true;
        }
        if !(self.stats.seeders_known && self.stats.leechers_known) {
            self.scrape_soon = true;
        }
    }

    /// The counts of an earlier session say nothing about the swarm now.
    pub(super) const fn forget_peer_counts(&mut self) {
        self.stats.seeders_known = false;
        self.stats.leechers_known = false;
        self.scrape_soon = false;
    }

    /// Forgets the errors of the former scrapes.
    pub(super) const fn allow_scrape(&mut self) {
        self.scrape_retry_at = None;
        self.scrape_refused = false;
    }

    pub(super) fn build_scrape_plan(&self) -> ScrapePlan {
        ScrapePlan {
            tracker_client: Arc::clone(&self.tracker_client),
            tracker_url: self.torrent.get_tracker_url().to_string(),
            info_hash: self.torrent.info_hash,
        }
    }

    /// Whether the torrent still has the tracker and the client asked by `plan`: what one refuses
    /// says nothing of another that replaced it meanwhile.
    pub(super) fn is_scraping(&self, plan: &ScrapePlan) -> bool {
        plan.tracker_url == self.torrent.get_tracker_url()
            && Arc::ptr_eq(&plan.tracker_client, &self.tracker_client)
    }

    pub(super) fn apply_scrape_result(
        &mut self,
        result: &Result<crate::protocol::ScrapeResponse>,
        now: Instant,
    ) {
        match result {
            Ok(scrape_response) => {
                // Stopped by a tracker error: its automatic recovery is still to come
                if !matches!(self.stats.state, FakerState::Stopped) {
                    self.clear_tracker_error();
                }
                self.stats.seeders = scrape_response.complete;
                self.stats.leechers = scrape_response.incomplete;
                self.stats.seeders_known = true;
                self.stats.leechers_known = true;
                self.last_scrape = now;
                self.allow_scrape();
                self.scrape_soon = false;
                log_debug!(
                    "Scrape updated peer counts: seeders={}, leechers={}",
                    scrape_response.complete,
                    scrape_response.incomplete
                );
            }
            Err(e) => {
                // A scrape only gives the peer counts: many trackers refuse or limit it while
                // their announces work. Whatever the tracker error action, it never stops the
                // faker; scraping waits a while, or for the next start when the tracker refuses
                // it, and the announces carry on.
                self.scrape_soon = false;
                if matches!(e, FakerError::TrackerError(e) if e.is_scrape_refusal()) {
                    self.scrape_refused = true;
                    log_warn!("Scrape refused, disabled until the next start: {}", e);
                    return;
                }
                log_warn!(
                    "Scrape failed, next one in {} min: {}",
                    SCRAPE_RETRY_DELAY.as_secs() / 60,
                    e
                );
                self.scrape_retry_at = Some(now + SCRAPE_RETRY_DELAY);
            }
        }
    }

    pub(super) fn apply_periodic_announce_result(&mut self, result: Result<AnnounceResponse>) {
        match result {
            Ok(response) => {
                self.clear_tracker_error();
                if self.completion == Completion::Sending {
                    self.completion = Completion::Told;
                }
                self.announce_interval = announce_interval(response.interval);
                if response.tracker_id.is_some() {
                    self.tracker_id = response.tracker_id;
                }
                self.known_peers = response.peers;
                self.apply_announced_peer_counts(response.complete, response.incomplete);
                self.stats.last_announce = Some(Instant::now());
                self.plan_next_announce();
                self.stats.announce_count += 1;

                log_info!(
                    "Periodic announce complete. Seeders: {}, Leechers: {}",
                    count_text(response.complete),
                    count_text(response.incomplete)
                );
            }
            Err(e) => {
                self.apply_tracker_error(&e);
                if matches!(self.stats.state, FakerState::Stopped) {
                    log_warn!("Periodic announce failed, stopping faker: {}", e);
                } else {
                    log_warn!("Periodic announce failed, will retry next cycle: {}", e);
                    if self.stats.tracker_error.is_none() {
                        self.stats.next_announce = Some(Instant::now() + Duration::from_secs(30));
                    }
                }
            }
        }
    }

    pub(super) fn build_announce_request(&self, event: TrackerEvent) -> AnnounceRequest {
        log_debug!(
            "Preparing announce: event={:?}, uploaded={}, downloaded={}, left={}",
            event,
            self.stats.uploaded,
            self.stats.downloaded,
            self.stats.left
        );

        // The setting left as it is: as many peers as the emulated client asks for
        let client = self.tracker_client.client_config();
        let num_want = if self.config.num_want == super::DEFAULT_NUM_WANT {
            client.num_want
        } else {
            self.config.num_want
        };

        AnnounceRequest {
            info_hash: self.torrent.info_hash,
            peer_id: self.peer_id.clone(),
            port: self.config.port,
            uploaded: self.stats.uploaded,
            downloaded: self.stats.downloaded,
            left: self.stats.left,
            compact: client.supports_compact,
            no_peer_id: false,
            event,
            ip: None,
            numwant: Some(num_want),
            key: Some(self.key.clone()),
            tracker_id: self.tracker_id.clone(),
        }
    }

    /// Scrape the tracker for stats
    pub async fn scrape(&self) -> Result<crate::protocol::ScrapeResponse> {
        let plan = self.build_scrape_plan();
        let response = plan.execute().await?;
        log_info!(
            "Scrape complete. Seeders: {}, Leechers: {}, Downloaded: {}",
            response.complete,
            response.incomplete,
            response.downloaded
        );
        Ok(response)
    }
}

/// A peer count for the logs: "?" when the tracker did not send it.
pub(super) fn count_text(count: Option<i64>) -> String {
    count.map_or_else(|| "?".to_string(), |count| count.to_string())
}
