//! Network settings shared by the instances: proxy, peer sharing and the peer listener.

use super::{
    AppState, Arc, BTreeSet, FakerState, PeerListenerHandle, PeerListenerStatus, PeerSharing,
    ProxySettings, RatioFakerHandle,
};

impl AppState {
    pub async fn peer_sharing(&self) -> PeerSharing {
        *self.peer_sharing.read().await
    }

    /// Save the peer sharing options (PEX, DHT) and apply them at once.
    pub async fn set_peer_sharing(&self, sharing: PeerSharing) -> Result<(), String> {
        let sharing = sharing.normalized();
        let previous = std::mem::replace(&mut *self.peer_sharing.write().await, sharing);
        if let Err(err) = self.save_state().await {
            *self.peer_sharing.write().await = previous;
            return Err(err);
        }
        let listener = self.peer_listener.read().await.clone();
        if let Some(listener) = listener {
            listener.lock().await.set_sharing(sharing);
        }
        Ok(())
    }

    pub async fn attach_peer_listener(&self, listener: PeerListenerHandle) {
        listener.lock().await.set_sharing(self.peer_sharing().await);
        *self.peer_listener.write().await = Some(listener);
        self.refresh_peer_listener_port().await;
    }

    pub async fn set_peer_listener_status(&self, status: PeerListenerStatus) {
        *self.peer_listener_status.write().await = status;
    }

    pub async fn peer_listener_status(&self) -> PeerListenerStatus {
        self.peer_listener_status.read().await.clone()
    }

    /// Shared HTTP client used for tracker traffic (proxy-aware).
    pub async fn http_client(&self) -> rustatio_core::reqwest::Client {
        self.http_client.read().await.clone()
    }

    /// Current proxy settings (defaults to disabled when unset).
    pub async fn proxy_settings(&self) -> ProxySettings {
        self.proxy_settings.read().await.clone().unwrap_or_default()
    }

    /// Validate, persist and apply new proxy settings to the shared client and
    /// all instances.
    pub async fn set_proxy_settings(&self, settings: ProxySettings) -> Result<(), String> {
        settings.validate()?;

        let proxy = settings.is_configured().then_some(&settings);
        let client = rustatio_core::proxy::build_client(proxy)?;

        // Persist first: if saving fails nothing is applied and the previous
        // settings stay active.
        let previous = self.proxy_settings.write().await.replace(settings);
        if let Err(err) = self.save_state().await {
            *self.proxy_settings.write().await = previous;
            return Err(err);
        }

        rustatio_core::proxy::set_in_use(&self.proxy_settings().await);
        *self.http_client.write().await = client.clone();
        self.apply_http_client(client).await;

        Ok(())
    }

    pub(super) async fn apply_http_client(&self, client: rustatio_core::reqwest::Client) {
        let fakers: Vec<Arc<RatioFakerHandle>> = {
            let instances = self.fakers.read().await;
            instances.values().map(|instance| Arc::clone(&instance.faker)).collect()
        };

        for faker in fakers {
            if let Err(err) = faker.set_http_client(Some(client.clone())).await {
                log::warn!("Failed to apply proxy settings to an instance: {err}");
            }
        }
    }

    pub(super) async fn desired_peer_port_from_instances(&self) -> Result<Option<u16>, String> {
        let fakers = self.fakers.read().await;
        let mut ports = BTreeSet::new();

        for instance in fakers.values() {
            let state = instance.faker.stats_snapshot().state;
            if matches!(state, FakerState::Starting | FakerState::Running | FakerState::Paused) {
                ports.insert(instance.config.port);
            }
        }

        match ports.len() {
            0 => Ok(None),
            1 => Ok(ports.iter().next().copied()),
            _ => Err(format!(
                "multiple active peer ports configured: {}",
                ports.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")
            )),
        }
    }

    pub async fn refresh_peer_listener_port(&self) {
        let listener = self.peer_listener.read().await.clone();
        let Some(listener) = listener else {
            return;
        };

        match self.desired_peer_port_from_instances().await {
            Ok(port) => {
                listener.lock().await.set_desired_port(port);
            }
            Err(err) => {
                log::warn!("Peer listener disabled: {err}");
                listener.lock().await.set_desired_port(None);
                let current = self.peer_listener_status().await;
                self.set_peer_listener_status(PeerListenerStatus {
                    enabled: true,
                    desired_port: None,
                    bound_port: None,
                    active_torrents: current.active_torrents,
                    last_error: Some(err),
                })
                .await;
            }
        }
    }
}
