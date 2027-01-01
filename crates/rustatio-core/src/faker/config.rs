//! Settings of a faker and the presets they come from.

use super::{
    client_definition, default_client_definition, ClientType, Deserialize, PostStopAction,
    Serialize, TrackerErrorAction,
};

/// Number of peers of a configuration that chose none: the one of the emulated client is asked.
pub const DEFAULT_NUM_WANT: u32 = 50;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FakerConfig {
    /// Upload rate in KB/s
    pub upload_rate: f64,

    /// Download rate in KB/s
    pub download_rate: f64,

    /// Port to announce
    pub port: u16,

    /// Sync announced port from the VPN forwarded port when available
    #[serde(default)]
    pub vpn_port_sync: bool,

    /// Client to emulate
    pub client_type: ClientType,

    /// Client version (optional, uses default if None)
    pub client_version: Option<String>,

    /// Initial uploaded amount in bytes
    pub initial_uploaded: u64,

    /// Initial downloaded amount in bytes
    pub initial_downloaded: u64,

    /// Initial elapsed (seed) time in seconds, restored from previous sessions
    #[serde(default)]
    pub initial_elapsed_secs: u64,

    /// Time already run with the whole torrent, in seconds, restored from previous sessions
    #[serde(default)]
    pub initial_seeding_secs: u64,

    /// Percentage already downloaded (0-100)
    pub completion_percent: f64,

    /// Number of peers to request
    pub num_want: u32,

    /// Enable randomization of rates
    #[serde(default = "default_randomize_rates")]
    pub randomize_rates: bool,

    /// Randomization range percentage (e.g., 20 means ±20%)
    #[serde(default = "default_random_range")]
    pub random_range_percent: f64,

    /// Enable randomization of the stop ratio target
    #[serde(default)]
    pub randomize_ratio: bool,

    /// Randomization range percentage for ratio (e.g., 10 means ±10%)
    #[serde(default = "default_random_ratio_range")]
    pub random_ratio_range_percent: f64,

    // Stop conditions
    /// Stop when ratio reaches this value (optional)
    pub stop_at_ratio: Option<f64>,

    /// Pre-computed effective ratio from frontend preview (skips re-randomization if provided)
    #[serde(default)]
    pub effective_stop_at_ratio: Option<f64>,

    /// Stop after uploading this many bytes (optional)
    pub stop_at_uploaded: Option<u64>,

    /// Stop after downloading this many bytes (optional)
    pub stop_at_downloaded: Option<u64>,

    /// Stop after seeding for this many seconds (optional)
    pub stop_at_seed_time: Option<u64>,

    /// Idle (0 KB/s upload) when there are no leechers - stays connected for bonus points (optional, default false)
    #[serde(default)]
    pub idle_when_no_leechers: bool,

    /// Idle (0 KB/s download) when there are no seeders - stays connected for bonus points (optional, default false)
    #[serde(default)]
    pub idle_when_no_seeders: bool,

    /// Interval in seconds between scrape requests for peer count updates (default: 60)
    #[serde(default = "default_scrape_interval")]
    pub scrape_interval: u64,

    /// Interval in seconds between scheduler stats updates (default: 5)
    #[serde(default = "default_update_interval_seconds")]
    pub update_interval_seconds: u64,

    // Progressive rate adjustment
    /// Enable progressive rate adjustment
    #[serde(default)]
    pub progressive_rates: bool,

    /// Target upload rate to reach (KB/s)
    pub target_upload_rate: Option<f64>,

    /// Target download rate to reach (KB/s)
    pub target_download_rate: Option<f64>,

    /// Time in seconds to reach target rates
    #[serde(default = "default_progressive_duration")]
    pub progressive_duration: u64,

    /// What to do when stop conditions are met
    #[serde(default)]
    pub post_stop_action: PostStopAction,

    /// When the limit deletes the instance: first put its torrent file of the watch folder in
    /// `archive_dir`
    #[serde(default)]
    pub archive_on_delete: bool,

    /// Absolute folder, outside the watch folder, for `archive_on_delete`
    #[serde(default)]
    pub archive_dir: Option<String>,

    /// When the limit deletes the instance: take its torrent file out of the watch folder. Left
    /// there, it is loaded again at the next start.
    #[serde(default = "crate::config::default_delete_torrent_file")]
    pub delete_torrent_file: bool,

    /// What to do when the tracker returns an error (default: keep running and retry)
    #[serde(default)]
    pub tracker_error_action: TrackerErrorAction,
}

