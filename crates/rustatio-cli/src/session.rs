//! Session persistence for rustatio-cli
//!
//! Sessions allow users to save and restore faking progress across restarts.
//! Session files are stored as JSON in the sessions directory.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Session data that persists across restarts
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    /// Session format version
    pub version: u32,

    /// Info hash of the torrent (hex string)
    pub info_hash: String,

    /// Torrent name for display
    pub torrent_name: String,

    /// Path to the torrent file (for resuming)
    pub torrent_path: String,

    /// Torrent total size in bytes
    #[serde(default)]
    pub torrent_size: u64,

    /// Client type used
    pub client: String,

    /// Client version
    pub client_version: Option<String>,

    /// Total uploaded bytes (cumulative across all sessions)
    pub uploaded: u64,

    /// Total downloaded bytes (cumulative)
    pub downloaded: u64,

    /// Upload rate (KB/s)
    pub upload_rate: f64,

    /// Download rate (KB/s)
    pub download_rate: f64,

    /// Port used
    pub port: u16,

    /// Completion percentage
    pub completion_percent: f64,

    /// Total time spent faking (seconds)
    pub total_seed_time_secs: u64,

    /// Total time run with the whole torrent (seconds). Absent from the sessions of older
    /// versions: see [`Session::seeding_secs`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_seeding_secs: Option<u64>,

    /// When the session was created
    pub created_at: DateTime<Utc>,

    /// When the session was last updated
    pub updated_at: DateTime<Utc>,

    /// Target ratio (if set)
    pub stop_at_ratio: Option<f64>,

    /// Target uploaded GB (if set)
    pub stop_at_uploaded_gb: Option<f64>,

    /// The other options of the run, so that `resume` runs it the same way (sessions saved by
    /// older versions get the defaults)
    #[serde(default)]
    pub options: RunOptions,

    /// The file given with `--config`: it may define the client of the session
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_path: Option<String>,
}

/// Options of a run that `resume` restores: stop conditions, idling, randomization, progressive
/// rates and the action at the stop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunOptions {
    pub stop_downloaded: Option<f64>,
    pub stop_time: Option<f64>,
    pub idle_when_no_leechers: bool,
    pub idle_when_no_seeders: bool,
    pub post_stop_action: crate::cli::PostStopActionArg,
    pub no_randomize: bool,
    pub random_range: f64,
    pub randomize_ratio: bool,
    pub random_ratio_range: f64,
    pub progressive: bool,
    pub target_upload: Option<f64>,
    pub target_download: Option<f64>,
    pub progressive_duration: f64,
    /// The trackers given instead of those of the torrent
    pub trackers: Vec<String>,
    pub tracker_error_action: crate::cli::TrackerErrorActionArg,
    pub scrape_interval: u64,
    /// The run went through a proxy. Its URL is not saved: it may hold a password.
    pub proxied: bool,
}

