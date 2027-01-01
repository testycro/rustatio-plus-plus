use crate::json::{
    AnnounceEvent, AnnounceType, InputCommand, OutputEvent, ScrapeEvent, StartedEvent, StatsEvent,
    StopReason, StoppedEvent,
};
use crate::session::{RunOptions, Session, SessionInit};
use anyhow::{Context, Result};
use chrono::Utc;
use rustatio_core::{ClientConfig, ClientType, FakerConfig, FakerState, RatioFaker, TorrentInfo};
use std::io::BufRead;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio::time::{interval, Duration};

/// Configuration for the runner
#[allow(dead_code)]
pub struct RunnerConfig {
    pub torrent_path: std::path::PathBuf,
    pub client: ClientType,
    pub client_version: Option<String>,
    pub upload_rate: f64,
    pub download_rate: f64,
    pub port: u16,
    pub completion: f64,
    pub initial_uploaded: u64,
    pub initial_downloaded: u64,
    pub initial_elapsed_secs: u64,
    pub initial_seeding_secs: u64,
    pub stop_ratio: Option<f64>,
    pub stop_uploaded: Option<f64>,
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
    pub json_mode: bool,
    pub stats_interval: u64,
    pub save_session: bool,
    pub info_hash: String,
    pub torrent_name: String,
    pub torrent_size: u64,
    pub config_path: Option<String>,
    pub trackers: Vec<String>,
    pub tracker_error_action: crate::cli::TrackerErrorActionArg,
    pub scrape_interval: u64,
    pub proxy: Option<rustatio_core::ProxySettings>,
}

impl RunnerConfig {
    /// The options `resume` restores.
    pub fn run_options(&self) -> RunOptions {
        RunOptions {
            stop_downloaded: self.stop_downloaded,
            stop_time: self.stop_time,
            idle_when_no_leechers: self.idle_when_no_leechers,
            idle_when_no_seeders: self.idle_when_no_seeders,
            post_stop_action: self.post_stop_action,
            no_randomize: self.no_randomize,
            random_range: self.random_range,
            randomize_ratio: self.randomize_ratio,
            random_ratio_range: self.random_ratio_range,
            progressive: self.progressive,
            target_upload: self.target_upload,
            target_download: self.target_download,
            progressive_duration: self.progressive_duration,
            trackers: self.trackers.clone(),
            tracker_error_action: self.tracker_error_action,
            scrape_interval: self.scrape_interval,
            proxied: self.proxy.is_some(),
        }
    }

    /// Runs with the options of a saved session.
    pub fn apply_run_options(&mut self, options: &RunOptions) {
        self.stop_downloaded = options.stop_downloaded;
        self.stop_time = options.stop_time;
        self.idle_when_no_leechers = options.idle_when_no_leechers;
        self.idle_when_no_seeders = options.idle_when_no_seeders;
        self.post_stop_action = options.post_stop_action;
        self.no_randomize = options.no_randomize;
        self.random_range = options.random_range;
        self.randomize_ratio = options.randomize_ratio;
        self.random_ratio_range = options.random_ratio_range;
        self.progressive = options.progressive;
        self.target_upload = options.target_upload;
        self.target_download = options.target_download;
        self.progressive_duration = options.progressive_duration;
        self.trackers.clone_from(&options.trackers);
        self.tracker_error_action = options.tracker_error_action;
        self.scrape_interval = options.scrape_interval;
    }

    /// The session to save for this run, ended with `stats`.
    pub fn session_with(&self, stats: &rustatio_core::FakerStats) -> Session {
        let mut session = Session::new(SessionInit {
            info_hash: self.info_hash.clone(),
            torrent_name: self.torrent_name.clone(),
            // Absolute: a resume may run from another folder
            torrent_path: std::path::absolute(&self.torrent_path)
                .unwrap_or_else(|_| self.torrent_path.clone())
                .to_string_lossy()
                .into_owned(),
            torrent_size: self.torrent_size,
            client: self.client.id().to_string(),
            client_version: self.client_version.clone(),
        });
        session.upload_rate = self.upload_rate;
        session.download_rate = self.download_rate;
        session.port = self.port;
        session.completion_percent = stats.torrent_completion;
        session.stop_at_ratio = self.stop_ratio;
        session.stop_at_uploaded_gb = self.stop_uploaded;
        session.options = self.run_options();
        session.config_path.clone_from(&self.config_path);
        session.update(stats.uploaded, stats.downloaded, stats.elapsed_time.as_secs());
        session.total_seeding_secs = Some(stats.seeding_time.as_secs());
        session
    }
}

