//! State of the server updates, the 12-hour check and the installation.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, Notify};
use utoipa::ToSchema;

use super::binary;
use super::release::{self, Deployment, GithubRelease, Release, CURRENT, LATEST_RELEASE_API};

const CHECK_INTERVAL: Duration = Duration::from_hours(12);
const RETRY_INTERVAL: Duration = Duration::from_hours(1);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
// Generous for slow links: the archive is some tens of megabytes
const DOWNLOAD_TIMEOUT: Duration = Duration::from_mins(10);
const SETTINGS_FILE: &str = "app-updates.json";

/// What the server does when it finds a newer release.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum UpdateMode {
    /// Install it at once, then restart
    Auto,
    /// Offer to install it
    Ask,
    /// Only tell that it is out
    Notify,
    /// Never look for releases
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Idle,
    Downloading,
    Verifying,
    Restarting,
    Failed,
}

/// Why an installation cannot start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallRefused {
    /// The server cannot replace its binary
    Unsupported,
    /// An installation or a check is in progress
    Busy,
    /// Not the release found, or a release without archive for this processor
    OtherVersion,
}

impl std::fmt::Display for InstallRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Unsupported => "This server cannot update itself",
            Self::Busy => "An update is already in progress",
            Self::OtherVersion => "This version is not the release found",
        })
    }
}

impl From<InstallRefused> for String {
    fn from(refused: InstallRefused) -> Self {
        refused.to_string()
    }
}

/// Answer of `GET /api/server/update`.
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct UpdateStatus {
    /// Version of this server
    pub current: String,
    /// Newer release, if one was found
    pub latest: Option<String>,
    /// Page of that release (notes and downloads)
    pub notes_url: Option<String>,
    pub deployment: Deployment,
    /// True when this server can replace itself (standalone binary of a release, in a
    /// writable folder)
    pub self_update: bool,
    /// True when `latest` can be installed now
    pub installable: bool,
    /// Mode in effect
    pub mode: UpdateMode,
    /// False until someone chose a mode: the web UI then asks
    pub mode_chosen: bool,
    /// Modes this server accepts
    pub modes: Vec<UpdateMode>,
    pub phase: Phase,
    pub error: Option<String>,
    /// Unix time of the last check
    pub checked_at: Option<u64>,
}

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    mode: Option<UpdateMode>,
}

struct State {
    mode: Option<UpdateMode>,
    phase: Phase,
    latest: Option<Release>,
    error: Option<String>,
    checked_at: Option<u64>,
    /// A check is running: it never blocks an installation
    checking: bool,
}

/// How this server was installed, and where it reads releases.
pub struct Setup {
    pub deployment: Deployment,
    pub executable: Option<PathBuf>,
    pub self_update: bool,
    pub releases_api: Option<String>,
    pub http: Option<reqwest::Client>,
    /// Key the archives must be signed with (default: the key of the releases)
    pub public_key: Option<String>,
}

#[cfg(test)]
impl Setup {
    pub fn test(deployment: Deployment, self_update: bool) -> Self {
        Self {
            deployment,
            executable: None,
            self_update,
            releases_api: None,
            http: reqwest::Client::builder().build().ok(),
            public_key: None,
        }
    }
}

struct Inner {
    deployment: Deployment,
    executable: Option<PathBuf>,
    self_update: bool,
    settings_path: PathBuf,
    releases_api: String,
    http: Option<reqwest::Client>,
    public_key: String,
    state: Mutex<State>,
    wake: Notify,
    restart: Notify,
}

/// Shared handle on the server updates.
#[derive(Clone)]
pub struct UpdateService {
    inner: Arc<Inner>,
}