/// UI-friendly preset settings format (matches frontend)
/// Uses human-readable units (GB, hours) and enabled flags for optional fields
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PresetSettings {
    pub upload_rate: Option<f64>,
    pub download_rate: Option<f64>,
    pub port: Option<u16>,
    pub vpn_port_sync: Option<bool>,
    pub selected_client: Option<ClientType>,
    pub selected_client_version: Option<String>,
    /// Follow the latest saved version of the client instead of `selected_client_version`
    /// (resolved by the interface when the preset is applied). Kept so that saved presets
    /// remember the choice.
    pub use_latest_client_version: Option<bool>,
    pub completion_percent: Option<f64>,
    pub randomize_rates: Option<bool>,
    pub random_range_percent: Option<f64>,
    pub randomize_ratio: Option<bool>,
    pub random_ratio_range_percent: Option<f64>,
    // Stop conditions with enabled flags
    pub stop_at_ratio_enabled: Option<bool>,
    pub stop_at_ratio: Option<f64>,
    pub stop_at_uploaded_enabled: Option<bool>,
    // The interface writes "GB" (camelCase alone would give "Gb", silently dropped); files saved
    // with the old name are still read
    #[serde(rename = "stopAtUploadedGB", alias = "stopAtUploadedGb")]
    pub stop_at_uploaded_gb: Option<f64>,
    pub stop_at_downloaded_enabled: Option<bool>,
    #[serde(rename = "stopAtDownloadedGB", alias = "stopAtDownloadedGb")]
    pub stop_at_downloaded_gb: Option<f64>,
    pub stop_at_seed_time_enabled: Option<bool>,
    pub stop_at_seed_time_hours: Option<f64>,
    pub idle_when_no_leechers: Option<bool>,
    pub idle_when_no_seeders: Option<bool>,
    pub update_interval_seconds: Option<u64>,
    /// Seconds between scrapes. Written by the interface; it was not part of this struct, so
    /// presets saved by the server lost it. A float, so that a decimal value never makes the
    /// whole preset unreadable.
    pub scrape_interval: Option<f64>,
    pub post_stop_action: Option<String>,
    pub archive_on_delete: Option<bool>,
    pub archive_dir: Option<String>,
    pub delete_torrent_file: Option<bool>,
    /// "retry" (default) or "stop"
    pub tracker_error_action: Option<String>,
    // Progressive rates
    pub progressive_rates_enabled: Option<bool>,
    pub target_upload_rate: Option<f64>,
    pub target_download_rate: Option<f64>,
    pub progressive_duration_hours: Option<f64>,
}

/// Client, version and port of a new instance:
/// - client and version: the client chosen in the preset with its version (the newest one unless
///   the preset pins a version that still exists); no client in the preset (or one that was
///   deleted): the default client and its default version, whatever the preset says about the
///   version;
/// - port: the port of the preset, else the port of that client, else 6881.
pub fn resolve_preset_client(p: &PresetSettings) -> (ClientType, Option<String>, u16) {
    let chosen = p.selected_client.as_ref().and_then(|client| client_definition(client.id()));
    let Some(definition) = chosen else {
        let (client, version, client_port) = default_client_settings();
        return (client, version, p.port.unwrap_or(client_port));
    };
    let pinned = p
        .selected_client_version
        .as_ref()
        .filter(|version| definition.versions.contains(version))
        .filter(|_| p.use_latest_client_version == Some(false));
    let version = pinned.cloned().or_else(|| newest_version(&definition.versions));
    let port = p.port.or(definition.default_port).unwrap_or(DEFAULT_PORT);
    (ClientType::new(definition.id), version, port)
}

/// Port used when neither the preset nor the client gives one.
const DEFAULT_PORT: u16 = 6881;

