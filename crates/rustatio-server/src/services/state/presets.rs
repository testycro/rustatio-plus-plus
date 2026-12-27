//! Default configuration, presets and watch folder settings.

use super::{AppState, CustomPreset, DefaultPreset, FakerConfig, WatchSettings};

impl AppState {
    pub async fn get_default_config(&self) -> Option<FakerConfig> {
        self.default_config.read().await.clone()
    }

    pub async fn get_default_preset(&self) -> Option<DefaultPreset> {
        self.default_preset.read().await.clone()
    }

    pub async fn get_effective_default_config(&self) -> FakerConfig {
        // A default preset is resolved now, not when it was chosen: the client it falls back
        // on (the default client), its versions and its port may have changed since.
        let preset = self.default_preset.read().await.clone();
        let mut config = match preset {
            Some(preset) => FakerConfig::from(preset.settings),
            None => self.get_default_config().await.unwrap_or_else(|| {
                FakerConfig { vpn_port_sync: self.server_vpn_port_sync, ..FakerConfig::default() }
                    .with_default_client()
            }),
        };
        self.apply_forwarded_port_to_config(&mut config);
        config
    }

    pub async fn set_default_config(&self, config: Option<FakerConfig>) -> Result<(), String> {
        *self.default_config.write().await = config.clone();
        *self.default_preset.write().await = None;
        self.save_state().await
    }

    pub async fn set_default_preset(&self, preset: Option<DefaultPreset>) -> Result<(), String> {
        *self.default_preset.write().await = preset.clone();
        *self.default_config.write().await = preset.clone().map(|value| value.settings.into());
        self.save_state().await
    }

    pub async fn get_watch_settings_optional(&self) -> Option<WatchSettings> {
        self.watch_settings.read().await.clone()
    }

    pub async fn list_custom_presets(&self) -> Vec<CustomPreset> {
        self.custom_presets.read().await.clone()
    }

    pub async fn upsert_custom_preset(&self, preset: CustomPreset) -> Result<(), String> {
        let id = preset.id.clone();
        let name = preset.name.clone();
        let settings = preset.settings.clone();

        let mut presets = self.custom_presets.write().await;

        if let Some(existing) = presets.iter_mut().find(|item| item.id == preset.id) {
            *existing = preset;
        } else {
            presets.push(preset);
        }

        drop(presets);

        // The default preset is a copy of the custom preset it was made from. Keep it in sync, so
        // that the torrents added from now on (watch folder, manual) use the edited settings.
        let synced_config = {
            let mut default_preset = self.default_preset.write().await;
            default_preset.as_mut().filter(|default| default.id == id).map(|default| {
                default.name = name;
                default.settings = settings;
                FakerConfig::from(default.settings.clone())
            })
        };
        if let Some(config) = synced_config {
            *self.default_config.write().await = Some(config);
        }

        self.save_state().await
    }

    pub async fn delete_custom_preset(&self, id: &str) -> Result<(), String> {
        let mut presets = self.custom_presets.write().await;
        let original_len = presets.len();
        presets.retain(|preset| preset.id != id);
        let changed = presets.len() != original_len;
        drop(presets);

        if changed {
            self.save_state().await?;
        }

        Ok(())
    }

    pub async fn set_watch_settings(&self, settings: WatchSettings) -> Result<(), String> {
        *self.watch_settings.write().await = Some(settings.clone());
        self.save_state().await
    }
}