/// How often a running session is saved: a crash or a kill loses at most this much.
pub const SESSION_SAVE_INTERVAL: Duration = Duration::from_secs(30);

/// Resolves on Ctrl-C, or on SIGTERM (`kill`, `docker stop`, a service manager): both end the run
/// as cleanly, with the stop announce and the save of the session.
pub async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = terminate.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// Saves the session of the run as it is now.
pub fn save_progress(config: &RunnerConfig, stats: &rustatio_core::FakerStats) -> Result<()> {
    config.session_with(stats).save_session()
}

/// Internal command for controlling the runner
#[derive(Debug)]
pub enum RunnerCommand {
    Pause,
    Resume,
    Stop,
    Scrape,
    Stats,
    Shutdown,
}

/// Run the faker in JSON mode
pub async fn run_json_mode(config: RunnerConfig) -> Result<()> {
    // Emit init event
    OutputEvent::init().emit();

    let http_client =
        crate::network::client(config.proxy.as_ref()).map_err(|e| anyhow::anyhow!(e))?;

    // Load torrent
    let torrent = load_run_torrent(&config)?;
    OutputEvent::TorrentLoaded((&torrent).into()).emit();

    // Create faker config
    let faker_config = create_faker_config(&config);

    // Get client info for started event
    let client_type = config.client.clone();
    let client_config = ClientConfig::get(&client_type, config.client_version.clone());

    // Create faker
    let mut faker = RatioFaker::new(Arc::new(torrent), faker_config, http_client)
        .map_err(|e| anyhow::anyhow!("Failed to create faker: {e}"))?;

    // Start faker
    faker.start().await.map_err(|e| anyhow::anyhow!("Failed to start faker: {e}"))?;

    // Emit started event
    OutputEvent::Started(StartedEvent {
        peer_id: faker.peer_id().to_string(),
        client: client_type.id().to_string(),
        client_version: client_config.version.clone(),
        port: config.port,
        timestamp: Utc::now(),
    })
    .emit();

    // Emit initial announce event, then one for each announce
    let stats = faker.get_stats();
    let mut announces = stats.announce_count;
    if announces > 0 {
        OutputEvent::Announce(announce_event(&stats, AnnounceType::Started)).emit();
    }
    let mut tracker_error = None;
    report_tracker_error(&mut tracker_error, &stats);

    // Setup channels
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<RunnerCommand>(32);

    // Setup shutdown flag
    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_clone = Arc::clone(&shutdown);

    // Setup Ctrl+C handler
    let cmd_tx_ctrlc = cmd_tx.clone();
    tokio::spawn(async move {
        shutdown_signal().await;
        shutdown_clone.store(true, Ordering::SeqCst);
        let _ = cmd_tx_ctrlc.send(RunnerCommand::Shutdown).await;
    });

    // Setup stdin reader for commands
    let cmd_tx_stdin = cmd_tx.clone();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let reader = stdin.lock();

        for line in reader.lines().map_while(Result::ok) {
            if let Ok(cmd) = InputCommand::parse(&line) {
                let runner_cmd = match cmd {
                    InputCommand::Pause => RunnerCommand::Pause,
                    InputCommand::Resume => RunnerCommand::Resume,
                    InputCommand::Stop => RunnerCommand::Stop,
                    InputCommand::Scrape => RunnerCommand::Scrape,
                    InputCommand::Stats => RunnerCommand::Stats,
                };
                if cmd_tx_stdin.blocking_send(runner_cmd).is_err() {
                    break;
                }
            }
        }
    });

    // Main loop
    let mut stats_ticker = interval(Duration::from_secs(config.stats_interval));
    let mut save_ticker = interval(SESSION_SAVE_INTERVAL);
    save_ticker.tick().await;
    let mut stop_reason = StopReason::UserInterrupt;

    loop {
        tokio::select! {
            _ = save_ticker.tick(), if config.save_session => {
                if let Err(e) = save_progress(&config, faker.stats()) {
                    OutputEvent::error(format!("Failed to save session: {e}")).emit();
                }
            }
            _ = stats_ticker.tick() => {
                if shutdown.load(Ordering::SeqCst) || crate::json::output_closed() {
                    break;
                }

                if let Err(e) = step(&mut faker).await {
                    OutputEvent::error(format!("Update error: {e}")).emit();
                }

                let retrying = waits_for_tracker(&config, &faker);
                let stats = faker.stats();

                // Check if stopped by stop condition
                if matches!(stats.state, FakerState::Stopped) && !retrying {
                    report_tracker_error(&mut tracker_error, stats);
                    stop_reason = determine_stop_reason(&config, stats);
                    break;
                }

                report_tracker_error(&mut tracker_error, stats);
                if stats.announce_count > announces {
                    announces = stats.announce_count;
                    OutputEvent::Announce(announce_event(stats, AnnounceType::Periodic)).emit();
                }

                // Emit stats event
                OutputEvent::Stats(StatsEvent::from(stats)).emit();
            }

            Some(cmd) = cmd_rx.recv() => {
                match cmd {
                    RunnerCommand::Pause => {
                        if let Err(e) = faker.pause_active() {
                            OutputEvent::error(format!("Pause error: {e}")).emit();
                        } else {
                            OutputEvent::paused().emit();
                        }
                    }
                    RunnerCommand::Resume => {
                        if let Err(e) = faker.resume_paused() {
                            OutputEvent::error(format!("Resume error: {e}")).emit();
                        } else {
                            OutputEvent::resumed().emit();
                        }
                    }
                    RunnerCommand::Stop => {
                        stop_reason = StopReason::UserCommand;
                        break;
                    }
                    RunnerCommand::Scrape => {
                        match faker.scrape().await {
                            Ok(response) => {
                                OutputEvent::Scrape(ScrapeEvent {
                                    seeders: response.complete,
                                    leechers: response.incomplete,
                                    downloaded: response.downloaded,
                                    timestamp: Utc::now(),
                                }).emit();
                            }
                            Err(e) => {
                                OutputEvent::error(format!("Scrape error: {e}")).emit();
                            }
                        }
                    }
                    RunnerCommand::Stats => {
                        OutputEvent::Stats(StatsEvent::from(faker.stats())).emit();
                    }
                    RunnerCommand::Shutdown => {
                        stop_reason = StopReason::UserInterrupt;
                        break;
                    }
                }
            }
        }
    }

    // Stop faker gracefully. The totals are read after the stop, which counts the time and
    // transfers since the last update.
    if let Err(e) = faker.stop().await {
        OutputEvent::error(format!("Stop error: {e}")).emit();
    }
    let final_stats = faker.get_stats();

    // Save session if enabled
    if config.save_session {
        if let Err(e) = config.session_with(&final_stats).save_session() {
            OutputEvent::error(format!("Failed to save session: {e}")).emit();
        }
    }

    // Emit stopped event
    OutputEvent::Stopped(StoppedEvent {
        reason: stop_reason,
        final_uploaded: final_stats.uploaded,
        final_downloaded: final_stats.downloaded,
        final_ratio: final_stats.ratio,
        session_uploaded: final_stats.session_uploaded,
        session_ratio: final_stats.session_ratio,
        elapsed_secs: final_stats.elapsed_time.as_secs(),
        timestamp: Utc::now(),
    })
    .emit();

    Ok(())
}