/// Default client, its default version (when it still lists it) and its port.
pub(super) fn default_client_settings() -> (ClientType, Option<String>, u16) {
    let definition = default_client_definition();
    let version = if definition.versions.contains(&definition.default_version) {
        Some(definition.default_version.clone())
    } else {
        definition.versions.first().cloned()
    };
    let port = definition.default_port.unwrap_or(DEFAULT_PORT);
    (ClientType::new(definition.id), version, port)
}

/// Newest version of a list, whatever its order (same comparison as the interface).
pub(super) fn newest_version(versions: &[String]) -> Option<String> {
    let parts = |version: &str| -> Vec<u64> {
        version.split(|c: char| !c.is_ascii_digit()).filter_map(|part| part.parse().ok()).collect()
    };
    versions.iter().max_by_key(|version| parts(version)).cloned()
}

impl FakerConfig {
    /// The same settings with the client, version and port of the default client: what a new
    /// instance gets when no preset chooses a client.
    #[must_use]
    pub fn with_default_client(mut self) -> Self {
        (self.client_type, self.client_version, self.port) = default_client_settings();
        self
    }
}

impl PresetSettings {
    /// The settings given here, under the names of [`FakerConfig`], for
    /// [`FakerConfig::with_changes`]: the settings that are not given are left as they are,
    /// where converting the preset (see the `From` conversion) gives them their default value.
    /// A stop condition is removed by its flag set to false.
    pub fn changes(&self) -> serde_json::Value {
        use serde_json::{json, Value};
        let mut changes = serde_json::Map::new();
        let mut set = |key: &str, value: Value| {
            changes.insert(key.to_string(), value);
        };
        let given = [
            ("upload_rate", self.upload_rate.map(Value::from)),
            ("download_rate", self.download_rate.map(Value::from)),
            ("port", self.port.map(Value::from)),
            ("vpn_port_sync", self.vpn_port_sync.map(Value::from)),
            ("completion_percent", self.completion_percent.map(Value::from)),
            ("randomize_rates", self.randomize_rates.map(Value::from)),
            ("random_range_percent", self.random_range_percent.map(Value::from)),
            ("randomize_ratio", self.randomize_ratio.map(Value::from)),
            ("random_ratio_range_percent", self.random_ratio_range_percent.map(Value::from)),
            ("idle_when_no_leechers", self.idle_when_no_leechers.map(Value::from)),
            ("idle_when_no_seeders", self.idle_when_no_seeders.map(Value::from)),
            ("update_interval_seconds", self.update_interval_seconds.map(Value::from)),
            ("archive_on_delete", self.archive_on_delete.map(Value::from)),
            ("archive_dir", self.archive_dir.clone().map(Value::from)),
            ("delete_torrent_file", self.delete_torrent_file.map(Value::from)),
            ("progressive_rates", self.progressive_rates_enabled.map(Value::from)),
            ("target_upload_rate", self.target_upload_rate.map(Value::from)),
            ("target_download_rate", self.target_download_rate.map(Value::from)),
        ];
        for (key, value) in given {
            if let Some(value) = value {
                set(key, value);
            }
        }

        // The client and its version together, as a preset gives them
        if self.selected_client.is_some() {
            let (client, version, _) = resolve_preset_client(self);
            set("client_type", json!(client));
            set("client_version", json!(version));
        }

        let gigabytes = |gb: f64| (gb * 1024.0 * 1024.0 * 1024.0) as u64;
        let stops = [
            ("stop_at_ratio", self.stop_at_ratio_enabled, self.stop_at_ratio.map(Value::from)),
            (
                "stop_at_uploaded",
                self.stop_at_uploaded_enabled,
                self.stop_at_uploaded_gb.map(|gb| Value::from(gigabytes(gb))),
            ),
            (
                "stop_at_downloaded",
                self.stop_at_downloaded_enabled,
                self.stop_at_downloaded_gb.map(|gb| Value::from(gigabytes(gb))),
            ),
            (
                "stop_at_seed_time",
                self.stop_at_seed_time_enabled,
                self.stop_at_seed_time_hours.map(|h| Value::from((h * 3600.0) as u64)),
            ),
        ];
        for (key, enabled, value) in stops {
            match (enabled, value) {
                (Some(false), _) => set(key, Value::Null),
                (_, Some(value)) => set(key, value),
                (Some(true) | None, None) => {}
            }
        }

        if let Some(seconds) =
            self.scrape_interval.filter(|seconds| seconds.is_finite() && *seconds >= 1.0)
        {
            set("scrape_interval", Value::from(seconds as u64));
        }
        if let Some(action) = &self.post_stop_action {
            let action = match action.as_str() {
                "stop_seeding" => PostStopAction::StopSeeding,
                "delete_instance" => PostStopAction::DeleteInstance,
                _ => PostStopAction::Idle,
            };
            set("post_stop_action", json!(action));
        }
        if let Some(action) = &self.tracker_error_action {
            let action =
                if action == "stop" { TrackerErrorAction::Stop } else { TrackerErrorAction::Retry };
            set("tracker_error_action", json!(action));
        }
        if let Some(hours) = self.progressive_duration_hours {
            set("progressive_duration", Value::from((hours * 3600.0) as u64));
        }
        Value::Object(changes)
    }
}

