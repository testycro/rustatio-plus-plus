//! Change of the emulated client while a session runs: for the tracker, a peer leaves ("stopped"
//! with the old client) and another one arrives ("started" with the new one). The session itself
//! goes on: its state, its totals and its times do not start again.

use super::{
    log_info, log_warn, AnnouncePlan, AnnounceResponse, Arc, ClientConfig, FakerConfig, FakerError,
    FakerState, RatioFaker, Result, TrackerClient, TrackerEvent,
};

impl RatioFaker {
    /// The client these settings ask for, when it is not the one in use. A version left empty is
    /// the default one: naming it does not change the client.
    pub(super) fn replacing_client(&self, config: &FakerConfig) -> Option<ClientConfig> {
        if config.client_type == self.config.client_type
            && config.client_version == self.config.client_version
        {
            return None;
        }
        let wanted = ClientConfig::get(&config.client_type, config.client_version.clone());
        let current = self.tracker_client.client_config();
        (wanted.client_type != current.client_type || wanted.version != current.version)
            .then_some(wanted)
    }

    pub(super) fn replace_client(
        &mut self,
        client_config: ClientConfig,
        http_client: Option<reqwest::Client>,
    ) -> Result<()> {
        let name = |client: &ClientConfig| format!("{} {}", client.client_type, client.version);
        let change =
            format!("{} -> {}", name(self.tracker_client.client_config()), name(&client_config));
        let tracker_client = Arc::new(
            TrackerClient::new(client_config, http_client)
                .map_err(|e| FakerError::ConfigError(e.to_string()))?,
        );

        let paused = matches!(self.stats.state, FakerState::Paused);
        // A restored session that waits for its turn has announced nothing yet
        let running = match self.stats.state {
            FakerState::Running | FakerState::Idle => true,
            FakerState::Starting => !self.restore_pending,
            FakerState::Paused | FakerState::Stopping | FakerState::Stopped => false,
        };
        if (running || paused) && self.announced {
            // The totals told to the tracker are the ones of now
            self.settle();
            let plan = self.build_announce_plan(TrackerEvent::Stopped);
            self.left_clients.push(plan);
        }

        self.peer_id = tracker_client.client_config().generate_peer_id();
        self.key = ClientConfig::generate_key();
        self.tracker_client = tracker_client;
        // Maybe only the former client was refused
        self.allow_scrape();
        // Another peer for the tracker: its next announce is a "started"
        self.tracker_id = None;
        self.stats.last_announce = None;
        self.announced = false;

        if running {
            log_info!("Client changed while running: {} (stopped, then started)", change);
            // An answer still on its way is for the old client
            self.epoch += 1;
            self.client_hello = Some(self.epoch);
            self.stats.next_announce = None;
        } else if paused {
            log_info!("Client changed while paused: {} (stopped, started on resume)", change);
            self.stats.next_announce = None;
        }
        Ok(())
    }

    /// A new session takes the client as its definition is now: a client deleted while the torrent
    /// was stopped gives way to the default one, as after a restart of the application.
    pub(super) fn refresh_client(&mut self) {
        let wanted =
            ClientConfig::get(&self.config.client_type, self.config.client_version.clone());
        let current = self.tracker_client.client_config();
        if wanted.peer_id_prefix == current.peer_id_prefix
            && wanted.user_agent == current.user_agent
        {
            return;
        }
        log_info!("The client is now {} {}", wanted.client_type, wanted.version);
        self.peer_id = wanted.generate_peer_id();
        self.key = ClientConfig::generate_key();
        self.tracker_client = Arc::new(self.tracker_client.impersonating(wanted));
        self.tracker_id = None;
    }

    /// The "started" of the new client is on its way or about to be sent: no other announce.
    pub(super) fn client_hello_pending(&self) -> bool {
        self.client_hello == Some(self.epoch)
    }

    /// Announces of a client change are waiting to be sent.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn client_change_pending(&self) -> bool {
        !self.left_clients.is_empty() || self.client_hello_pending()
    }

    pub(super) fn take_left_clients(&mut self) -> Vec<AnnouncePlan> {
        std::mem::take(&mut self.left_clients)
    }

    /// The new client says "started" whatever the answer: the tracker forgets the old one by itself.
    pub(super) fn apply_left_client_result(&mut self, result: Result<AnnounceResponse>) {
        match result {
            Ok(_) => self.stats.announce_count += 1,
            Err(e) => {
                log_warn!("Stop announce of the previous client failed: {}", e);
            }
        }
    }

    /// The "started" of the new client, unless the session was stopped, paused or started since.
    pub(super) fn begin_client_hello(&mut self) -> Option<AnnouncePlan> {
        self.client_hello_pending().then(|| self.build_announce_plan(TrackerEvent::Started))
    }

    pub(super) fn apply_client_hello(&mut self, result: Result<AnnounceResponse>) {
        self.client_hello = None;
        self.apply_start_result(result);
    }

    /// Sends the announces of a client changed by [`Self::update_config`], if there are any.
    pub async fn announce_client_change(&mut self) {
        for plan in self.take_left_clients() {
            let result = plan.execute().await;
            self.apply_left_client_result(result);
        }
        if let Some(plan) = self.begin_client_hello() {
            let result = plan.execute().await;
            self.apply_client_hello(result);
        }
    }
}