/// Load torrent file from path
pub fn load_torrent(path: &Path) -> Result<TorrentInfo> {
    TorrentInfo::from_file_summary(path).context("Failed to parse torrent file")
}

/// The torrent of the run, with the trackers given on the command line.
pub fn load_run_torrent(config: &RunnerConfig) -> Result<TorrentInfo> {
    let torrent = load_torrent(&config.torrent_path)?;
    if config.trackers.is_empty() {
        return Ok(torrent);
    }
    torrent.with_trackers(&config.trackers).map_err(|e| anyhow::anyhow!(e))
}

/// The run is stopped by an unavailable tracker and goes on by itself when the tracker is back.
pub fn waits_for_tracker(config: &RunnerConfig, faker: &RatioFaker) -> bool {
    config.tracker_error_action == crate::cli::TrackerErrorActionArg::Stop
        && faker.can_retry_tracker()
}

/// One step of a run: the update of a running faker, or a new try once a tracker that was
/// unavailable stopped it (`--tracker-error-action stop`).
pub async fn step(faker: &mut RatioFaker) -> std::result::Result<(), rustatio_core::FakerError> {
    if faker.state() == FakerState::Running {
        faker.update().await
    } else if faker.can_retry_tracker() && faker.tracker_retry_due_now() {
        faker.recover_tracker_and_announce().await.map(|_| ())
    } else {
        // Nothing is sent nor announced while paused
        Ok(())
    }
}