/// The defaults of the command line.
impl Default for RunOptions {
    fn default() -> Self {
        Self {
            stop_downloaded: None,
            stop_time: None,
            idle_when_no_leechers: false,
            idle_when_no_seeders: false,
            post_stop_action: crate::cli::PostStopActionArg::Idle,
            no_randomize: false,
            random_range: 20.0,
            randomize_ratio: false,
            random_ratio_range: 10.0,
            progressive: false,
            target_upload: None,
            target_download: None,
            progressive_duration: 1.0,
            trackers: Vec::new(),
            tracker_error_action: crate::cli::TrackerErrorActionArg::Retry,
            scrape_interval: 60,
            proxied: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SessionInit {
    pub info_hash: String,
    pub torrent_name: String,
    pub torrent_path: String,
    pub torrent_size: u64,
    pub client: String,
    pub client_version: Option<String>,
}

impl Session {
    /// Current session format version
    pub const VERSION: u32 = rustatio_core::SEEDING_SAVE_VERSION;

    /// Create a new session
    pub fn new(init: SessionInit) -> Self {
        let now = Utc::now();
        Self {
            version: Self::VERSION,
            info_hash: init.info_hash,
            torrent_name: init.torrent_name,
            torrent_path: init.torrent_path,
            torrent_size: init.torrent_size,
            client: init.client,
            client_version: init.client_version,
            uploaded: 0,
            downloaded: 0,
            upload_rate: 50.0,
            download_rate: 100.0,
            port: 6881,
            completion_percent: 0.0,
            total_seed_time_secs: 0,
            total_seeding_secs: None,
            created_at: now,
            updated_at: now,
            stop_at_ratio: None,
            stop_at_uploaded_gb: None,
            options: RunOptions::default(),
            config_path: None,
        }
    }

    /// Update session with current stats
    pub fn update(&mut self, uploaded: u64, downloaded: u64, elapsed_secs: u64) {
        self.uploaded = uploaded;
        self.downloaded = downloaded;
        self.total_seed_time_secs += elapsed_secs;
        self.updated_at = Utc::now();
    }

    /// The time seeded: for a session of an older version, at least all its time when the torrent
    /// was complete (see [`rustatio_core::saved_seeding_secs`]).
    pub fn seeding_secs(&self) -> u64 {
        rustatio_core::saved_seeding_secs(
            self.version,
            self.total_seeding_secs,
            self.total_seed_time_secs,
            self.completion_percent >= 100.0,
        )
    }

    /// Current ratio: uploaded / what the torrent has, so its whole size once it is complete. The
    /// completion is the one at the save: it already counts what was downloaded. The older
    /// sessions that kept 0 % only have what was downloaded.
    pub fn ratio(&self) -> f64 {
        let size = self.torrent_size as f64;
        let mut completed = size * self.completion_percent.clamp(0.0, 100.0) / 100.0;
        if completed <= 0.0 {
            completed = (self.downloaded as f64).min(size);
        }
        if completed > 0.0 {
            self.uploaded as f64 / completed
        } else if self.uploaded > 0 {
            f64::INFINITY
        } else {
            0.0
        }
    }

    /// Load a session from file
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self> {
        let content = fs::read_to_string(path.as_ref())
            .with_context(|| format!("Failed to read session file: {}", path.as_ref().display()))?;
        let mut session: Self =
            serde_json::from_str(&content).with_context(|| "Failed to parse session file")?;

        // Migrate old sessions: try to get torrent_size from the torrent file
        if session.torrent_size == 0 {
            if let Ok(data) = fs::read(&session.torrent_path) {
                if let Ok(torrent) = rustatio_core::TorrentInfo::from_bytes_summary(&data) {
                    session.torrent_size = torrent.total_size;
                }
            }
        }

        // Once: the repaired time is then saved as a current session
        if session.version < Self::VERSION {
            session.total_seeding_secs = Some(session.seeding_secs());
            session.version = Self::VERSION;
        }

        Ok(session)
    }

    /// Save session to file
    pub fn save<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        // Ensure parent directory exists
        if let Some(parent) = path.as_ref().parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!("Failed to create session directory: {}", parent.display())
            })?;
        }

        let content =
            serde_json::to_string_pretty(self).with_context(|| "Failed to serialize session")?;
        // In one step: an interrupted write never leaves a truncated session
        let temporary = path.as_ref().with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temporary, content)
            .and_then(|()| fs::rename(&temporary, path.as_ref()))
            .inspect_err(|_| {
                let _ = fs::remove_file(&temporary);
            })
            .with_context(|| {
                format!("Failed to write session file: {}", path.as_ref().display())
            })?;
        Ok(())
    }

    /// Get the default sessions directory
    pub fn sessions_dir() -> PathBuf {
        std::env::var("HOME").map_or_else(
            |_| {
                // Windows seldom has HOME: beside the configuration, and not in the current
                // folder unless older versions left sessions there
                let current = PathBuf::from("sessions");
                if current.is_dir() {
                    current
                } else {
                    rustatio_core::AppConfig::default_path().with_file_name("sessions")
                }
            },
            |home| PathBuf::from(home).join(".config").join("rustatio").join("sessions"),
        )
    }

    /// Get the session file path for an info hash
    pub fn path_for_hash(info_hash: &str) -> PathBuf {
        Self::sessions_dir().join(format!("{info_hash}.json"))
    }

    /// Load session by info hash (if exists)
    pub fn load_for_hash(info_hash: &str) -> Option<Self> {
        let path = Self::path_for_hash(info_hash);
        if path.exists() {
            Self::load(&path).ok()
        } else {
            None
        }
    }

    /// Save session (uses `info_hash` as filename)
    pub fn save_session(&self) -> Result<()> {
        let path = Self::path_for_hash(&self.info_hash);
        // Saved again and again during a run: the date of the first save stays
        match Self::load_for_hash(&self.info_hash) {
            Some(saved) => Self { created_at: saved.created_at, ..self.clone() }.save(path),
            None => self.save(path),
        }
    }

    /// Delete session file
    pub fn delete(&self) -> Result<()> {
        let path = Self::path_for_hash(&self.info_hash);
        if path.exists() {
            fs::remove_file(&path)
                .with_context(|| format!("Failed to delete session file: {}", path.display()))?;
        }
        Ok(())
    }

    /// List all saved sessions
    pub fn list_all() -> Result<Vec<SessionSummary>> {
        let dir = Self::sessions_dir();
        if !dir.exists() {
            return Ok(vec![]);
        }

        let mut sessions = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                if let Ok(session) = Self::load(&path) {
                    sessions.push(SessionSummary::from(&session));
                }
            }
        }

        // Sort by last updated (most recent first)
        sessions.sort_by_key(|s| std::cmp::Reverse(s.updated_at));
        Ok(sessions)
    }
}