impl From<PresetSettings> for FakerConfig {
    fn from(p: PresetSettings) -> Self {
        let (client_type, client_version, port) = resolve_preset_client(&p);
        let stop_at_ratio =
            if p.stop_at_ratio_enabled.unwrap_or(false) { p.stop_at_ratio } else { None };

        let stop_at_uploaded = if p.stop_at_uploaded_enabled.unwrap_or(false) {
            p.stop_at_uploaded_gb.map(|gb| (gb * 1024.0 * 1024.0 * 1024.0) as u64)
        } else {
            None
        };

        let stop_at_downloaded = if p.stop_at_downloaded_enabled.unwrap_or(false) {
            p.stop_at_downloaded_gb.map(|gb| (gb * 1024.0 * 1024.0 * 1024.0) as u64)
        } else {
            None
        };

        let stop_at_seed_time = if p.stop_at_seed_time_enabled.unwrap_or(false) {
            p.stop_at_seed_time_hours.map(|h| (h * 3600.0) as u64)
        } else {
            None
        };

        Self {
            upload_rate: p.upload_rate.unwrap_or(50.0),
            download_rate: p.download_rate.unwrap_or(100.0),
            port,
            vpn_port_sync: p.vpn_port_sync.unwrap_or(false),
            client_type,
            client_version,
            initial_uploaded: 0,
            initial_downloaded: 0,
            initial_elapsed_secs: 0,
            initial_seeding_secs: 0,
            completion_percent: p.completion_percent.unwrap_or(100.0),
            num_want: DEFAULT_NUM_WANT,
            randomize_rates: p.randomize_rates.unwrap_or(true),
            random_range_percent: p.random_range_percent.unwrap_or(20.0),
            randomize_ratio: p.randomize_ratio.unwrap_or(false),
            random_ratio_range_percent: p.random_ratio_range_percent.unwrap_or(10.0),
            stop_at_ratio,
            effective_stop_at_ratio: None,
            stop_at_uploaded,
            stop_at_downloaded,
            stop_at_seed_time,
            idle_when_no_leechers: p.idle_when_no_leechers.unwrap_or(false),
            idle_when_no_seeders: p.idle_when_no_seeders.unwrap_or(false),
            scrape_interval: p
                .scrape_interval
                .filter(|seconds| seconds.is_finite() && *seconds >= 1.0)
                .map_or_else(default_scrape_interval, |seconds| seconds as u64),
            update_interval_seconds: p.update_interval_seconds.unwrap_or(5),
            post_stop_action: match p.post_stop_action.as_deref() {
                Some("stop_seeding") => PostStopAction::StopSeeding,
                Some("delete_instance") => PostStopAction::DeleteInstance,
                _ => PostStopAction::Idle,
            },
            archive_on_delete: p.archive_on_delete.unwrap_or(false),
            archive_dir: p.archive_dir,
            delete_torrent_file: p.delete_torrent_file.unwrap_or(true),
            tracker_error_action: match p.tracker_error_action.as_deref() {
                Some("stop") => TrackerErrorAction::Stop,
                _ => TrackerErrorAction::Retry,
            },
            progressive_rates: p.progressive_rates_enabled.unwrap_or(false),
            target_upload_rate: p.target_upload_rate,
            target_download_rate: p.target_download_rate,
            progressive_duration: (p.progressive_duration_hours.unwrap_or(1.0) * 3600.0) as u64,
        }
    }
}