/// Create `FakerConfig` from `RunnerConfig`
pub fn create_faker_config(config: &RunnerConfig) -> FakerConfig {
    FakerConfig {
        upload_rate: config.upload_rate,
        download_rate: config.download_rate,
        port: config.port,
        vpn_port_sync: false,
        client_type: config.client.clone(),
        client_version: config.client_version.clone(),
        initial_uploaded: config.initial_uploaded,
        initial_downloaded: config.initial_downloaded,
        initial_elapsed_secs: config.initial_elapsed_secs,
        initial_seeding_secs: config.initial_seeding_secs,
        completion_percent: config.completion,
        num_want: 50,
        randomize_rates: !config.no_randomize,
        random_range_percent: config.random_range,
        randomize_ratio: config.randomize_ratio,
        random_ratio_range_percent: config.random_ratio_range,
        stop_at_ratio: config.stop_ratio,
        effective_stop_at_ratio: None,
        stop_at_uploaded: config.stop_uploaded.map(|gb| (gb * 1024.0 * 1024.0 * 1024.0) as u64),
        stop_at_downloaded: config.stop_downloaded.map(|gb| (gb * 1024.0 * 1024.0 * 1024.0) as u64),
        stop_at_seed_time: config.stop_time.map(|hours| (hours * 3600.0) as u64),
        idle_when_no_leechers: config.idle_when_no_leechers,
        idle_when_no_seeders: config.idle_when_no_seeders,
        scrape_interval: config.scrape_interval,
        update_interval_seconds: 5,
        post_stop_action: config.post_stop_action.into(),
        archive_on_delete: false,
        archive_dir: None,
        delete_torrent_file: true,
        tracker_error_action: config.tracker_error_action.into(),
        progressive_rates: config.progressive,
        target_upload_rate: config.target_upload,
        target_download_rate: config.target_download,
        progressive_duration: (config.progressive_duration * 3600.0) as u64,
    }
}

/// The ratio to reach: the one drawn when the target is randomized, the one asked for otherwise.
pub fn target_ratio(config: &RunnerConfig, stats: &rustatio_core::FakerStats) -> Option<f64> {
    config.stop_ratio.map(|asked| stats.effective_stop_at_ratio.unwrap_or(asked))
}

/// Tells about a tracker that refuses the announces, once until its error changes.
fn report_tracker_error(known: &mut Option<String>, stats: &rustatio_core::FakerStats) {
    if *known != stats.tracker_error {
        known.clone_from(&stats.tracker_error);
        if let Some(error) = known {
            OutputEvent::error(format!("Tracker error: {error}")).emit();
        }
    }
}

/// The event of the last announce, with the interval the tracker asked for.
fn announce_event(stats: &rustatio_core::FakerStats, kind: AnnounceType) -> AnnounceEvent {
    let interval = match (stats.last_announce, stats.next_announce) {
        (Some(last), Some(next)) => next.saturating_duration_since(last).as_secs_f64().round(),
        _ => 0.0,
    };
    AnnounceEvent {
        announce_type: kind,
        seeders: stats.seeders,
        leechers: stats.leechers,
        interval: interval as u64,
        timestamp: Utc::now(),
    }
}

/// Determine why the faker stopped based on config and final stats
fn determine_stop_reason(config: &RunnerConfig, stats: &rustatio_core::FakerStats) -> StopReason {
    if let Some(target_ratio) = target_ratio(config, stats) {
        if stats.ratio >= target_ratio - 0.001 {
            return StopReason::TargetRatio;
        }
    }

    if let Some(target_gb) = config.stop_uploaded {
        let target_bytes = (target_gb * 1024.0 * 1024.0 * 1024.0) as u64;
        if stats.uploaded >= target_bytes {
            return StopReason::TargetUploaded;
        }
    }

    if let Some(target_gb) = config.stop_downloaded {
        let target_bytes = (target_gb * 1024.0 * 1024.0 * 1024.0) as u64;
        if stats.downloaded >= target_bytes {
            return StopReason::TargetDownloaded;
        }
    }

    if let Some(target_hours) = config.stop_time {
        let target_secs = (target_hours * 3600.0) as u64;
        // The time with the whole torrent, like the limit itself
        if stats.seeding_time.as_secs() >= target_secs {
            return StopReason::TargetSeedTime;
        }
    }

    StopReason::UserInterrupt
}

#[cfg(test)]
mod tests {
    use super::RunnerConfig;
    use crate::cli::PostStopActionArg;
    use crate::session::RunOptions;

