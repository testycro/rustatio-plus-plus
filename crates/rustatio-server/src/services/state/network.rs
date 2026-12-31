//! Network settings shared by the instances: VPN forwarded port, proxy, peer sharing and the peer listener.

use super::{
    AppState, Arc, BTreeSet, FakerConfig, FakerState, Ordering, PeerListenerHandle,
    PeerListenerStatus, PeerSharing, ProxySettings, RatioFakerHandle,
};

impl AppState {
    pub fn current_forwarded_port(&self) -> Option<u16> {
        match self.forwarded_port.load(Ordering::Relaxed) {
            0 => None,
            port => Some(port),
        }
    }

    pub fn set_current_forwarded_port(&self, port: Option<u16>) {
        self.forwarded_port.store(port.unwrap_or(0), Ordering::Relaxed);
    }

    pub const fn vpn_port_sync_enabled(&self) -> bool {
        self.server_vpn_port_sync
    }

    /// Shared HTTP client used for tracker traffic (proxy-aware).
    pub async fn http_client(&self) -> reqwest::Client {
        self.http_client.read().await.clone()
    }

    /// Current proxy settings (defaults to disabled when unset).
    pub async fn proxy_settings(&self) -> ProxySettings {
        self.proxy_settings.read().await.clone().unwrap_or_default()
    }

    /// Validate, persist and apply new proxy settings to the shared client and
    /// all running instances.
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

    pub(super) async fn apply_http_client(&self, client: reqwest::Client) {
        let fakers: Vec<Arc<RatioFakerHandle>> = {
            let instances = self.instances.read().await;
            instances.values().map(|instance| Arc::clone(&instance.faker)).collect()
        };

        for faker in fakers {
            if let Err(err) = faker.set_http_client(Some(client.clone())).await {
                tracing::warn!("Failed to apply proxy settings to an instance: {err}");
            }
        }
    }

    pub async fn peer_listener_status(&self) -> PeerListenerStatus {
        self.peer_listener_status.read().await.clone()
    }

    pub async fn set_peer_listener_status(&self, status: PeerListenerStatus) {
        *self.peer_listener_status.write().await = status;
    }

    pub async fn attach_peer_listener(&self, listener: PeerListenerHandle) {
        listener.lock().await.set_sharing(self.peer_sharing().await);
        *self.peer_listener.write().await = Some(listener);
        self.refresh_peer_listener_port().await;
    }

    pub(super) async fn desired_peer_port_from_instances(&self) -> Result<Option<u16>, String> {
        let instances = self.instances.read().await;
        let mut manual_ports = BTreeSet::new();
        let mut has_synced_active = false;

        for instance in instances.values() {
            let state = instance.faker.state();
            if matches!(state, FakerState::Starting | FakerState::Running | FakerState::Paused) {
                if instance.config.vpn_port_sync {
                    has_synced_active = true;
                } else {
                    manual_ports.insert(instance.config.port);
                }
            }
        }

        if has_synced_active {
            if let Some(port) = self.current_forwarded_port() {
                if manual_ports.is_empty() {
                    return Ok(Some(port));
                }

                return Err(format!(
                    "multiple active peer ports configured: {}, {}",
                    port,
                    manual_ports.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")
                ));
            }
        }

        match manual_ports.len() {
            0 => Ok(None),
            1 => Ok(manual_ports.iter().next().copied()),
            _ => Err(format!(
                "multiple active peer ports configured: {}",
                manual_ports.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")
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
                tracing::warn!("Peer listener disabled: {err}");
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

    pub(super) fn apply_forwarded_port_to_config(&self, config: &mut FakerConfig) {
        if config.vpn_port_sync {
            if let Some(port) = self.current_forwarded_port() {
                config.port = port;
            }
        }
    }

    pub async fn apply_vpn_forwarded_port(&self, port: u16) -> Result<usize, String> {
        self.set_current_forwarded_port(Some(port));

        let mut instances = self.instances.write().await;
        let mut updated = Vec::new();

        for (id, instance) in instances.iter_mut() {
            if !instance.config.vpn_port_sync || instance.config.port == port {
                continue;
            }

            let mut config = instance.config.clone();
            config.port = port;

            let mut faker_config = config.clone();
            Self::apply_cumulative_totals(
                &mut faker_config,
                instance.cumulative_uploaded,
                instance.cumulative_downloaded,
            );

            let state = instance.faker.state();
            let is_running =
                matches!(state, FakerState::Starting | FakerState::Running | FakerState::Paused);

            if is_running {
                instance.faker.set_runtime_port(port).await;
            } else {
                let http_client = Some(self.http_client().await);
                if let Err(e) = instance.faker.update_config(faker_config, http_client).await {
                    // The other instances must take the new port all the same
                    tracing::warn!("Failed to update the synced port of instance {id}: {e}");
                    continue;
                }
            }

            instance.config = config;
            updated.push(id.clone());
        }

        drop(instances);
        self.refresh_peer_listener_port().await;
        self.emit_config_updates(&updated).await;

        Ok(updated.len())
    }
}