/// Summary information about a session for listing
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSummary {
    pub info_hash: String,
    pub torrent_name: String,
    pub uploaded: u64,
    pub downloaded: u64,
    /// Ratio (None if infinite/undefined)
    #[serde(skip_serializing_if = "is_infinite_ratio")]
    pub ratio: Option<f64>,
    /// Display ratio as string (handles inf)
    pub ratio_display: String,
    pub total_seed_time_secs: u64,
    pub updated_at: DateTime<Utc>,
}

#[allow(clippy::ref_option)]
fn is_infinite_ratio(r: &Option<f64>) -> bool {
    r.is_none_or(f64::is_infinite)
}

impl From<&Session> for SessionSummary {
    fn from(session: &Session) -> Self {
        let ratio = session.ratio();
        Self {
            info_hash: session.info_hash.clone(),
            torrent_name: session.torrent_name.clone(),
            uploaded: session.uploaded,
            downloaded: session.downloaded,
            ratio: if ratio.is_infinite() { None } else { Some(ratio) },
            ratio_display: if ratio.is_infinite() {
                "inf".to_string()
            } else {
                format!("{ratio:.3}")
            },
            total_seed_time_secs: session.total_seed_time_secs,
            updated_at: session.updated_at,
        }
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_options_of_a_run_are_kept_in_its_session() {
        let mut session = Session::new(SessionInit {
            info_hash: "ab".to_string(),
            torrent_name: "t".to_string(),
            torrent_path: "/t.torrent".to_string(),
            torrent_size: 10,
            client: "qbittorrent".to_string(),
            client_version: None,
        });
        session.options = RunOptions {
            stop_downloaded: Some(2.0),
            stop_time: Some(5.5),
            idle_when_no_leechers: true,
            post_stop_action: crate::cli::PostStopActionArg::StopSeeding,
            no_randomize: true,
            progressive: true,
            target_upload: Some(900.0),
            progressive_duration: 3.0,
            ..RunOptions::default()
        };

        let json = serde_json::to_string(&session).unwrap();
        let read: Session = serde_json::from_str(&json).unwrap();
        assert_eq!(read.options, session.options);
    }

    #[test]
    fn sessions_of_older_versions_get_the_default_options() {
        let json = r#"{"version":1,"info_hash":"ab","torrent_name":"t","torrent_path":"/t",
            "client":"qbittorrent","client_version":null,"uploaded":1,"downloaded":0,
            "upload_rate":50.0,"download_rate":100.0,"port":6881,"completion_percent":100.0,
            "total_seed_time_secs":3,"created_at":"2026-01-01T00:00:00Z",
            "updated_at":"2026-01-01T00:00:00Z","stop_at_ratio":null,"stop_at_uploaded_gb":null}"#;
        let session: Session = serde_json::from_str(json).unwrap();
        assert_eq!(session.options, RunOptions::default());
    }

    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_session_create_and_update() {
        // torrent_size = 50 MB, so 100 MB uploaded = ratio 2.0
        let torrent_size = 1024 * 1024 * 50; // 50 MB
        let mut session = Session::new(SessionInit {
            info_hash: "abcdef1234567890".to_string(),
            torrent_name: "Test Torrent".to_string(),
            torrent_path: "/path/to/test.torrent".to_string(),
            torrent_size,
            client: "qbittorrent".to_string(),
            client_version: Some("5.2.0".to_string()),
        });

        assert_eq!(session.uploaded, 0);
        assert_eq!(session.ratio(), 0.0);

        session.update(1024 * 1024 * 100, 1024 * 1024 * 50, 3600);
        assert_eq!(session.uploaded, 1024 * 1024 * 100);
        // 100 MB uploaded / 50 MB torrent size = 2.0 ratio
        assert_eq!(session.ratio(), 2.0);

        // Half of it downloaded, by this run: what was downloaded is not counted twice
        session.update(1024 * 1024 * 100, 1024 * 1024 * 25, 3600);
        session.completion_percent = 50.0;
        assert_eq!(session.ratio(), 4.0);
    }

    #[test]
    fn test_session_save_load() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("test_session.json");

        let session = Session::new(SessionInit {
            info_hash: "abcdef1234567890".to_string(),
            torrent_name: "Test Torrent".to_string(),
            torrent_path: "/path/to/test.torrent".to_string(),
            torrent_size: 1024 * 1024 * 100, // 100 MB
            client: "qbittorrent".to_string(),
            client_version: Some("5.2.0".to_string()),
        });

        session.save(&path).unwrap();
        assert!(path.exists());

        let loaded = Session::load(&path).unwrap();
        assert_eq!(loaded.info_hash, session.info_hash);
        assert_eq!(loaded.torrent_name, session.torrent_name);
        assert_eq!(loaded.torrent_size, session.torrent_size);
    }
}