/// Builds made for development may check the archives with a test key
/// (`RUSTATIO_TEST_UPDATE_PUBLIC_KEY`): never a release, which only trusts its own key.
fn test_public_key() -> Option<String> {
    #[cfg(debug_assertions)]
    {
        std::env::var("RUSTATIO_TEST_UPDATE_PUBLIC_KEY").ok().filter(|key| !key.trim().is_empty())
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn read_settings(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

impl UpdateService {
    /// The updates of this server, with the mode saved in `data_dir`.
    pub fn new(data_dir: &Path) -> Self {
        let deployment = Deployment::current();
        let executable = binary::executable();
        let self_update = deployment == Deployment::Standalone
            && release::stamped(CURRENT)
            && executable.as_deref().is_some_and(binary::folder_is_writable);
        // UPDATE_RELEASES_URL points to another copy of the latest release (a mirror, or a
        // test server): plain HTTP is then allowed.
        let custom = std::env::var("UPDATE_RELEASES_URL").ok().filter(|url| !url.trim().is_empty());
        let http = reqwest::Client::builder()
            .user_agent(concat!("rustatio-server/", env!("CARGO_PKG_VERSION")))
            .https_only(custom.is_none())
            .build()
            .ok();
        Self::with(
            Setup {
                deployment,
                executable,
                self_update,
                releases_api: custom,
                http,
                public_key: test_public_key(),
            },
            data_dir,
        )
    }

    fn with(setup: Setup, data_dir: &Path) -> Self {
        let Setup { deployment, executable, self_update, releases_api, http, public_key } = setup;
        let settings_path = data_dir.join(SETTINGS_FILE);
        let mut mode = read_settings(&settings_path).mode;
        if !self_update && matches!(mode, Some(UpdateMode::Auto | UpdateMode::Ask)) {
            // Saved before the server moved to Docker, for instance
            mode = Some(UpdateMode::Notify);
        }
        Self {
            inner: Arc::new(Inner {
                deployment,
                executable,
                self_update,
                settings_path,
                releases_api: releases_api.unwrap_or_else(|| LATEST_RELEASE_API.to_string()),
                http,
                public_key: public_key.unwrap_or_else(|| release::RELEASE_PUBLIC_KEY.to_string()),
                state: Mutex::new(State {
                    mode,
                    phase: Phase::Idle,
                    latest: None,
                    error: None,
                    checked_at: None,
                    checking: false,
                }),
                wake: Notify::new(),
                restart: Notify::new(),
            }),
        }
    }

    /// Modes this server accepts.
    pub fn modes(&self) -> Vec<UpdateMode> {
        if self.inner.self_update {
            vec![UpdateMode::Auto, UpdateMode::Ask, UpdateMode::Notify, UpdateMode::Off]
        } else {
            vec![UpdateMode::Notify, UpdateMode::Off]
        }
    }

    fn effective_mode(&self, saved: Option<UpdateMode>) -> UpdateMode {
        saved.unwrap_or(if self.inner.self_update { UpdateMode::Ask } else { UpdateMode::Notify })
    }

    pub async fn status(&self) -> UpdateStatus {
        let state = self.inner.state.lock().await;
        let mode = self.effective_mode(state.mode);
        let latest = state.latest.as_ref().filter(|_| mode != UpdateMode::Off);
        UpdateStatus {
            current: CURRENT.to_string(),
            latest: latest.map(|release| release.version.clone()),
            notes_url: latest.map(|release| release.notes_url.clone()),
            deployment: self.inner.deployment,
            self_update: self.inner.self_update,
            installable: self.inner.self_update
                && latest.is_some_and(|release| release.archive.is_some())
                && matches!(state.phase, Phase::Idle | Phase::Failed),
            mode,
            mode_chosen: state.mode.is_some(),
            modes: self.modes(),
            phase: state.phase,
            error: state.error.clone(),
            checked_at: state.checked_at,
        }
    }

    /// Saves the mode and applies it at once (a check, or the installation in "auto").
    pub async fn set_mode(&self, mode: UpdateMode) -> Result<UpdateStatus, String> {
        if !self.modes().contains(&mode) {
            return Err("This server cannot update itself: only notify and off are possible".into());
        }
        let text = serde_json::to_string_pretty(&Settings { mode: Some(mode) })
            .map_err(|e| e.to_string())?;
        std::fs::write(&self.inner.settings_path, text)
            .map_err(|e| format!("Cannot save the update settings: {e}"))?;
        self.inner.state.lock().await.mode = Some(mode);
        self.inner.wake.notify_one();
        Ok(self.status().await)
    }

    /// Checks at startup, then every 12 hours, and installs in "auto" mode.
    pub fn start(&self) {
        let service = self.clone();
        tokio::spawn(async move {
            loop {
                let wait = service.check_and_apply().await;
                tokio::select! {
                    () = tokio::time::sleep(wait) => {}
                    () = service.inner.wake.notified() => {}
                }
            }
        });
    }

    /// One check, and the installation in "auto" mode. Returns the time until the next one.
    async fn check_and_apply(&self) -> Duration {
        let mode = self.effective_mode(self.inner.state.lock().await.mode);
        if mode == UpdateMode::Off {
            return CHECK_INTERVAL;
        }
        match self.check().await {
            Ok(Some(version)) if mode == UpdateMode::Auto => {
                // A release without archive for this processor is only reported
                if self.status().await.installable {
                    if let Err(e) = self.install(&version).await {
                        tracing::error!("Automatic server update failed: {e}");
                    }
                }
                CHECK_INTERVAL
            }
            Ok(_) => CHECK_INTERVAL,
            Err(e) => {
                tracing::warn!("Server update check failed: {e}");
                RETRY_INTERVAL
            }
        }
    }

    /// Looks for a newer release. Returns its version.
    async fn check(&self) -> Result<Option<String>, String> {
        {
            let mut state = self.inner.state.lock().await;
            if state.checking {
                return Ok(None);
            }
            state.checking = true;
        }
        let result = self.fetch_release().await;
        let mut state = self.inner.state.lock().await;
        state.checking = false;
        state.checked_at = Some(now());
        let release = result?;
        if !matches!(state.phase, Phase::Idle | Phase::Failed) {
            // An installation started meanwhile: it goes on with the release found before
            return Ok(None);
        }
        let version = release.as_ref().map(|release| release.version.clone());
        if let Some(found) = &version {
            tracing::info!("Rustatio++ {found} is available (this server runs {CURRENT})");
        }
        if version != state.latest.as_ref().map(|release| release.version.clone()) {
            // A new release: the error of the previous one no longer applies
            state.error = None;
            state.phase = Phase::Idle;
        }
        state.latest = release;
        Ok(version)
    }

    fn client(&self) -> Result<&reqwest::Client, String> {
        self.inner.http.as_ref().ok_or_else(|| "No HTTP client".to_string())
    }

    async fn fetch_release(&self) -> Result<Option<Release>, String> {
        let release: GithubRelease = self
            .client()?
            .get(&self.inner.releases_api)
            .header("Accept", "application/vnd.github+json")
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| format!("Cannot read the latest release: {e}"))?
            .json()
            .await
            .map_err(|e| format!("Cannot read the latest release: {e}"))?;
        Ok(release::newer_release(&release, CURRENT, std::env::consts::ARCH))
    }

    async fn download(&self, url: &str) -> Result<Vec<u8>, String> {
        let mut response = self
            .client()?
            .get(url)
            .timeout(DOWNLOAD_TIMEOUT)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| format!("Cannot download {url}: {e}"))?;
        let mut bytes = Vec::new();
        while let Some(chunk) =
            response.chunk().await.map_err(|e| format!("Cannot download {url}: {e}"))?
        {
            if bytes.len() + chunk.len() > release::MAX_DOWNLOAD_BYTES {
                return Err(format!("{url} is too large"));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }

    /// Installs `version` (the release found by the last check), then restarts the server.
    pub async fn install(&self, version: &str) -> Result<(), String> {
        let release = self.begin_install(version).await?;
        self.finish_install(release).await
    }

    /// Claims the installation of `version`: a second request, or the automatic installation,
    /// then finds it in progress.
    pub async fn begin_install(&self, version: &str) -> Result<Release, InstallRefused> {
        let mut state = self.inner.state.lock().await;
        if !self.inner.self_update {
            return Err(InstallRefused::Unsupported);
        }
        if !matches!(state.phase, Phase::Idle | Phase::Failed) {
            return Err(InstallRefused::Busy);
        }
        let Some(release) = state
            .latest
            .clone()
            .filter(|release| release.version == version && release.archive.is_some())
        else {
            return Err(InstallRefused::OtherVersion);
        };
        state.phase = Phase::Downloading;
        state.error = None;
        Ok(release)
    }

    /// Downloads, checks and stages the release claimed by `begin_install`, then asks for the
    /// restart.
    pub async fn finish_install(&self, release: Release) -> Result<(), String> {
        let result = self.stage(&release).await;
        let mut state = self.inner.state.lock().await;
        match result {
            Ok(()) => {
                tracing::info!("Rustatio++ {} is ready: restarting the server", release.version);
                state.phase = Phase::Restarting;
                drop(state);
                self.inner.restart.notify_one();
                Ok(())
            }
            Err(e) => {
                if let Some(executable) = &self.inner.executable {
                    let _ = std::fs::remove_file(binary::staged_path(executable));
                }
                state.phase = Phase::Failed;
                state.error = Some(e.clone());
                Err(e)
            }
        }
    }

    async fn stage(&self, release: &Release) -> Result<(), String> {
        let executable =
            self.inner.executable.clone().ok_or_else(|| "Unknown executable path".to_string())?;
        let archive = release.archive.clone().ok_or_else(|| {
            format!("The release has no {}", release::asset_name(std::env::consts::ARCH))
        })?;
        let expected = if let Some(sha256) = archive.sha256.clone() {
            sha256
        } else {
            let url = release
                .checksums_url
                .as_deref()
                .ok_or_else(|| "The release gives no checksum for its archive".to_string())?;
            let sums = String::from_utf8_lossy(&self.download(url).await?).to_string();
            release::checksum_for(&sums, &archive.name)
                .ok_or_else(|| format!("SHA256SUMS has no line for {}", archive.name))?
        };

        let signature = self.download(&archive.signature_url).await?;
        let bytes = self.download(&archive.url).await?;
        self.inner.state.lock().await.phase = Phase::Verifying;
        release::verify_sha256(&bytes, &expected)?;
        // The checksum comes from the same place as the archive: only the signature tells that
        // the archive was made by the release workflow
        release::verify_signature(&bytes, &signature, &self.inner.public_key)?;
        // Tens of megabytes to unpack and write: off the threads that answer requests
        let target = executable.clone();
        let staged = tokio::task::spawn_blocking(move || {
            let binary = release::extract_binary(&bytes)?;
            binary::stage(&target, &binary)
        })
        .await
        .map_err(|e| e.to_string())??;
        binary::verify_version(&staged, &release.version).await
    }

    /// Resolves once an update is installed and the server must restart.
    pub async fn restart_requested(&self) {
        self.inner.restart.notified().await;
    }

    /// Starts the new version in place of this process (after the graceful shutdown). Returns
    /// only on failure.
    pub fn restart_into_update(&self) -> String {
        self.inner
            .executable
            .as_deref()
            .map_or_else(|| "Unknown executable path".to_string(), binary::restart_into_update)
    }

    #[cfg(test)]
    pub fn for_tests(setup: Setup, data_dir: &Path) -> Self {
        Self::with(setup, data_dir)
    }

    #[cfg(test)]
    pub async fn set_latest_for_tests(&self, release: Release) {
        self.inner.state.lock().await.latest = Some(release);
    }

    #[cfg(test)]
    pub async fn check_for_tests(&self) -> Result<Option<String>, String> {
        self.check().await
    }
}