const fn default_randomize_rates() -> bool {
    true
}

const fn default_progressive_duration() -> u64 {
    3600 // 1 hour
}

const fn default_random_range() -> f64 {
    20.0
}

const fn default_random_ratio_range() -> f64 {
    10.0
}

const fn default_scrape_interval() -> u64 {
    60 // 60 seconds
}

const fn default_update_interval_seconds() -> u64 {
    5
}

impl FakerConfig {
    /// This configuration with only the given fields replaced (a full configuration replaces
    /// everything). Whoever changes one setting thus never writes back an old copy of the others.
    ///
    /// # Errors
    /// When a field does not have the right type.
    pub fn with_changes(&self, changes: &serde_json::Value) -> serde_json::Result<Self> {
        let mut merged = serde_json::to_value(self)?;
        if let (Some(fields), Some(changes)) = (merged.as_object_mut(), changes.as_object()) {
            let changed = |key: &str| changes.contains_key(key);
            for (key, value) in changes {
                fields.insert(key.clone(), value.clone());
            }
            // With progressive rates a torrent ends on the target, not on the configured rate:
            // the target follows, otherwise the change of the rate would be undone
            if fields.get("progressive_rates").and_then(serde_json::Value::as_bool) == Some(true) {
                for (rate, target) in [
                    ("upload_rate", "target_upload_rate"),
                    ("download_rate", "target_download_rate"),
                ] {
                    if let (Some(value), false) = (changes.get(rate), changed(target)) {
                        fields.insert(target.to_string(), value.clone());
                    }
                }
            }
            // The version belongs to the previous client: another one never had it
            let client = serde_json::to_value(&self.client_type)?;
            if changes.get("client_type").is_some_and(|new| *new != client)
                && !changed("client_version")
            {
                fields.insert("client_version".to_string(), serde_json::Value::Null);
            }
            // The precomputed ratio belongs to the previous settings
            if !changed("effective_stop_at_ratio")
                && ["stop_at_ratio", "randomize_ratio", "random_ratio_range_percent"]
                    .into_iter()
                    .any(changed)
            {
                fields.insert("effective_stop_at_ratio".to_string(), serde_json::Value::Null);
            }
        }
        serde_json::from_value(merged)
    }
}

impl Default for FakerConfig {
    fn default() -> Self {
        Self {
            upload_rate: 50.0,    // 50 KB/s
            download_rate: 100.0, // 100 KB/s
            port: 6881,
            vpn_port_sync: false,
            client_type: ClientType::default(),
            client_version: None,
            initial_uploaded: 0,
            initial_downloaded: 0,
            initial_elapsed_secs: 0,
            initial_seeding_secs: 0,
            completion_percent: 0.0,
            num_want: DEFAULT_NUM_WANT,
            randomize_rates: true,
            random_range_percent: 20.0,
            randomize_ratio: false,
            random_ratio_range_percent: 10.0,
            stop_at_ratio: None,
            effective_stop_at_ratio: None,
            stop_at_uploaded: None,
            stop_at_downloaded: None,
            stop_at_seed_time: None,
            idle_when_no_leechers: false,
            idle_when_no_seeders: false,
            scrape_interval: 60,
            update_interval_seconds: 5,
            progressive_rates: false,
            target_upload_rate: None,
            target_download_rate: None,
            progressive_duration: 3600,
            post_stop_action: PostStopAction::Idle,
            archive_on_delete: false,
            archive_dir: None,
            delete_torrent_file: true,
            tracker_error_action: TrackerErrorAction::Retry,
        }
    }
}