    fn config() -> RunnerConfig {
        RunnerConfig {
            torrent_path: "/t.torrent".into(),
            client: rustatio_core::ClientType::default(),
            client_version: None,
            upload_rate: 70.0,
            download_rate: 20.0,
            port: 6000,
            completion: 100.0,
            initial_uploaded: 0,
            initial_downloaded: 0,
            initial_elapsed_secs: 0,
            initial_seeding_secs: 0,
            stop_ratio: Some(2.0),
            stop_uploaded: None,
            stop_downloaded: Some(1.5),
            stop_time: Some(12.0),
            idle_when_no_leechers: true,
            idle_when_no_seeders: true,
            post_stop_action: PostStopActionArg::StopSeeding,
            no_randomize: true,
            random_range: 35.0,
            randomize_ratio: true,
            random_ratio_range: 5.0,
            progressive: true,
            target_upload: Some(400.0),
            target_download: Some(90.0),
            progressive_duration: 6.0,
            json_mode: true,
            stats_interval: 1,
            save_session: true,
            info_hash: "ab".to_string(),
            torrent_name: "t".to_string(),
            torrent_size: 1024,
            config_path: None,
            trackers: vec!["https://other.test/announce".to_string()],
            tracker_error_action: crate::cli::TrackerErrorActionArg::Stop,
            scrape_interval: 120,
            proxy: None,
        }
    }

    #[test]
    fn resume_restores_every_option_of_the_run() {
        let original = config();
        let stats =
            rustatio_core::RatioFaker::stats_from_config(&super::create_faker_config(&original));
        let session = original.session_with(&stats);
        assert_eq!(session.options, original.run_options());

        // A resume starts from the defaults of the command line, then takes the session's
        let mut resumed = config();
        resumed.apply_run_options(&RunOptions::default());
        assert_ne!(resumed.run_options(), original.run_options());
        resumed.apply_run_options(&session.options);
        assert_eq!(resumed.run_options(), original.run_options());
    }

    #[test]
    fn a_session_can_be_resumed_from_another_folder() {
        let mut config = config();
        config.torrent_path = "sub/t.torrent".into();
        let stats =
            rustatio_core::RatioFaker::stats_from_config(&super::create_faker_config(&config));
        let saved = std::path::PathBuf::from(config.session_with(&stats).torrent_path);
        assert!(saved.is_absolute() && saved.ends_with("sub/t.torrent"), "{}", saved.display());
    }

    #[test]
    fn the_drawn_ratio_is_the_one_reached() {
        let config = config();
        let mut stats =
            rustatio_core::RatioFaker::stats_from_config(&super::create_faker_config(&config));
        stats.effective_stop_at_ratio = Some(1.9);
        stats.ratio = 1.9;
        // Before the fix, the base target (2.0) was compared: the stop was a "user interrupt"
        let reason = super::determine_stop_reason(&config, &stats);
        assert!(matches!(reason, crate::json::StopReason::TargetRatio), "{reason:?}");
        assert_eq!(super::target_ratio(&config, &stats), Some(1.9));
    }

    #[test]
    fn an_announce_event_has_the_interval_of_the_tracker() {
        let config = config();
        let mut stats =
            rustatio_core::RatioFaker::stats_from_config(&super::create_faker_config(&config));
        let now = std::time::Instant::now();
        stats.last_announce = Some(now);
        stats.next_announce = Some(now + std::time::Duration::from_secs(1234));
        let event = super::announce_event(&stats, crate::json::AnnounceType::Periodic);
        assert_eq!(event.interval, 1234);
    }

    #[test]
    fn the_seed_time_reason_is_given_by_the_seeding_time() {
        let mut config = config();
        config.stop_ratio = None;
        config.stop_downloaded = None;
        let mut stats =
            rustatio_core::RatioFaker::stats_from_config(&super::create_faker_config(&config));
        // 13 h run, but all of it downloading: the 12 h seed limit is not what stopped it
        stats.elapsed_time = std::time::Duration::from_hours(13);
        let reason = super::determine_stop_reason(&config, &stats);
        assert!(matches!(reason, crate::json::StopReason::UserInterrupt), "{reason:?}");
        stats.seeding_time = std::time::Duration::from_hours(12);
        let reason = super::determine_stop_reason(&config, &stats);
        assert!(matches!(reason, crate::json::StopReason::TargetSeedTime), "{reason:?}");
    }

    #[test]
    fn the_session_keeps_the_seeding_time() {
        let config = config();
        let mut stats =
            rustatio_core::RatioFaker::stats_from_config(&super::create_faker_config(&config));
        stats.elapsed_time = std::time::Duration::from_secs(901);
        stats.seeding_time = std::time::Duration::from_secs(601);
        let session = config.session_with(&stats);
        assert_eq!(session.total_seed_time_secs, 901);
        assert_eq!(session.total_seeding_secs, Some(601));
        assert_eq!(session.seeding_secs(), 601);
    }
}
