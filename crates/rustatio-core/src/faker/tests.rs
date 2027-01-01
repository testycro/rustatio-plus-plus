use super::*;

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn restored_running_session_waits_as_starting_until_announced() {
    let torrent = Arc::new(TorrentInfo {
        info_hash: [12u8; 20],
        announce: "https://tracker.test/announce".to_string(),
        announce_list: None,
        name: "pending".to_string(),
        total_size: 1024,
        piece_length: 256,
        num_pieces: 4,
        creation_date: None,
        comment: None,
        created_by: None,
        is_single_file: true,
        private: None,
        file_count: 1,
        files: Vec::new(),
    });
    let Ok(faker) = RatioFaker::new(torrent, FakerConfig::default(), None) else {
        unreachable!("valid faker")
    };
    let handle = RatioFakerHandle::new(faker);

    let mut stats = handle.stats_snapshot();
    stats.state = FakerState::Running;
    stats.elapsed_time = Duration::from_mins(1);
    handle.restore_snapshot(stats.clone()).await;
    assert!(handle.mark_pending_start().await);
    assert!(matches!(handle.stats_snapshot().state, FakerState::Starting));

    // Also when it was cut during its first announce: left "running" without any announce
    // planned, it would never be announced
    stats.elapsed_time = Duration::ZERO;
    handle.restore_snapshot(stats.clone()).await;
    assert!(handle.mark_pending_start().await);
    assert!(handle.start_or_restore().await.is_ok());
    assert_eq!(handle.state(), FakerState::Running);
    assert!(handle.stats_snapshot().next_announce.is_some());

    // Saved while stopping (shutdown cut short): restored as stopped
    stats.state = FakerState::Stopping;
    handle.restore_snapshot(stats).await;
    assert!(matches!(handle.stats_snapshot().state, FakerState::Stopped));
}

/// Local tracker answering every announce after `delay`.
#[cfg(not(target_arch = "wasm32"))]
async fn slow_tracker_handle(delay: Duration) -> RatioFakerHandle {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let Ok(listener) = tokio::net::TcpListener::bind("127.0.0.1:0").await else {
        unreachable!("bind")
    };
    let Ok(addr) = listener.local_addr() else { unreachable!("addr") };
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let _ = socket.read(&mut buf).await;
                tokio::time::sleep(delay).await;
                let body = "d8:completei1e10:incompletei1e8:intervali1800e\
5:peers6:\x01\x02\x03\x04\x1a\x5010:tracker id3:olde";
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            });
        }
    });

    let torrent = Arc::new(TorrentInfo {
        info_hash: [13u8; 20],
        announce: format!("http://{addr}/announce"),
        announce_list: None,
        name: "slow".to_string(),
        total_size: 1024,
        piece_length: 256,
        num_pieces: 4,
        creation_date: None,
        comment: None,
        created_by: None,
        is_single_file: true,
        private: None,
        file_count: 1,
        files: Vec::new(),
    });
    let Ok(faker) = RatioFaker::new(torrent, FakerConfig::default(), None) else {
        unreachable!("valid faker")
    };
    RatioFakerHandle::new(faker)
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn late_start_answer_does_not_revive_a_stopped_faker() {
    let handle = slow_tracker_handle(Duration::from_millis(300)).await;
    let starting = handle.clone();
    let start = tokio::spawn(async move { starting.start().await });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let stopping = handle.clone();
    let stop = tokio::spawn(async move { stopping.stop().await });
    while !start.is_finished() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(!matches!(handle.stats_snapshot().state, FakerState::Running));

    let _ = stop.await;
    assert!(matches!(handle.stats_snapshot().state, FakerState::Stopped));
    assert!(handle.stats_snapshot().next_announce.is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn late_answer_of_a_tracker_that_was_left_is_not_the_one_of_the_new_tracker() {
    let handle = slow_tracker_handle(Duration::from_millis(300)).await;
    let starting = handle.clone();
    let start = tokio::spawn(async move { starting.start().await });
    tokio::time::sleep(Duration::from_millis(100)).await;

    let torrent = Arc::clone(handle.inner.lock().await.get_torrent());
    let urls = ["https://new.test/announce".to_string()];
    handle.set_torrent(Arc::new(torrent.with_trackers(&urls).unwrap())).await;
    assert!(start.await.unwrap().is_ok());

    assert_eq!(handle.state(), FakerState::Running);
    assert_eq!(handle.known_peers().await, Vec::<SocketAddr>::new());
    let plan = handle.inner.lock().await.build_periodic_announce_plan();
    assert_eq!(plan.tracker_url, urls[0]);
    assert!(matches!(plan.request.event, TrackerEvent::Started));
    assert_eq!(plan.request.tracker_id, None);
}

#[test]
fn the_tracker_id_of_any_announce_is_sent_back() {
    let mut faker = sample_faker(31, FakerConfig::default());
    let with_id = |id: Option<&str>| AnnounceResponse {
        tracker_id: id.map(ToString::to_string),
        ..announce_ok()
    };
    faker.apply_periodic_announce_result(Ok(with_id(Some("one"))));
    assert_eq!(faker.tracker_id.as_deref(), Some("one"));
    // Not repeated: still the same
    faker.apply_periodic_announce_result(Ok(with_id(None)));
    assert_eq!(faker.tracker_id.as_deref(), Some("one"));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn cancelled_stop_still_ends_stopped() {
    let handle = slow_tracker_handle(Duration::from_millis(200)).await;
    let _ = handle.start().await;
    let cancelled = tokio::time::timeout(Duration::from_millis(50), handle.stop()).await;
    assert!(cancelled.is_err());
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(matches!(handle.stats_snapshot().state, FakerState::Stopped));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn a_request_dropped_on_the_way_does_not_leave_the_session_half_started() {
    let cut = Duration::from_millis(50);
    let handle = slow_tracker_handle(Duration::from_millis(200)).await;
    assert!(tokio::time::timeout(cut, handle.start()).await.is_err());
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(handle.state(), FakerState::Running);
    assert!(handle.stats_snapshot().next_announce.is_some());

    // Taken back after a restart
    let mut stats = handle.stats_snapshot();
    stats.elapsed_time = Duration::from_mins(1);
    handle.restore_snapshot(stats).await;
    assert!(handle.mark_pending_start().await);
    assert!(tokio::time::timeout(cut, handle.start_or_restore()).await.is_err());
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(handle.state(), FakerState::Running);
    assert!(handle.stats_snapshot().next_announce.is_some());

    // Stopped by its limit, during an update asked by a page
    {
        let mut guard = handle.inner.lock().await;
        guard.config.stop_at_seed_time = Some(0);
        guard.config.post_stop_action = PostStopAction::StopSeeding;
    }
    assert!(tokio::time::timeout(cut, handle.update_stats_only()).await.is_err());
    assert_eq!(handle.state(), FakerState::Stopping);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(handle.state(), FakerState::Stopped);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn a_second_start_or_stop_is_not_announced_again() {
    let handle = slow_tracker_handle(Duration::from_millis(200)).await;
    let (first, second) = tokio::join!(handle.start(), handle.start_or_restore());
    assert!(first.is_ok() && second.is_ok());
    assert_eq!(handle.stats_snapshot().announce_count, 1);

    let epoch = handle.inner.lock().await.epoch;
    let (first, second) = tokio::join!(handle.stop(), handle.stop());
    assert!(first.is_ok() && second.is_ok());
    assert_eq!(handle.state(), FakerState::Stopped);
    assert_eq!(handle.stats_snapshot().announce_count, 2);
    // The second one waited for the first instead of beginning another
    assert_eq!(handle.inner.lock().await.epoch, epoch + 1);
}

#[test]
fn a_torrent_stopped_by_hand_during_an_error_stays_stopped_after_a_restart() {
    let stop =
        FakerConfig { tracker_error_action: TrackerErrorAction::Stop, ..FakerConfig::default() };
    for config in [FakerConfig::default(), stop.clone()] {
        let mut faker = sample_faker(32, config.clone());
        faker.stats.state = FakerState::Running;
        faker.stats.tracker_error = Some("Tracker unavailable".to_string());
        assert!(faker.begin_stop().is_some());
        faker.apply_stop_result(Err(http_error()));

        let mut restored = sample_faker(32, config);
        restored.restore_runtime(faker.stats_snapshot());
        assert!(!restored.can_retry_tracker());
        assert_eq!(restored.stats.tracker_retry_at_ms, None);
    }

    // Stopped by the error itself: still taken back
    let mut faker = sample_faker(33, stop.clone());
    faker.stats.state = FakerState::Running;
    faker.apply_tracker_error(&http_error());
    let mut restored = sample_faker(33, stop);
    restored.restore_runtime(faker.stats_snapshot());
    assert!(restored.can_retry_tracker());
}

#[test]
fn another_client_is_announced_as_a_new_peer() {
    let mut faker = sample_faker(34, FakerConfig::default());
    faker.apply_start_result(Ok(announce_ok()));
    faker.tracker_id = Some("old".to_string());
    let event = |faker: &mut RatioFaker| faker.build_periodic_announce_plan().request.event;
    assert!(matches!(event(&mut faker), TrackerEvent::None));

    let config = FakerConfig {
        client_type: ClientType::new("transmission".to_string()),
        client_version: None,
        ..FakerConfig::default()
    };
    faker.update_config(config, None).unwrap();
    assert!(matches!(event(&mut faker), TrackerEvent::Started));
    assert_eq!(faker.build_periodic_announce_plan().request.tracker_id, None);
}

#[test]
fn a_limit_changed_while_the_torrent_is_not_idling_is_followed() {
    let config = FakerConfig {
        stop_at_ratio: Some(2.0),
        completion_percent: 100.0,
        ..FakerConfig::default()
    };
    // Paused, then with a tracker error: the idling is no longer shown
    for state in [FakerState::Paused, FakerState::Running] {
        let mut faker = sample_faker(74, config.clone());
        faker.stats.state = state;
        faker.stats.ratio = 3.0;
        faker.stats.stop_condition_met = true;
        let lifted = FakerConfig { stop_at_ratio: Some(5.0), ..config.clone() };
        faker.update_config(lifted, None).unwrap();
        assert!(!faker.stats.stop_condition_met);
    }

    // Held, then told to stop at the limit instead
    let mut faker = sample_faker(75, config.clone());
    faker.stats.state = FakerState::Running;
    faker.set_initial_uploaded(4096);
    faker.stats.stop_condition_met = true;
    faker.stats.is_idling = true;
    faker.stats.idling_reason = Some("stop_condition_met".to_string());
    let stops = FakerConfig { post_stop_action: PostStopAction::StopSeeding, ..config };
    faker.update_config(stops, None).unwrap();
    assert!(faker.tick(Instant::now()).stop);
}

#[test]
fn the_progress_of_a_stopped_torrent_follows_its_new_limits() {
    let config = FakerConfig { completion_percent: 100.0, ..FakerConfig::default() };
    let mut faker = sample_faker(77, config.clone());
    faker.set_initial_uploaded(2048);
    let limits = [(4096, 50.0), (1024, 100.0)];
    for (stop_at_uploaded, progress) in limits {
        let stop_at_uploaded = Some(stop_at_uploaded);
        faker.update_config(FakerConfig { stop_at_uploaded, ..config.clone() }, None).unwrap();
        assert!((faker.stats.upload_progress - progress).abs() < 0.01);
    }
    faker.update_config(config, None).unwrap();
    assert!(faker.stats.upload_progress.abs() < 0.01);
}

#[test]
fn a_huge_time_left_is_not_a_panic() {
    let mut stats = sample_faker(76, FakerConfig::default()).stats_snapshot();
    stats.left = u64::MAX;
    stats.average_download_rate = 1e-300;
    let config = FakerConfig::default();
    RatioFaker::update_progress_and_eta_with_size(&mut stats, &config, u64::MAX);
    assert_eq!(stats.eta_download_completion, None);
}

#[test]
fn changing_a_setting_keeps_the_others() {
    let config = FakerConfig { upload_rate: 10.0, port: 5000, ..FakerConfig::default() };
    let next = config.with_changes(&serde_json::json!({ "upload_rate": 0 })).unwrap();
    assert!(next.upload_rate.abs() < f64::EPSILON);
    assert_eq!((next.port, next.target_upload_rate), (5000, None));
    assert!(config.with_changes(&serde_json::json!({ "upload_rate": "x" })).is_err());
}

#[test]
fn the_target_follows_a_rate_changed_with_progressive_rates() {
    let config = FakerConfig {
        progressive_rates: true,
        target_upload_rate: Some(50.0),
        target_download_rate: Some(80.0),
        ..FakerConfig::default()
    };
    let next = config.with_changes(&serde_json::json!({ "upload_rate": 1.1 })).unwrap();
    assert_eq!((next.target_upload_rate, next.target_download_rate), (Some(1.1), Some(80.0)));
    let both = serde_json::json!({ "upload_rate": 5, "target_upload_rate": 9 });
    assert_eq!(config.with_changes(&both).unwrap().target_upload_rate, Some(9.0));
}

#[tokio::test]
async fn only_an_active_session_is_paused_and_a_paused_one_resumed() {
    let handle = RatioFakerHandle::new(sample_faker(81, FakerConfig::default()));
    assert!(handle.pause_active().await.is_err());
    assert!(handle.resume_paused().await.is_err());
    assert_eq!(handle.state(), FakerState::Stopped);

    handle.inner.lock().await.stats.state = FakerState::Running;
    for _ in 0..2 {
        handle.pause_active().await.unwrap();
        assert_eq!(handle.state(), FakerState::Paused);
    }
    for _ in 0..2 {
        handle.resume_paused().await.unwrap();
        assert_eq!(handle.state(), FakerState::Running);
    }
}

#[tokio::test]
async fn a_start_during_the_automatic_stop_wins() {
    let handle = slow_tracker_handle(Duration::from_millis(300)).await;
    {
        let mut guard = handle.inner.lock().await;
        guard.stats.state = FakerState::Running;
        guard.config.stop_at_seed_time = Some(0);
        guard.config.post_stop_action = PostStopAction::StopSeeding;
    }
    let updating = handle.clone();
    let update = tokio::spawn(async move { updating.update_stats_only().await });
    while handle.inner.lock().await.stats.state != FakerState::Stopping {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    handle.inner.lock().await.config.stop_at_seed_time = None;
    handle.start().await.unwrap();
    update.await.unwrap().unwrap();
    assert_eq!(handle.state(), FakerState::Running);
}

#[test]
fn a_new_stop_ratio_drops_the_precomputed_one() {
    let config = FakerConfig {
        randomize_ratio: true,
        stop_at_ratio: Some(9.0),
        effective_stop_at_ratio: Some(9.4),
        ..FakerConfig::default()
    };
    let next = config.with_changes(&serde_json::json!({ "stop_at_ratio": 5 })).unwrap();
    assert_eq!((next.stop_at_ratio, next.effective_stop_at_ratio), (Some(5.0), None));
    let other = config.with_changes(&serde_json::json!({ "port": 1 })).unwrap();
    assert_eq!(other.effective_stop_at_ratio, Some(9.4));
}

#[test]
fn a_drawn_stop_ratio_survives_the_other_changes() {
    let config = FakerConfig {
        randomize_ratio: true,
        random_ratio_range_percent: 50.0,
        stop_at_ratio: Some(4.0),
        ..FakerConfig::default()
    };
    let mut faker = sample_faker(71, config.clone());
    let drawn = faker.stats.effective_stop_at_ratio;
    for port in 1..20 {
        faker.update_config(FakerConfig { port, ..config.clone() }, None).unwrap();
        assert_eq!(faker.stats.effective_stop_at_ratio, drawn);
    }
}

#[test]
fn a_torrent_held_by_a_limit_goes_on_when_the_limit_is_lifted() {
    let config = FakerConfig { stop_at_ratio: Some(2.0), ..FakerConfig::default() };
    let mut faker = sample_faker(73, config.clone());
    faker.stats.state = FakerState::Running;
    faker.stats.ratio = 3.0;
    faker.stats.stop_condition_met = true;
    faker.stats.is_idling = true;
    faker.stats.idling_reason = Some("stop_condition_met".to_string());

    // Another setting, or a limit still too low: it stays held
    faker.update_config(FakerConfig { port: 7000, ..config.clone() }, None).unwrap();
    assert!(faker.stats.stop_condition_met && faker.stats.is_idling);
    let low = FakerConfig { stop_at_ratio: Some(2.5), ..config.clone() };
    faker.update_config(low, None).unwrap();
    assert!(faker.stats.stop_condition_met);

    faker.update_config(FakerConfig { stop_at_ratio: None, ..config }, None).unwrap();
    assert!(!faker.stats.stop_condition_met && !faker.stats.is_idling);
    assert_eq!(faker.stats.idling_reason, None);
}

#[test]
fn changing_a_setting_never_moves_a_download() {
    let config = FakerConfig { completion_percent: 40.0, ..FakerConfig::default() };
    let mut faker = sample_faker(72, config.clone());
    let size = faker.torrent.total_size;
    faker.stats.left = size / 3 + 1;
    faker.stats.torrent_completion = ((size - faker.stats.left) as f64 / size as f64) * 100.0;
    let left = faker.stats.left;
    let live = faker.stats.torrent_completion;
    let same = FakerConfig { completion_percent: live, port: 7000, ..config.clone() };
    faker.update_config(same, None).unwrap();
    assert_eq!(faker.stats.left, left);
    faker.update_config(FakerConfig { completion_percent: 100.0, ..config }, None).unwrap();
    assert_eq!(faker.stats.left, 0);
}

#[test]
fn a_target_equal_to_the_rate_is_climbed_to_from_half() {
    assert!((RatioFaker::ramp_start(50.0, 50.0) - 25.0).abs() < f64::EPSILON);
    assert!((RatioFaker::ramp_start(20.0, 50.0) - 20.0).abs() < f64::EPSILON);
    assert!(RatioFaker::ramp_start(0.0, 0.0).abs() < f64::EPSILON);
}

#[test]
fn history_keeps_only_the_last_points() {
    let mut history: Vec<u64> = (0..70).collect();
    RatioFaker::add_to_history(&mut history, 70);
    assert_eq!(history.len(), HISTORY_LEN);
    assert_eq!(history.first(), Some(&11));
    assert_eq!(history.last(), Some(&70));

    let mut short = vec![1.0, 2.0];
    RatioFaker::add_to_history(&mut short, 3.0);
    assert_eq!(short, vec![1.0, 2.0, 3.0]);
}

#[test]
fn test_faker_config_default() {
    let config = FakerConfig::default();
    assert_eq!(config.upload_rate, 50.0);
    assert_eq!(config.download_rate, 100.0);
    assert!(!config.vpn_port_sync);
    assert_eq!(config.update_interval_seconds, 5);
}

#[test]
fn a_preset_without_client_takes_the_default_client_and_keeps_its_port() {
    let default = crate::default_client_definition();
    let preset = PresetSettings {
        port: Some(1234),
        selected_client_version: Some("0.0.1".to_string()),
        use_latest_client_version: Some(false),
        ..PresetSettings::default()
    };
    let config: FakerConfig = preset.into();
    assert_eq!(config.client_type.id(), default.id);
    assert_eq!(config.client_version, Some(default.default_version.clone()));
    // The port of the preset is kept without client too
    assert_eq!(config.port, 1234);
    let no_port: FakerConfig = PresetSettings::default().into();
    assert_eq!(no_port.port, default.default_port.unwrap_or(6881));

    // A client that no longer exists counts as no client
    let deleted = PresetSettings {
        selected_client: Some(ClientType::new("deleted-client")),
        port: Some(1234),
        ..PresetSettings::default()
    };
    let config: FakerConfig = deleted.into();
    assert_eq!(config.client_type.id(), default.id);
    assert_eq!(config.port, 1234);
}

#[test]
fn a_preset_client_brings_its_own_version_and_port() {
    let transmission = crate::client_definition("transmission");
    assert!(transmission.is_some());
    let Some(transmission) = transmission else {
        return;
    };
    let oldest = transmission.versions.last().cloned();
    let preset = |port, version: Option<String>, latest| PresetSettings {
        selected_client: Some(ClientType::new("transmission")),
        selected_client_version: version,
        use_latest_client_version: latest,
        port,
        ..PresetSettings::default()
    };

    // No port in the preset: the port of the client
    let config: FakerConfig = preset(None, None, None).into();
    assert_eq!(config.port, transmission.default_port.unwrap_or(6881));
    assert_eq!(config.client_version, transmission.versions.first().cloned());
    // The port of the preset wins over the port of the client
    let config: FakerConfig = preset(Some(7000), None, None).into();
    assert_eq!(config.port, 7000);
    // A pinned version is kept, otherwise the newest one is used
    let config: FakerConfig = preset(None, oldest.clone(), Some(false)).into();
    assert_eq!(config.client_version, oldest);
    let config: FakerConfig = preset(None, oldest, Some(true)).into();
    assert_eq!(config.client_version, transmission.versions.first().cloned());
    // A pinned version the client no longer lists falls back on the newest one
    let config: FakerConfig = preset(None, Some("0.0.1".to_string()), Some(false)).into();
    assert_eq!(config.client_version, transmission.versions.first().cloned());
}

#[test]
fn with_default_client_sets_the_client_version_and_port() {
    let default = crate::default_client_definition();
    let config = FakerConfig { port: 1, ..FakerConfig::default() }.with_default_client();
    assert_eq!(config.client_type.id(), default.id);
    assert_eq!(config.client_version, Some(default.default_version));
    assert_eq!(config.port, default.default_port.unwrap_or(6881));
}

#[test]
fn test_preset_settings_to_faker_config_defaults() {
    let preset = PresetSettings::default();
    let config: FakerConfig = preset.into();

    assert_eq!(config.upload_rate, 50.0);
    assert_eq!(config.download_rate, 100.0);
    assert_eq!(config.port, 6881);
    assert!(!config.vpn_port_sync);
    assert_eq!(config.client_type, ClientType::new("qbittorrent"));
    assert_eq!(config.completion_percent, 100.0);
    assert!(config.randomize_rates);
    assert_eq!(config.random_range_percent, 20.0);
    assert!(!config.randomize_ratio);
    assert_eq!(config.random_ratio_range_percent, 10.0);
    assert!(config.stop_at_ratio.is_none());
    assert!(config.stop_at_uploaded.is_none());
    assert!(!config.progressive_rates);
    assert_eq!(config.update_interval_seconds, 5);
}

#[test]
fn test_preset_settings_to_faker_config_with_values() {
    let preset = PresetSettings {
        upload_rate: Some(100.0),
        download_rate: Some(200.0),
        port: Some(51413),
        vpn_port_sync: Some(true),
        selected_client: Some(ClientType::new("transmission")),
        completion_percent: Some(50.0),
        randomize_rates: Some(false),
        stop_at_ratio_enabled: Some(true),
        stop_at_ratio: Some(2.5),
        stop_at_uploaded_enabled: Some(true),
        stop_at_uploaded_gb: Some(10.0),
        stop_at_seed_time_enabled: Some(true),
        stop_at_seed_time_hours: Some(24.0),
        progressive_rates_enabled: Some(true),
        target_upload_rate: Some(500.0),
        progressive_duration_hours: Some(2.0),
        update_interval_seconds: Some(30),
        ..Default::default()
    };
    let config: FakerConfig = preset.into();

    assert_eq!(config.upload_rate, 100.0);
    assert_eq!(config.download_rate, 200.0);
    assert_eq!(config.port, 51413);
    assert!(config.vpn_port_sync);
    assert_eq!(config.client_type, ClientType::new("transmission"));
    assert_eq!(config.completion_percent, 50.0);
    assert!(!config.randomize_rates);
    assert_eq!(config.stop_at_ratio, Some(2.5));
    // 10 GB in bytes
    assert_eq!(config.stop_at_uploaded, Some(10 * 1024 * 1024 * 1024));
    // 24 hours in seconds
    assert_eq!(config.stop_at_seed_time, Some(24 * 3600));
    assert!(config.progressive_rates);
    assert_eq!(config.target_upload_rate, Some(500.0));
    // 2 hours in seconds
    assert_eq!(config.progressive_duration, 2 * 3600);
    assert_eq!(config.update_interval_seconds, 30);
}

#[test]
fn test_preset_settings_size_limits_use_the_interface_names() {
    let json = r#"{"stopAtUploadedEnabled":true,"stopAtUploadedGB":10.0,
        "stopAtDownloadedEnabled":true,"stopAtDownloadedGB":2.0}"#;
    let preset: PresetSettings = serde_json::from_str(json).unwrap_or_default();
    assert_eq!(preset.stop_at_uploaded_gb, Some(10.0));
    assert_eq!(preset.stop_at_downloaded_gb, Some(2.0));

    let config: FakerConfig = preset.clone().into();
    assert_eq!(config.stop_at_uploaded, Some(10 * 1024 * 1024 * 1024));
    assert_eq!(config.stop_at_downloaded, Some(2 * 1024 * 1024 * 1024));

    let saved = serde_json::to_value(&preset).unwrap_or_default();
    assert_eq!(saved["stopAtUploadedGB"], 10.0);
    assert_eq!(saved["stopAtDownloadedGB"], 2.0);
    assert!(saved.get("stopAtUploadedGb").is_none());
}

#[test]
fn test_preset_settings_keep_the_scrape_interval() {
    let preset: PresetSettings =
        serde_json::from_str(r#"{"scrapeInterval":120}"#).unwrap_or_default();
    assert_eq!(preset.scrape_interval, Some(120.0));
    let config: FakerConfig = preset.clone().into();
    assert_eq!(config.scrape_interval, 120);

    let saved = serde_json::to_value(&preset).unwrap_or_default();
    assert_eq!(saved["scrapeInterval"], 120.0);

    let missing: FakerConfig = PresetSettings::default().into();
    assert_eq!(missing.scrape_interval, 60);
    let invalid: FakerConfig =
        PresetSettings { scrape_interval: Some(0.0), ..PresetSettings::default() }.into();
    assert_eq!(invalid.scrape_interval, 60);
}

#[test]
fn test_preset_settings_still_read_the_old_size_limit_names() {
    let json = r#"{"stopAtUploadedGb":5.0,"stopAtDownloadedGb":1.0}"#;
    let preset: PresetSettings = serde_json::from_str(json).unwrap_or_default();
    assert_eq!(preset.stop_at_uploaded_gb, Some(5.0));
    assert_eq!(preset.stop_at_downloaded_gb, Some(1.0));
}

#[test]
fn test_preset_settings_disabled_stop_conditions() {
    let preset = PresetSettings {
        stop_at_ratio_enabled: Some(false),
        stop_at_ratio: Some(2.0),
        stop_at_uploaded_enabled: Some(false),
        stop_at_uploaded_gb: Some(50.0),
        ..Default::default()
    };
    let config: FakerConfig = preset.into();

    // Even though values are set, they should be None because enabled is false
    assert!(config.stop_at_ratio.is_none());
    assert!(config.stop_at_uploaded.is_none());
}

#[test]
fn test_faker_config_deserializes_missing_vpn_port_sync_as_false() {
    let json = r#"{
        "upload_rate": 50.0,
        "download_rate": 100.0,
        "port": 6881,
        "client_type": "qbittorrent",
        "client_version": null,
        "initial_uploaded": 0,
        "initial_downloaded": 0,
        "completion_percent": 100.0,
        "num_want": 50,
        "randomize_rates": true,
        "random_range_percent": 20.0,
        "randomize_ratio": false,
        "random_ratio_range_percent": 10.0,
        "stop_at_ratio": null,
        "effective_stop_at_ratio": null,
        "stop_at_uploaded": null,
        "stop_at_downloaded": null,
        "stop_at_seed_time": null,
        "idle_when_no_leechers": false,
        "idle_when_no_seeders": false,
        "scrape_interval": 60,
        "progressive_rates": false,
        "target_upload_rate": null,
        "target_download_rate": null,
        "progressive_duration": 3600
    }"#;

    let parsed = serde_json::from_str::<FakerConfig>(json);
    assert!(parsed.is_ok());
    let parsed = parsed.unwrap_or_default();
    assert!(!parsed.vpn_port_sync);
}

#[test]
fn update_config_uses_precomputed_effective_stop_ratio() {
    let torrent = Arc::new(TorrentInfo {
        info_hash: [7u8; 20],
        announce: "https://tracker.test/announce".to_string(),
        announce_list: None,
        name: "sample".to_string(),
        total_size: 1024,
        piece_length: 256,
        num_pieces: 4,
        creation_date: None,
        comment: None,
        created_by: None,
        is_single_file: true,
        private: None,
        file_count: 1,
        files: Vec::new(),
    });

    let faker = RatioFaker::new(
        torrent,
        FakerConfig {
            stop_at_ratio: Some(2.0),
            randomize_ratio: true,
            effective_stop_at_ratio: Some(1.8689),
            ..FakerConfig::default()
        },
        None,
    );
    assert!(faker.is_ok());
    let mut faker = faker.unwrap_or_else(|_| panic!("failed to create faker"));

    let updated = faker.update_config(
        FakerConfig {
            stop_at_ratio: Some(2.0),
            randomize_ratio: true,
            effective_stop_at_ratio: Some(1.8689),
            ..FakerConfig::default()
        },
        None,
    );
    assert!(updated.is_ok());

    assert_eq!(faker.config.stop_at_ratio, Some(1.8689));
    assert_eq!(faker.stats.effective_stop_at_ratio, Some(1.8689));
}

#[test]
fn start_resets_session_stats_but_keeps_cumulative_ratio_progress() {
    let torrent = Arc::new(TorrentInfo {
        info_hash: [9u8; 20],
        announce: "https://tracker.test/announce".to_string(),
        announce_list: None,
        name: "sample".to_string(),
        total_size: 1024,
        piece_length: 256,
        num_pieces: 4,
        creation_date: None,
        comment: None,
        created_by: None,
        is_single_file: true,
        private: None,
        file_count: 1,
        files: Vec::new(),
    });

    let faker = RatioFaker::new(
        torrent,
        FakerConfig {
            initial_uploaded: 10 * 1024,
            initial_downloaded: 5 * 1024,
            completion_percent: 100.0,
            stop_at_ratio: Some(20.0),
            ..FakerConfig::default()
        },
        None,
    );
    assert!(faker.is_ok());
    let mut faker = faker.unwrap_or_else(|_| panic!("failed to create faker"));

    faker.stats.session_uploaded = 1234;
    faker.stats.session_downloaded = 567;
    faker.stats.session_ratio = 1.5;
    faker.stats.ratio_progress = 42.0;
    faker.stats.announce_count = 9;

    let plan = faker.begin_start();
    assert!(plan.is_some());
    assert_eq!(faker.stats.session_uploaded, 0);
    assert_eq!(faker.stats.session_downloaded, 0);
    assert_eq!(faker.stats.session_ratio, 0.0);
    assert_eq!(faker.stats.ratio_progress, 50.0);
    assert_eq!(faker.stats.announce_count, 0);
    assert!(faker.stats.ratio > 0.0);
    assert!(!faker.check_stop_conditions(&faker.stats));
}

#[test]
fn tick_stops_without_extra_transfer_when_condition_already_met() {
    let torrent = Arc::new(TorrentInfo {
        info_hash: [11u8; 20],
        announce: "https://tracker.test/announce".to_string(),
        announce_list: None,
        name: "sample".to_string(),
        total_size: 1024,
        piece_length: 256,
        num_pieces: 4,
        creation_date: None,
        comment: None,
        created_by: None,
        is_single_file: true,
        private: None,
        file_count: 1,
        files: Vec::new(),
    });

    let faker = RatioFaker::new(
        torrent,
        FakerConfig {
            stop_at_ratio: Some(1.0),
            initial_uploaded: 2048,
            completion_percent: 100.0,
            ..FakerConfig::default()
        },
        None,
    );
    assert!(faker.is_ok());
    let mut faker = faker.unwrap_or_else(|_| panic!("failed to create faker"));

    faker.stats.state = FakerState::Running;
    faker.stats.ratio = 2.0;
    faker.last_update =
        faker.last_update.checked_sub(Duration::from_secs(5)).unwrap_or_else(Instant::now);

    let uploaded_before = faker.stats.uploaded;
    let downloaded_before = faker.stats.downloaded;

    let outcome = faker.tick(Instant::now());

    assert!(outcome.stop);
    assert_eq!(faker.stats.uploaded, uploaded_before);
    assert_eq!(faker.stats.downloaded, downloaded_before);
    assert_eq!(faker.stats.current_upload_rate, 0.0);
    assert_eq!(faker.stats.current_download_rate, 0.0);
}

#[test]
fn tracker_error_message_marks_missing_torrents_as_invalid() {
    let message = RatioFaker::tracker_error_message(&TrackerError::TrackerFailure(
        "Torrent not registered here".to_string(),
    ));

    assert_eq!(message, "Torrent not found on tracker");
}

fn sample_faker(hash: u8, config: FakerConfig) -> RatioFaker {
    let torrent = Arc::new(TorrentInfo {
        info_hash: [hash; 20],
        announce: "https://tracker.test/announce".to_string(),
        announce_list: None,
        name: "sample".to_string(),
        total_size: 1024,
        piece_length: 256,
        num_pieces: 4,
        creation_date: None,
        comment: None,
        created_by: None,
        is_single_file: true,
        private: None,
        file_count: 1,
        files: Vec::new(),
    });

    RatioFaker::new(torrent, config, None).unwrap_or_else(|_| panic!("failed to create faker"))
}

fn http_error() -> FakerError {
    FakerError::TrackerError(TrackerError::HttpError("connection refused".to_string()))
}

fn announce_ok() -> AnnounceResponse {
    AnnounceResponse {
        interval: 1800,
        min_interval: None,
        tracker_id: None,
        complete: Some(12),
        incomplete: Some(4),
        warning: None,
        peers: Vec::new(),
    }
}

#[test]
fn editing_the_trackers_never_brings_an_announce_forward() {
    let mut faker = sample_faker(30, FakerConfig::default());
    let next = Some(Instant::now() + Duration::from_mins(10));
    faker.stats.announce_count = 1;
    faker.stats.last_announce = Some(Instant::now());
    faker.stats.next_announce = next;

    let with = |faker: &RatioFaker, url: &str| {
        Arc::new(faker.torrent.with_trackers(&[url.to_string()]).unwrap_or_default())
    };
    faker.set_torrent(with(&faker, "https://new.test/key1/announce"));
    assert_eq!(faker.stats.next_announce, next);
    let plan = faker.build_periodic_announce_plan();
    assert_eq!(plan.tracker_url, "https://new.test/key1/announce");
    assert!(matches!(plan.request.event, TrackerEvent::Started));

    // Another passkey on the same tracker: the session goes on
    faker.stats.last_announce = Some(Instant::now());
    faker.set_torrent(with(&faker, "https://new.test/key2/announce"));
    assert_eq!(faker.stats.next_announce, next);
    let plan = faker.build_periodic_announce_plan();
    assert_eq!(plan.tracker_url, "https://new.test/key2/announce");
    assert!(matches!(plan.request.event, TrackerEvent::None));
}

#[test]
fn tracker_invalid_keeps_faker_running_and_clears_runtime_rates() {
    let mut faker = sample_faker(30, FakerConfig::default());

    faker.stats.state = FakerState::Running;
    faker.stats.is_idling = true;
    faker.stats.idling_reason = Some("no_leechers".to_string());
    faker.stats.current_upload_rate = 123.0;
    faker.stats.current_download_rate = 45.0;
    faker.stats.last_announce = Some(Instant::now());
    faker.stats.next_announce = Some(Instant::now() + Duration::from_mins(10));

    faker.apply_tracker_error(&FakerError::TrackerError(TrackerError::InvalidResponse(
        "Torrent deleted".to_string(),
    )));

    assert!(matches!(faker.stats.state, FakerState::Running));
    assert_eq!(faker.stats.tracker_error.as_deref(), Some("Torrent not found on tracker"));
    assert!(!faker.stats.is_idling);
    assert!(faker.stats.idling_reason.is_none());
    assert_eq!(faker.stats.current_upload_rate, 0.0);
    assert_eq!(faker.stats.current_download_rate, 0.0);
    assert!(faker.stats.last_announce.is_some());
    assert_eq!(faker.stats.tracker_retry_attempt, 1);

    // The previous schedule is replaced by the first backoff step (30s)
    let Some(next) = faker.stats.next_announce else {
        panic!("a retry announce must be scheduled");
    };
    assert!(next > Instant::now());
    assert!(next <= Instant::now() + Duration::from_secs(31));
}

#[test]
fn tracker_unreachable_keeps_faker_running_and_arms_retry() {
    let mut faker = sample_faker(31, FakerConfig::default());

    faker.stats.state = FakerState::Running;
    faker.stats.current_upload_rate = 123.0;
    faker.stats.current_download_rate = 45.0;
    faker.stats.next_announce = Some(Instant::now() + Duration::from_mins(10));

    faker.apply_tracker_error(&http_error());

    assert!(matches!(faker.stats.state, FakerState::Running));
    assert_eq!(faker.stats.tracker_error.as_deref(), Some("Tracker unavailable"));
    assert_eq!(faker.stats.tracker_retry_attempt, 1);
    assert!(faker.stats.tracker_retry_at_ms.is_some());
    assert_eq!(faker.stats.current_upload_rate, 0.0);
    assert_eq!(faker.stats.current_download_rate, 0.0);
    assert!(faker.stats.next_announce.is_some_and(|next| next > Instant::now()));
}

#[test]
fn tracker_missing_arms_retry_without_stopping() {
    let mut faker = sample_faker(32, FakerConfig::default());
    faker.stats.state = FakerState::Running;

    faker.apply_tracker_error(&FakerError::TrackerError(TrackerError::TrackerFailure(
        "Torrent deleted".to_string(),
    )));

    assert_eq!(faker.stats.tracker_error.as_deref(), Some("Torrent not found on tracker"));
    assert!(matches!(faker.stats.state, FakerState::Running));
    assert_eq!(faker.stats.tracker_retry_attempt, 1);
    assert!(faker.stats.tracker_retry_at_ms.is_some());
    assert!(!faker.can_retry_tracker());
}

#[test]
fn successful_announce_clears_tracker_retry_state() {
    let mut faker = sample_faker(33, FakerConfig::default());
    faker.stats.state = FakerState::Running;

    faker.apply_tracker_error(&http_error());
    assert_eq!(faker.stats.tracker_retry_attempt, 1);

    faker.apply_periodic_announce_result(Ok(announce_ok()));

    assert!(matches!(faker.stats.state, FakerState::Running));
    assert!(faker.stats.tracker_error.is_none());
    assert_eq!(faker.stats.tracker_retry_attempt, 0);
    assert!(faker.stats.tracker_retry_at_ms.is_none());
    assert_eq!(faker.stats.seeders, 12);
    assert_eq!(faker.stats.leechers, 4);
    assert_eq!(faker.stats.announce_count, 1);
    // Back on the tracker's announce interval
    assert!(faker
        .stats
        .next_announce
        .is_some_and(|next| next > Instant::now() + Duration::from_secs(1700)));
}

#[test]
fn tracker_retry_delay_is_fixed() {
    for attempt in [1, 2, 3, 4, 5, 50] {
        assert_eq!(RatioFaker::tracker_retry_delay_secs(TrackerErrorAction::Retry, attempt), 30);
    }
}

#[test]
fn tracker_retry_delay_stays_fixed_after_many_failures() {
    let mut faker = sample_faker(34, FakerConfig::default());
    faker.stats.state = FakerState::Running;

    for _ in 0..6 {
        faker.apply_tracker_error(&http_error());
    }

    assert_eq!(faker.stats.tracker_retry_attempt, 6);
    let retry_at = faker.stats.tracker_retry_at_ms.unwrap_or_default();
    let now = RatioFaker::current_timestamp_millis();
    let delay_ms = retry_at.saturating_sub(now);
    assert!(delay_ms <= 30_000);
    assert!(delay_ms > 0);
    assert!(faker.stats.next_announce.is_some_and(|next| {
        next > Instant::now() + Duration::from_secs(25)
            && next <= Instant::now() + Duration::from_secs(31)
    }));
}

#[test]
fn tracker_announce_failures_keep_fixed_delay() {
    let mut faker = sample_faker(35, FakerConfig::default());
    faker.stats.state = FakerState::Running;

    faker.apply_periodic_announce_result(Err(http_error()));
    assert_eq!(faker.stats.tracker_retry_attempt, 1);
    assert!(matches!(faker.stats.state, FakerState::Running));

    faker.apply_periodic_announce_result(Err(http_error()));
    assert_eq!(faker.stats.tracker_retry_attempt, 2);
    assert!(faker.stats.next_announce.is_some_and(|next| {
        next > Instant::now() + Duration::from_secs(25)
            && next <= Instant::now() + Duration::from_secs(31)
    }));

    faker.apply_periodic_announce_result(Err(http_error()));
    assert_eq!(faker.stats.tracker_retry_attempt, 3);
    assert!(faker.stats.next_announce.is_some_and(|next| {
        next > Instant::now() + Duration::from_secs(25)
            && next <= Instant::now() + Duration::from_secs(31)
    }));
    assert!(matches!(faker.stats.state, FakerState::Running));
}

#[test]
fn start_failure_keeps_faker_running_and_retries_for_tracker_issues() {
    let mut faker = sample_faker(36, FakerConfig::default());

    faker.begin_start();
    faker.apply_start_result(Err(http_error()));

    assert!(matches!(faker.stats.state, FakerState::Running));
    assert_eq!(faker.stats.tracker_error.as_deref(), Some("Tracker unavailable"));
    assert_eq!(faker.stats.tracker_retry_attempt, 1);
    assert!(faker.stats.next_announce.is_some_and(|next| {
        next > Instant::now() && next <= Instant::now() + Duration::from_secs(31)
    }));
}

#[test]
fn tick_while_tracker_down_keeps_seed_clock_and_retries_announce() {
    let mut faker =
        sample_faker(37, FakerConfig { initial_elapsed_secs: 600, ..FakerConfig::default() });
    faker.begin_session(Instant::now());
    faker.stats.state = FakerState::Running;
    faker.apply_tracker_error(&http_error());

    let uploaded_before = faker.stats.uploaded;
    let downloaded_before = faker.stats.downloaded;

    // Backoff delay not elapsed yet: no announce, no transfer, no stop
    let outcome = faker.tick(Instant::now());
    assert!(!outcome.announce_due);
    assert!(!outcome.scrape_due);
    assert!(!outcome.completed);
    assert!(!outcome.stop);

    // Backoff delay elapsed: the retry announce is due
    faker.stats.next_announce =
        Some(Instant::now().checked_sub(Duration::from_secs(1)).unwrap_or_else(Instant::now));
    let outcome = faker.tick(Instant::now());
    assert!(outcome.announce_due);
    assert!(!outcome.stop);

    // The seed clock kept running from the saved time, nothing was transferred
    assert!(faker.stats.elapsed_time >= Duration::from_mins(10));
    assert_eq!(faker.stats.uploaded, uploaded_before);
    assert_eq!(faker.stats.downloaded, downloaded_before);
    assert_eq!(faker.stats.current_upload_rate, 0.0);
    assert_eq!(faker.stats.current_download_rate, 0.0);
}

#[test]
fn tick_while_tracker_down_without_schedule_retries_immediately() {
    let mut faker = sample_faker(38, FakerConfig::default());
    faker.stats.state = FakerState::Running;
    faker.stats.tracker_error = Some("Tracker unavailable".to_string());
    faker.stats.next_announce = None;

    let outcome = faker.tick(Instant::now());

    assert!(outcome.announce_due);
}

#[test]
fn retry_announce_uses_started_event_until_one_announce_succeeds() {
    let mut faker = sample_faker(39, FakerConfig::default());

    faker.begin_start();
    faker.apply_start_result(Err(http_error()));
    assert_eq!(faker.stats.announce_count, 0);
    assert!(matches!(faker.build_periodic_announce_plan().request.event, TrackerEvent::Started));

    faker.apply_periodic_announce_result(Ok(announce_ok()));
    assert!(matches!(faker.build_periodic_announce_plan().request.event, TrackerEvent::None));
}

#[test]
fn restored_session_announces_started_first() {
    let mut faker = sample_faker(41, FakerConfig::default());
    let mut stats = faker.stats_snapshot();
    stats.state = FakerState::Paused;
    stats.announce_count = 12;
    stats.uploaded = 5_000;
    stats.elapsed_time = Duration::from_hours(3);
    faker.restore_runtime(stats);

    assert!(matches!(faker.stats.state, FakerState::Paused));
    assert_eq!(faker.stats.uploaded, 5_000);
    assert_eq!(faker.stats.elapsed_time, Duration::from_hours(3));

    faker.resume().unwrap_or_else(|_| unreachable!());
    assert!(matches!(faker.build_periodic_announce_plan().request.event, TrackerEvent::Started));

    faker.apply_periodic_announce_result(Ok(announce_ok()));
    assert!(matches!(faker.build_periodic_announce_plan().request.event, TrackerEvent::None));
    assert!(faker.stats.elapsed_time >= Duration::from_hours(3));
}

#[test]
fn scrape_failure_does_not_mark_tracker_down() {
    let mut faker = sample_faker(40, FakerConfig::default());
    faker.stats.state = FakerState::Running;

    let result: Result<crate::protocol::ScrapeResponse> = Err(http_error());
    faker.apply_scrape_result(&result, Instant::now());

    assert!(matches!(faker.stats.state, FakerState::Running));
    assert!(faker.stats.tracker_error.is_none());
    assert_eq!(faker.stats.tracker_retry_attempt, 0);
    assert!(faker.scrape_retry_at.is_some());
}

#[test]
fn seed_time_larger_than_instant_origin_is_not_lost() {
    let saved = Duration::from_hours(876_000);
    let mut faker = sample_faker(
        41,
        FakerConfig { initial_elapsed_secs: saved.as_secs(), ..FakerConfig::default() },
    );

    let _plan = faker.begin_start();
    faker.stats.state = FakerState::Running;
    let _outcome = faker.tick(Instant::now());

    assert!(faker.stats.elapsed_time >= saved);
    assert!(faker.stats.elapsed_time < saved + Duration::from_mins(1));
}

#[test]
fn announce_interval_is_bounded() {
    for (given, expected) in [
        (-1, 1800),
        (i64::MIN, 1800),
        (0, 1800),
        (1, 60),
        (900, 900),
        (1800, 1800),
        (i64::MAX, 86_400),
    ] {
        assert_eq!(super::announce_interval(given).as_secs(), expected, "interval {given}");
    }
}

#[test]
fn the_ratio_counts_what_the_torrent_has() {
    const GB: u64 = 1 << 30;
    let faker = |completion_percent: f64, downloaded: u64| {
        let mut torrent = (*sample_faker(80, FakerConfig::default()).torrent).clone();
        torrent.total_size = 10 * GB;
        let config = FakerConfig {
            initial_uploaded: 5 * GB,
            initial_downloaded: downloaded,
            completion_percent,
            upload_rate: 0.0,
            ..FakerConfig::default()
        };
        RatioFaker::new(Arc::new(torrent), config, None).unwrap()
    };
    let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} != {b}");

    // Complete: over the whole size, whatever was downloaded here
    close(faker(100.0, 0).stats.ratio, 0.5);
    close(faker(100.0, GB).stats.ratio, 0.5);
    close(faker(0.0, 0).stats.ratio, 0.0);

    // Same value at the creation, after an update, and after a restart
    let mut half = faker(50.0, GB);
    close(half.stats.ratio, 1.0);
    half.stats.state = FakerState::Running;
    half.tick(Instant::now());
    close(half.stats.ratio, 1.0);
    let mut saved = half.stats_snapshot();
    saved.ratio = 0.5;
    half.restore_runtime(saved);
    close(half.stats.ratio, 1.0);

    // The download counts as it goes
    RatioFaker::update_transfer_stats(&mut half.stats, 0, 5 * GB);
    half.refresh_ratio();
    close(half.stats.ratio, 0.5);
}

#[test]
fn the_time_left_before_a_ratio_follows_the_download() {
    let secs = |left: u64, down: f64| {
        let mut stats = RatioFaker::stats_from_config(&FakerConfig::default());
        stats.uploaded = 500;
        stats.left = left;
        super::secs_to_ratio(2.0, &stats, 1000, 10.0, down).unwrap()
    };
    // Complete: (2 x 1000 - 500) / 10
    assert_eq!(secs(0, 0.0), 150.0);
    // Half of it, without download: (2 x 500 - 500) / 10
    assert_eq!(secs(500, 0.0), 50.0);
    // Half of it, reached while downloading: (2 x 500 - 500) / (10 - 2 x 1)
    assert_eq!(secs(500, 1.0), 62.5);
    // The download is faster: only reached once it is over
    assert_eq!(secs(500, 100.0), 150.0);
}

#[tokio::test]
async fn the_limits_follow_the_totals_and_the_session_starts_again() {
    const GB: u64 = 1 << 30;
    let handle = RatioFakerHandle::new(sample_faker(
        82,
        FakerConfig {
            initial_uploaded: 9 * GB,
            initial_downloaded: 3 * GB,
            initial_elapsed_secs: 36_000,
            stop_at_uploaded: Some(10 * GB),
            stop_at_downloaded: Some(4 * GB),
            ..FakerConfig::default()
        },
    ));
    let mut faker = handle.inner.lock().await;

    // Right from the start, before the first update
    assert!(faker.begin_start().is_some());
    assert_eq!(faker.stats.upload_progress, 90.0);
    assert_eq!(faker.stats.download_progress, 75.0);
    assert_eq!(faker.stats.session_time, Duration::ZERO);
    assert_eq!(faker.stats.elapsed_time, Duration::from_hours(10));

    faker.stats.state = FakerState::Running;
    let (config, base) = (faker.config.clone(), faker.session_base);
    RatioFaker::update_transfer_stats(&mut faker.stats, GB / 2, 0);
    let start = faker.start_time;
    RatioFaker::update_derived_stats_with_size(
        &mut faker.stats,
        start + Duration::from_secs(512),
        10 * GB,
        &config,
        start,
        base,
        base,
    );
    assert_eq!(faker.stats.upload_progress, 95.0);
    assert_eq!(faker.stats.session_uploaded, GB / 2);
    assert_eq!(faker.stats.session_time, Duration::from_secs(512));
    // 0.5 GB left at 1 MB/s
    assert_eq!(faker.stats.average_upload_rate, 1024.0);
    assert_eq!(faker.stats.eta_uploaded, Some(Duration::from_secs(512)));

    // A restart of the application starts a new session: the totals and the limits stay
    let saved = faker.stats_snapshot();
    faker.restore_runtime(saved);
    assert_eq!(faker.session_base, Duration::from_secs(36_512));
    assert_eq!(faker.stats.session_time, Duration::ZERO);
    assert_eq!(faker.stats.session_uploaded, 0);
    assert_eq!(faker.stats.average_upload_rate, 0.0);
    assert_eq!(faker.stats.upload_progress, 95.0);
    assert_eq!(faker.stats.elapsed_time, Duration::from_secs(36_512));
}

#[test]
fn stats_from_config_keeps_saved_seed_time() {
    let stats = RatioFaker::stats_from_config(&FakerConfig {
        initial_elapsed_secs: 5400,
        ..FakerConfig::default()
    });

    assert_eq!(stats.elapsed_time, Duration::from_mins(90));
}

#[test]
fn overall_progress_uses_highest_enabled_condition_while_seeding() {
    let config = FakerConfig {
        completion_percent: 100.0,
        stop_at_seed_time: Some(3600),
        stop_at_uploaded: Some(1024),
        ..FakerConfig::default()
    };
    let mut stats = RatioFaker::stats_from_config(&config);
    stats.seed_time_progress = 35.0;
    stats.upload_progress = 60.0;
    // Ratio is not enabled in the config, so its progress must be ignored.
    stats.ratio_progress = 90.0;

    assert_eq!(stats.overall_progress(&config), 60.0);
}

#[test]
fn overall_progress_is_100_without_stop_conditions() {
    let config = FakerConfig { completion_percent: 100.0, ..FakerConfig::default() };
    let stats = RatioFaker::stats_from_config(&config);

    assert_eq!(stats.overall_progress(&config), 100.0);
}

#[test]
fn overall_progress_follows_download_while_leeching() {
    let config = FakerConfig {
        completion_percent: 40.0,
        stop_at_seed_time: Some(3600),
        ..FakerConfig::default()
    };
    let mut stats = RatioFaker::stats_from_config(&config);
    stats.seed_time_progress = 80.0;

    assert_eq!(stats.overall_progress(&config), stats.torrent_completion);
}

#[test]
fn restore_runtime_seeds_retry_for_tracker_unavailable() {
    let torrent = Arc::new(TorrentInfo {
        info_hash: [18u8; 20],
        announce: "https://tracker.test/announce".to_string(),
        announce_list: None,
        name: "sample".to_string(),
        total_size: 1024,
        piece_length: 256,
        num_pieces: 4,
        creation_date: None,
        comment: None,
        created_by: None,
        is_single_file: true,
        private: None,
        file_count: 1,
        files: Vec::new(),
    });

    let faker = RatioFaker::new(torrent, FakerConfig::default(), None);
    assert!(faker.is_ok());
    let mut faker = faker.unwrap_or_else(|_| panic!("failed to create faker"));

    let mut stats = faker.stats_snapshot();
    stats.state = FakerState::Stopped;
    stats.tracker_error = Some("Tracker unavailable".to_string());
    stats.tracker_retry_attempt = 0;
    stats.tracker_retry_at_ms = None;

    faker.restore_runtime(stats);

    assert_eq!(faker.stats.tracker_error.as_deref(), Some("Tracker unavailable"));
    assert_eq!(faker.stats.tracker_retry_attempt, 1);
    assert!(faker.stats.tracker_retry_at_ms.is_some());
    assert!(faker.can_retry_tracker());
}

#[test]
fn pause_clears_current_rates() {
    let torrent = Arc::new(TorrentInfo {
        info_hash: [15u8; 20],
        announce: "https://tracker.test/announce".to_string(),
        announce_list: None,
        name: "sample".to_string(),
        total_size: 1024,
        piece_length: 256,
        num_pieces: 4,
        creation_date: None,
        comment: None,
        created_by: None,
        is_single_file: true,
        private: None,
        file_count: 1,
        files: Vec::new(),
    });

    let faker = RatioFaker::new(torrent, FakerConfig::default(), None);
    assert!(faker.is_ok());
    let mut faker = faker.unwrap_or_else(|_| panic!("failed to create faker"));

    faker.stats.state = FakerState::Running;
    faker.stats.current_upload_rate = 42.0;
    faker.stats.current_download_rate = 24.0;

    let paused = faker.pause();
    assert!(paused.is_ok());

    assert!(matches!(faker.stats.state, FakerState::Paused));
    assert_eq!(faker.stats.current_upload_rate, 0.0);
    assert_eq!(faker.stats.current_download_rate, 0.0);
}

#[test]
fn stop_result_clears_current_rates() {
    let torrent = Arc::new(TorrentInfo {
        info_hash: [16u8; 20],
        announce: "https://tracker.test/announce".to_string(),
        announce_list: None,
        name: "sample".to_string(),
        total_size: 1024,
        piece_length: 256,
        num_pieces: 4,
        creation_date: None,
        comment: None,
        created_by: None,
        is_single_file: true,
        private: None,
        file_count: 1,
        files: Vec::new(),
    });

    let faker = RatioFaker::new(torrent, FakerConfig::default(), None);
    assert!(faker.is_ok());
    let mut faker = faker.unwrap_or_else(|_| panic!("failed to create faker"));

    faker.stats.state = FakerState::Running;
    faker.stats.current_upload_rate = 42.0;
    faker.stats.current_download_rate = 24.0;

    faker.apply_stop_result(Err(FakerError::TrackerError(TrackerError::HttpError(
        "connection refused".to_string(),
    ))));

    assert!(matches!(faker.stats.state, FakerState::Stopped));
    assert_eq!(faker.stats.current_upload_rate, 0.0);
    assert_eq!(faker.stats.current_download_rate, 0.0);
}

#[test]
fn start_keeps_cumulative_seed_time() {
    let torrent = Arc::new(TorrentInfo {
        info_hash: [22u8; 20],
        announce: "https://tracker.test/announce".to_string(),
        announce_list: None,
        name: "sample".to_string(),
        total_size: 1024,
        piece_length: 256,
        num_pieces: 4,
        creation_date: None,
        comment: None,
        created_by: None,
        is_single_file: true,
        private: None,
        file_count: 1,
        files: Vec::new(),
    });
    let faker = RatioFaker::new(
        torrent,
        FakerConfig { stop_at_seed_time: Some(3600), ..FakerConfig::default() },
        None,
    );
    let mut faker = faker.unwrap_or_else(|_| panic!("failed to create faker"));
    faker.stats.elapsed_time = Duration::from_mins(30);

    assert!(faker.begin_start().is_some());
    assert_eq!(faker.stats.elapsed_time, Duration::from_mins(30));
    assert_eq!(faker.session_base, Duration::from_mins(30));
    assert!(!faker.check_stop_conditions(&faker.stats));
}

// === TrackerErrorAction::Stop (original behaviour) ===

fn stop_mode_config() -> FakerConfig {
    FakerConfig { tracker_error_action: TrackerErrorAction::Stop, ..FakerConfig::default() }
}

#[test]
fn stop_mode_tracker_invalid_stops_faker_and_clears_runtime_rates() {
    let mut faker = sample_faker(60, stop_mode_config());

    faker.stats.state = FakerState::Running;
    faker.stats.is_idling = true;
    faker.stats.idling_reason = Some("no_leechers".to_string());
    faker.stats.current_upload_rate = 123.0;
    faker.stats.current_download_rate = 45.0;
    faker.stats.last_announce = Some(Instant::now());
    faker.stats.next_announce = Some(Instant::now() + Duration::from_mins(1));

    faker.apply_tracker_error(&FakerError::TrackerError(TrackerError::InvalidResponse(
        "Torrent deleted".to_string(),
    )));

    assert!(matches!(faker.stats.state, FakerState::Stopped));
    assert_eq!(faker.stats.tracker_error.as_deref(), Some("Torrent not found on tracker"));
    assert!(!faker.stats.is_idling);
    assert!(faker.stats.idling_reason.is_none());
    assert_eq!(faker.stats.current_upload_rate, 0.0);
    assert_eq!(faker.stats.current_download_rate, 0.0);
    assert!(faker.stats.last_announce.is_none());
    assert!(faker.stats.next_announce.is_none());
}

#[test]
fn stop_mode_tracker_unreachable_stops_faker_and_arms_recovery() {
    let mut faker = sample_faker(61, stop_mode_config());

    faker.stats.state = FakerState::Running;
    faker.stats.current_upload_rate = 123.0;
    faker.stats.next_announce = Some(Instant::now() + Duration::from_mins(1));

    faker.apply_tracker_error(&http_error());

    assert!(matches!(faker.stats.state, FakerState::Stopped));
    assert_eq!(faker.stats.tracker_error.as_deref(), Some("Tracker unavailable"));
    assert_eq!(faker.stats.tracker_retry_attempt, 1);
    assert!(faker.stats.tracker_retry_at_ms.is_some());
    assert_eq!(faker.stats.current_upload_rate, 0.0);
    assert!(faker.stats.next_announce.is_none());
    assert!(faker.can_retry_tracker());
}

#[test]
fn stop_mode_tracker_missing_does_not_arm_recovery() {
    let mut faker = sample_faker(62, stop_mode_config());

    faker.apply_tracker_error(&FakerError::TrackerError(TrackerError::TrackerFailure(
        "Torrent deleted".to_string(),
    )));

    assert_eq!(faker.stats.tracker_error.as_deref(), Some("Torrent not found on tracker"));
    assert_eq!(faker.stats.tracker_retry_attempt, 0);
    assert!(faker.stats.tracker_retry_at_ms.is_none());
    assert!(!faker.can_retry_tracker());
}

#[test]
fn stop_mode_start_failure_keeps_faker_stopped() {
    let mut faker = sample_faker(63, stop_mode_config());

    faker.begin_start();
    faker.apply_start_result(Err(http_error()));

    assert!(matches!(faker.stats.state, FakerState::Stopped));
    assert_eq!(faker.stats.tracker_error.as_deref(), Some("Tracker unavailable"));
    assert!(faker.stats.next_announce.is_none());
}

#[test]
fn stop_mode_periodic_announce_failure_stops_faker() {
    let mut faker = sample_faker(64, stop_mode_config());
    faker.stats.state = FakerState::Running;

    faker.apply_periodic_announce_result(Err(http_error()));

    assert!(matches!(faker.stats.state, FakerState::Stopped));
    assert!(faker.stats.next_announce.is_none());
}

#[test]
fn stop_mode_scrape_failure_keeps_faker_running() {
    // A scrape only gives the peer counts: the announces may work while it fails
    let mut faker = sample_faker(65, stop_mode_config());
    faker.stats.state = FakerState::Running;

    faker.apply_scrape_result(&Err(http_error()), Instant::now());

    assert!(matches!(faker.stats.state, FakerState::Running));
    assert!(faker.stats.tracker_error.is_none());
    assert!(faker.scrape_retry_at.is_some());
}

fn announce_without_counts() -> AnnounceResponse {
    AnnounceResponse { complete: None, incomplete: None, ..announce_ok() }
}

fn scrape_answer(seeders: i64, leechers: i64) -> crate::protocol::ScrapeResponse {
    crate::protocol::ScrapeResponse {
        complete: seeders,
        incomplete: leechers,
        downloaded: 0,
        name: None,
    }
}

#[test]
fn counts_left_out_of_an_announce_keep_their_last_value() {
    let mut faker = sample_faker(80, FakerConfig::default());
    faker.begin_start();
    faker.apply_start_result(Ok(announce_without_counts()));
    assert!(!faker.stats.seeders_known && !faker.stats.leechers_known);

    faker.apply_scrape_result(&Ok(scrape_answer(12, 3)), Instant::now());
    faker.apply_periodic_announce_result(Ok(announce_without_counts()));

    assert_eq!((faker.stats.seeders, faker.stats.leechers), (12, 3));
    assert!(faker.stats.seeders_known && faker.stats.leechers_known);
}

#[test]
fn a_tracker_may_send_only_one_count() {
    let mut faker = sample_faker(81, FakerConfig::default());
    faker.begin_start();
    let only_leechers = AnnounceResponse { complete: None, ..announce_ok() };
    faker.apply_start_result(Ok(only_leechers));

    assert!(!faker.stats.seeders_known);
    assert!(faker.stats.leechers_known);
    assert_eq!(faker.stats.leechers, 4);
}

#[test]
fn an_unknown_count_is_scraped_at_once() {
    let config = FakerConfig { scrape_interval: 600, ..FakerConfig::default() };
    let mut faker = sample_faker(82, config);
    faker.begin_start();
    faker.apply_start_result(Ok(announce_without_counts()));

    let now = Instant::now();
    assert!(faker.tick(now).scrape_due, "no wait for the scrape interval");

    faker.apply_scrape_result(&Ok(scrape_answer(5, 2)), now);
    assert!(!faker.tick(now + Duration::from_secs(1)).scrape_due, "then the interval again");
}

#[test]
fn counts_sent_in_the_announce_need_no_early_scrape() {
    let config = FakerConfig { scrape_interval: 600, ..FakerConfig::default() };
    let mut faker = sample_faker(83, config);
    faker.begin_start();
    faker.apply_start_result(Ok(announce_ok()));

    assert!(!faker.tick(Instant::now()).scrape_due);
}

#[test]
fn idling_waits_for_the_peer_counts() {
    let config = FakerConfig {
        idle_when_no_leechers: true,
        idle_when_no_seeders: true,
        completion_percent: 50.0,
        ..FakerConfig::default()
    };
    let mut faker = sample_faker(84, config);
    faker.begin_start();
    faker.apply_start_result(Ok(announce_without_counts()));

    let inputs = faker.build_tick_inputs(Duration::from_secs(1));
    let (upload, download, idling, _) = RatioFaker::apply_idling_rules(&inputs, 50.0, 100.0);
    assert!(!idling, "an unknown count is not 0");
    assert!(upload > 0.0 && download > 0.0);

    faker.apply_scrape_result(&Ok(scrape_answer(0, 0)), Instant::now());
    let inputs = faker.build_tick_inputs(Duration::from_secs(1));
    let (upload, download, idling, reason) = RatioFaker::apply_idling_rules(&inputs, 50.0, 100.0);
    assert!(idling);
    assert_eq!(reason.as_deref(), Some("no_leechers"));
    assert!(upload == 0.0 && download == 0.0);
}

#[test]
fn a_new_start_forgets_the_counts_of_the_last_session() {
    let mut faker = sample_faker(85, FakerConfig::default());
    faker.begin_start();
    faker.apply_start_result(Ok(announce_ok()));
    assert!(faker.stats.leechers_known);

    faker.stats.state = FakerState::Stopped;
    faker.begin_start();
    assert!(!faker.stats.seeders_known && !faker.stats.leechers_known);
}

#[test]
fn retry_mode_scrape_failure_keeps_faker_running() {
    let mut faker = sample_faker(66, FakerConfig::default());
    faker.stats.state = FakerState::Running;

    faker.apply_scrape_result(&Err(http_error()), Instant::now());

    assert!(matches!(faker.stats.state, FakerState::Running));
    assert!(faker.stats.tracker_error.is_none());
    assert!(faker.scrape_retry_at.is_some());
}

#[test]
fn a_refused_scrape_waits_for_the_next_start() {
    let mut faker = sample_faker(68, FakerConfig { scrape_interval: 60, ..FakerConfig::default() });
    faker.begin_start();
    faker.apply_start_result(Ok(announce_ok()));
    let now = Instant::now();
    let refused = || {
        let status = reqwest::StatusCode::FORBIDDEN;
        Err(FakerError::TrackerError(crate::protocol::TrackerError::ScrapeStatus(status)))
    };
    faker.apply_scrape_result(&refused(), now);

    assert!(matches!(faker.stats.state, FakerState::Running));
    assert!(faker.stats.tracker_error.is_none());
    // Not even for the counts the announces leave out
    faker.stats.leechers_known = false;
    faker.apply_periodic_announce_result(Ok(announce_without_counts()));
    assert!(!faker.tick(now + Duration::from_hours(5)).scrape_due);

    faker.stats.state = FakerState::Stopped;
    faker.begin_start();
    faker.apply_start_result(Ok(announce_ok()));
    assert!(faker.tick(now + Duration::from_hours(6)).scrape_due);

    // The same with another passkey
    faker.apply_scrape_result(&refused(), now);
    let mut torrent = (*faker.torrent).clone();
    torrent.announce = format!("{}?passkey=other", torrent.announce);
    let asked = faker.build_scrape_plan();
    assert!(faker.is_scraping(&asked));
    faker.set_torrent(Arc::new(torrent));
    assert!(!faker.is_scraping(&asked), "a late refusal is the one of the former tracker");
    assert!(faker.tick(now + Duration::from_hours(7)).scrape_due);

    // Or through another proxy
    faker.apply_scrape_result(&refused(), now);
    faker.set_http_client(None).unwrap_or_else(|_| unreachable!());
    assert!(faker.tick(now + Duration::from_hours(8)).scrape_due);
}

#[test]
fn scrape_is_tried_again_after_a_failure() {
    let mut faker = sample_faker(67, FakerConfig { scrape_interval: 60, ..FakerConfig::default() });
    faker.stats.state = FakerState::Running;
    let start = Instant::now();
    faker.last_scrape = start;
    faker.apply_scrape_result(&Err(http_error()), start);

    assert!(!faker.tick(start + Duration::from_mins(29)).scrape_due);
    let later = start + Duration::from_mins(31);
    assert!(faker.tick(later).scrape_due);

    let answer =
        crate::protocol::ScrapeResponse { complete: 5, incomplete: 3, downloaded: 0, name: None };
    faker.apply_scrape_result(&Ok(answer), later);
    assert!(faker.tick(later + Duration::from_mins(2)).scrape_due);
}

#[test]
fn stop_mode_recovery_backoff_grows_then_caps() {
    for (attempt, expected) in [(1, 30), (2, 60), (3, 120), (4, 300), (5, 300), (50, 300)] {
        assert_eq!(
            RatioFaker::tracker_retry_delay_secs(TrackerErrorAction::Stop, attempt),
            expected
        );
    }
}

#[test]
fn stop_mode_recovery_failures_increase_backoff_attempts() {
    let mut faker = sample_faker(67, stop_mode_config());

    faker.apply_tracker_error(&http_error());
    assert_eq!(faker.stats.tracker_retry_attempt, 1);

    faker.recover_tracker().unwrap_or_else(|_| panic!("failed to arm recovery"));
    faker.apply_start_result(Err(http_error()));
    assert!(matches!(faker.stats.state, FakerState::Stopped));
    assert_eq!(faker.stats.tracker_retry_attempt, 2);

    faker.recover_tracker().unwrap_or_else(|_| panic!("failed to arm recovery"));
    faker.apply_start_result(Err(http_error()));
    assert_eq!(faker.stats.tracker_retry_attempt, 3);
    let delay_ms = faker
        .stats
        .tracker_retry_at_ms
        .unwrap_or_default()
        .saturating_sub(RatioFaker::current_timestamp_millis());
    assert!(delay_ms > 60_000 && delay_ms <= 120_000);
}

#[test]
fn stop_mode_successful_recovery_clears_tracker_state() {
    let mut faker = sample_faker(68, stop_mode_config());

    faker.apply_tracker_error(&http_error());
    faker.recover_tracker().unwrap_or_else(|_| panic!("failed to arm recovery"));
    faker.apply_start_result(Ok(announce_ok()));

    assert!(matches!(faker.stats.state, FakerState::Running));
    assert!(faker.stats.tracker_error.is_none());
    assert_eq!(faker.stats.tracker_retry_attempt, 0);
    assert!(faker.stats.tracker_retry_at_ms.is_none());
}

#[test]
fn stop_mode_stopped_faker_does_not_count_seed_time_or_announce() {
    let mut faker = sample_faker(69, stop_mode_config());
    faker.stats.state = FakerState::Running;
    faker.stats.elapsed_time = Duration::from_mins(10);

    faker.apply_tracker_error(&http_error());
    faker.start_time =
        faker.start_time.checked_sub(Duration::from_mins(5)).unwrap_or_else(Instant::now);

    let outcome = faker.tick(Instant::now());

    assert!(!outcome.announce_due);
    assert!(!outcome.stop);
    assert_eq!(faker.stats.elapsed_time, Duration::from_mins(10));
}

#[test]
fn stop_mode_recovery_keeps_cumulative_seed_time() {
    let mut faker = sample_faker(70, stop_mode_config());
    faker.stats.state = FakerState::Running;
    faker.stats.elapsed_time = Duration::from_mins(42);

    faker.apply_tracker_error(&http_error());
    faker.recover_tracker().unwrap_or_else(|_| panic!("failed to arm recovery"));

    assert_eq!(faker.stats.elapsed_time, Duration::from_mins(42));
    assert_eq!(faker.session_base, Duration::from_mins(42));
}

#[test]
fn preset_settings_read_tracker_error_action() {
    let stop = PresetSettings {
        tracker_error_action: Some("stop".to_string()),
        ..PresetSettings::default()
    };
    assert_eq!(FakerConfig::from(stop).tracker_error_action, TrackerErrorAction::Stop);

    let unset = PresetSettings::default();
    assert_eq!(FakerConfig::from(unset).tracker_error_action, TrackerErrorAction::Retry);
}

#[test]
fn faker_config_without_tracker_error_action_defaults_to_retry() {
    let mut value = serde_json::to_value(FakerConfig::default()).unwrap_or_default();
    if let Some(map) = value.as_object_mut() {
        map.remove("tracker_error_action");
    }
    let config: FakerConfig =
        serde_json::from_value(value).unwrap_or_else(|_| panic!("config should deserialize"));
    assert_eq!(config.tracker_error_action, TrackerErrorAction::Retry);

    let value = serde_json::to_value(stop_mode_config()).unwrap_or_default();
    assert_eq!(value["tracker_error_action"], "stop");
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn the_totals_of_a_stop_include_what_was_not_published_yet() {
    let handle = slow_tracker_handle(Duration::from_millis(20)).await;
    {
        // An update whose announce is pending: its transfers are not published yet
        let mut faker = handle.inner.lock().await;
        faker.stats.state = FakerState::Running;
        faker.stats.uploaded = 7000;
    }
    assert_eq!(handle.stats_snapshot().uploaded, 0, "not published");

    let totals = handle.stop_with_totals().await.unwrap();
    // With what was sent since that update (the stop counts it)
    assert!(totals.uploaded >= 7000, "{}", totals.uploaded);
    assert_eq!(totals.state, FakerState::Stopped);
}

// === Seeding time: only the time run with the whole torrent ===

#[test]
fn the_time_spent_downloading_is_not_seeding_time() {
    let config = FakerConfig {
        completion_percent: 0.0,
        download_rate: 1.0,
        randomize_rates: false,
        ..FakerConfig::default()
    };
    let mut faker = sample_faker(61, config);
    let _plan = faker.begin_start();
    faker.stats.state = FakerState::Running;
    let now = faker.last_update;

    // 1 KiB/s for the 1 KiB torrent: this step ends the download, it was not seeding
    let outcome = faker.tick(now + Duration::from_secs(10));
    assert!(outcome.completed);
    assert_eq!(faker.stats.left, 0);
    assert!(faker.stats.seeding_time.is_zero());
    assert_eq!(faker.stats.elapsed_time, Duration::from_secs(10));

    let _outcome = faker.tick(now + Duration::from_secs(70));
    assert_eq!(faker.stats.seeding_time, Duration::from_mins(1));
    assert_eq!(faker.stats.elapsed_time, Duration::from_secs(70));
}

#[test]
fn the_seeding_time_of_earlier_sessions_goes_on() {
    let config = FakerConfig {
        initial_seeding_secs: 3600,
        completion_percent: 100.0,
        ..FakerConfig::default()
    };
    assert_eq!(RatioFaker::stats_from_config(&config).seeding_time, Duration::from_hours(1));

    let mut faker = sample_faker(62, config);
    assert_eq!(faker.stats.seeding_time, Duration::from_hours(1));
    let _plan = faker.begin_start();
    faker.stats.state = FakerState::Running;
    let now = faker.last_update;
    let _outcome = faker.tick(now + Duration::from_mins(2));

    assert_eq!(faker.stats.seeding_time, Duration::from_mins(62));
}

#[test]
fn a_restored_session_keeps_its_seeding_time() {
    let mut faker =
        sample_faker(63, FakerConfig { completion_percent: 100.0, ..FakerConfig::default() });
    let mut stats = faker.stats_snapshot();
    stats.state = FakerState::Running;
    stats.elapsed_time = Duration::from_hours(5);
    stats.seeding_time = Duration::from_hours(2);
    faker.restore_runtime(stats);
    let now = faker.last_update;
    let _outcome = faker.tick(now + Duration::from_secs(30));

    assert_eq!(faker.stats.seeding_time, Duration::from_hours(2) + Duration::from_secs(30));
}

#[tokio::test]
async fn a_paused_torrent_keeps_its_extra_trackers() {
    let mut faker = sample_faker(82, FakerConfig::default());
    let mut torrent = (*faker.torrent).clone();
    torrent.private = Some(false);
    torrent.announce_list = Some(vec![vec![
        "https://tracker.test/announce".into(),
        "https://other.test/announce".into(),
    ]]);
    faker.torrent = Arc::new(torrent);
    let handle = RatioFakerHandle::new(faker);
    let extra = vec!["https://other.test/announce".to_string()];
    for (state, expected) in [
        (FakerState::Running, extra.clone()),
        (FakerState::Paused, extra),
        (FakerState::Stopped, Vec::new()),
    ] {
        handle.inner.lock().await.stats.state = state;
        assert_eq!(handle.extra_trackers().await, expected, "{state:?}");
    }
}

#[test]
fn a_partial_preset_changes_only_its_settings() {
    let current = FakerConfig {
        completion_percent: 40.0,
        port: 40001,
        stop_at_ratio: Some(3.0),
        upload_rate: 70.0,
        initial_uploaded: 5,
        ..FakerConfig::default()
    };
    let preset = PresetSettings { download_rate: Some(321.0), ..PresetSettings::default() };
    let next = current.with_changes(&preset.changes()).unwrap();
    // Before the fix, everything else went back to the defaults of a preset
    let expected = FakerConfig { download_rate: 321.0, ..current.clone() };
    assert_eq!(serde_json::to_value(&next).unwrap(), serde_json::to_value(&expected).unwrap());

    // A stop condition is removed by its flag
    let preset = PresetSettings { stop_at_ratio_enabled: Some(false), ..PresetSettings::default() };
    assert_eq!(current.with_changes(&preset.changes()).unwrap().stop_at_ratio, None);
}

#[test]
fn a_full_preset_gives_the_settings_of_its_conversion() {
    let preset = PresetSettings {
        upload_rate: Some(11.0),
        download_rate: Some(22.0),
        port: Some(5555),
        vpn_port_sync: Some(true),
        selected_client: Some(crate::ClientType::default()),
        completion_percent: Some(55.0),
        randomize_rates: Some(false),
        random_range_percent: Some(7.0),
        randomize_ratio: Some(true),
        random_ratio_range_percent: Some(3.0),
        stop_at_ratio_enabled: Some(true),
        stop_at_ratio: Some(2.5),
        stop_at_uploaded_enabled: Some(true),
        stop_at_uploaded_gb: Some(1.5),
        stop_at_downloaded_enabled: Some(true),
        stop_at_downloaded_gb: Some(0.5),
        stop_at_seed_time_enabled: Some(true),
        stop_at_seed_time_hours: Some(4.0),
        idle_when_no_leechers: Some(true),
        idle_when_no_seeders: Some(true),
        update_interval_seconds: Some(9),
        scrape_interval: Some(120.0),
        post_stop_action: Some("stop_seeding".into()),
        archive_on_delete: Some(true),
        archive_dir: Some("/archive".into()),
        delete_torrent_file: Some(false),
        tracker_error_action: Some("stop".into()),
        progressive_rates_enabled: Some(true),
        target_upload_rate: Some(33.0),
        target_download_rate: Some(44.0),
        progressive_duration_hours: Some(2.0),
        ..PresetSettings::default()
    };
    let merged = FakerConfig::default().with_changes(&preset.changes()).unwrap();
    let converted = FakerConfig::from(preset);
    assert_eq!(serde_json::to_value(&merged).unwrap(), serde_json::to_value(&converted).unwrap());
}

/// A faker running from `now`, with a torrent of 1 GiB.
fn running_faker(config: FakerConfig, now: Instant) -> RatioFaker {
    let torrent = Arc::new(TorrentInfo {
        info_hash: [91; 20],
        announce: "udp://tracker.test:80/announce".to_string(),
        total_size: 1 << 30,
        piece_length: 1 << 20,
        num_pieces: 1024,
        ..TorrentInfo::default()
    });
    let config = FakerConfig { randomize_rates: false, ..config };
    let mut faker = RatioFaker::new(torrent, config, None).unwrap();
    faker.stats.state = FakerState::Running;
    faker.begin_session(now);
    faker.stats.state = FakerState::Running;
    faker
}

#[test]
fn the_seed_time_limit_counts_only_the_time_with_the_whole_torrent() {
    let now = Instant::now();
    let config = FakerConfig {
        completion_percent: 50.0,
        download_rate: 1.0,
        stop_at_seed_time: Some(60),
        ..FakerConfig::default()
    };
    let mut faker = running_faker(config, now);

    // Downloading for longer than the limit: nothing seeded, no countdown, no stop
    let outcome = faker.tick(now + Duration::from_secs(100));
    assert!(faker.stats.left > 0);
    assert_eq!(faker.stats.seeding_time, Duration::ZERO);
    assert!(faker.stats.seed_time_progress.abs() < f64::EPSILON);
    assert_eq!(faker.stats.eta_seed_time, None, "no time left shown while downloading");
    assert!(!outcome.stop, "before the fix, the download time stopped the torrent");

    // Complete: the seed time counts from now
    faker.stats.left = 0;
    let outcome = faker.tick(now + Duration::from_secs(140));
    assert_eq!(faker.stats.seeding_time, Duration::from_secs(40));
    assert_eq!(faker.stats.elapsed_time, Duration::from_secs(140));
    assert!((faker.stats.seed_time_progress - 4000.0 / 60.0).abs() < 1e-9);
    assert_eq!(faker.stats.eta_seed_time, Some(Duration::from_secs(20)));
    assert!(!outcome.stop);

    let outcome = faker.tick(now + Duration::from_secs(170));
    assert_eq!(faker.stats.seeding_time, Duration::from_secs(70));
    assert!(outcome.stop, "the limit is reached on the seed time");
    assert!(RatioFaker::limit_reached(&faker.config, &faker.stats));
}

// === Times of the session and totals: start, stop, pause, restart ===

/// A complete torrent sending 10 KB/s, running since `ago`, with an update `ago - 10 s` later.
fn seeding_since(ago: Duration) -> RatioFaker {
    let started = Instant::now().checked_sub(ago).unwrap();
    let config =
        FakerConfig { completion_percent: 100.0, upload_rate: 10.0, ..FakerConfig::default() };
    let mut faker = running_faker(config, started);
    let _ = faker.tick((started + ago).checked_sub(Duration::from_secs(10)).unwrap());
    faker
}

fn secs(duration: Duration) -> f64 {
    duration.as_secs_f64()
}

fn near(value: f64, expected: f64) -> bool {
    (value - expected).abs() < 1.0
}

#[test]
fn a_stop_counts_its_last_seconds_and_keeps_the_session_until_the_next_start() {
    let mut faker = seeding_since(Duration::from_secs(20));
    assert!(near(secs(faker.stats.elapsed_time), 10.0));

    // The 10 s since the last update are counted (they were lost before)
    let plan = faker.begin_stop();
    assert!(plan.is_some());
    faker.apply_stop_result(Ok(announce_ok()));
    let stopped = faker.stats_snapshot();
    assert!(near(secs(stopped.elapsed_time), 20.0), "{:?}", stopped.elapsed_time);
    assert!(near(secs(stopped.seeding_time), 20.0));
    assert!(near(stopped.uploaded as f64 / 10240.0, 20.0));
    // The session is kept after a stop
    assert!(near(secs(stopped.session_time), 20.0));
    assert_eq!(stopped.session_uploaded, stopped.uploaded);

    // Stopped: nothing is added
    faker.last_update -= Duration::from_secs(30);
    faker.settle();
    assert_eq!(faker.stats.elapsed_time, stopped.elapsed_time);
    assert_eq!(faker.stats.uploaded, stopped.uploaded);

    // Start again: a new session, the totals go on
    assert!(faker.begin_start().is_some());
    assert_eq!(faker.stats.session_time, Duration::ZERO);
    assert_eq!(faker.stats.session_uploaded, 0);
    assert_eq!(faker.stats.elapsed_time, stopped.elapsed_time);
    assert_eq!(faker.stats.seeding_time, stopped.seeding_time);
    assert_eq!(faker.stats.uploaded, stopped.uploaded);
}

#[test]
fn a_pause_counts_its_last_seconds_and_a_resume_resets_nothing() {
    let mut faker = seeding_since(Duration::from_secs(20));
    faker.pause().unwrap();
    let paused = faker.stats_snapshot();
    assert!(near(secs(paused.elapsed_time), 20.0), "{:?}", paused.elapsed_time);
    assert!(near(secs(paused.session_time), 20.0));

    // 30 s of pause: not counted, and nothing is added while paused
    faker.last_update -= Duration::from_secs(30);
    faker.start_time -= Duration::from_secs(30);
    faker.settle();
    assert_eq!(faker.stats.elapsed_time, paused.elapsed_time);

    faker.resume().unwrap();
    let _ = faker.tick(Instant::now() + Duration::from_secs(5));
    assert!(near(secs(faker.stats.elapsed_time), 25.0), "{:?}", faker.stats.elapsed_time);
    assert!(near(secs(faker.stats.seeding_time), 25.0));
    assert!(near(secs(faker.stats.session_time), 25.0), "the session goes on");
    assert!(faker.stats.session_uploaded >= paused.session_uploaded);
}

#[test]
fn a_restart_starts_a_new_session_whatever_the_state() {
    for state in [FakerState::Running, FakerState::Paused, FakerState::Stopped] {
        let mut faker = seeding_since(Duration::from_secs(20));
        faker.settle();
        let mut saved = faker.stats_snapshot();
        saved.state = state;
        assert!(saved.session_uploaded > 0);

        let mut restored = sample_faker(92, FakerConfig::default());
        restored.restore_runtime(saved.clone());
        let stats = &restored.stats;
        assert_eq!(stats.session_time, Duration::ZERO, "{state:?}");
        assert_eq!(stats.session_uploaded, 0, "{state:?}");
        assert_eq!(stats.session_ratio, 0.0, "{state:?}");
        assert_eq!(stats.average_upload_rate, 0.0, "{state:?}");
        assert_eq!(restored.session_base, saved.elapsed_time, "the climb starts again");
        assert_eq!(stats.uploaded, saved.uploaded, "{state:?}");
        assert_eq!(stats.elapsed_time, saved.elapsed_time, "{state:?}");
        assert_eq!(stats.seeding_time, saved.seeding_time, "{state:?}");
    }
}

#[test]
fn a_pause_restored_then_resumed_starts_its_session_from_zero() {
    // Restored by the desktop app: created from the saved totals, then paused
    let config = FakerConfig {
        completion_percent: 100.0,
        initial_elapsed_secs: 1000,
        initial_seeding_secs: 800,
        ..FakerConfig::default()
    };
    let torrent = Arc::new(TorrentInfo { total_size: 1 << 30, ..TorrentInfo::default() });
    let mut faker = RatioFaker::new(torrent, config, None).unwrap();
    faker.pause().unwrap();
    assert_eq!(faker.stats.elapsed_time, Duration::from_secs(1000), "nothing added");

    faker.resume().unwrap();
    let _ = faker.tick(Instant::now() + Duration::from_secs(5));
    // Before the fix, the session took the whole saved time (1005 s)
    assert!(near(secs(faker.stats.session_time), 5.0), "{:?}", faker.stats.session_time);
    assert!(near(secs(faker.stats.elapsed_time), 1005.0));
    assert!(near(secs(faker.stats.seeding_time), 805.0));
}

#[test]
fn the_recovery_after_a_tracker_error_keeps_the_session() {
    let mut faker = seeding_since(Duration::from_secs(20));
    faker.config.tracker_error_action = TrackerErrorAction::Stop;
    faker.settle();
    let before = faker.stats_snapshot();
    faker.apply_tracker_error(&http_error());
    assert_eq!(faker.stats.state, FakerState::Stopped);

    faker.recover_tracker().unwrap();
    assert_eq!(faker.stats.session_uploaded, before.session_uploaded);
    assert_eq!(faker.stats.session_time, before.session_time);
    assert_eq!(faker.stats.elapsed_time, before.elapsed_time);
    let _ = faker.tick(Instant::now() + Duration::from_secs(5));
    assert!(near(secs(faker.stats.session_time), secs(before.session_time) + 5.0));
}

#[test]
fn the_progress_is_known_before_any_start() {
    let gb = 1u64 << 30;
    let config = FakerConfig {
        completion_percent: 100.0,
        initial_uploaded: 5 * gb,
        initial_seeding_secs: 1800,
        stop_at_uploaded: Some(10 * gb),
        stop_at_seed_time: Some(3600),
        ..FakerConfig::default()
    };
    let faker = running_faker(config, Instant::now());
    assert_eq!(faker.stats.upload_progress, 50.0);
    assert_eq!(faker.stats.seed_time_progress, 50.0);
    assert_eq!(faker.stats.eta_seed_time, Some(Duration::from_mins(30)));
}

#[test]
fn another_client_does_not_keep_the_version_of_the_previous_one() {
    let config = FakerConfig {
        client_type: ClientType::new("qbittorrent"),
        client_version: Some("5.1.4".to_string()),
        ..FakerConfig::default()
    };
    let version =
        |changes: serde_json::Value| config.with_changes(&changes).unwrap().client_version;
    assert_eq!(version(serde_json::json!({ "client_type": "transmission" })), None);
    let kept = Some("5.1.4".to_string());
    assert_eq!(version(serde_json::json!({ "client_type": "qbittorrent" })), kept);
    assert_eq!(version(serde_json::json!({ "upload_rate": 3.0 })), kept);
    let both = serde_json::json!({ "client_type": "transmission", "client_version": "4.1.0" });
    assert_eq!(version(both), Some("4.1.0".to_string()));
}

#[cfg(not(target_arch = "wasm32"))]
fn faker_with(config: FakerConfig) -> RatioFaker {
    let torrent = TorrentInfo {
        info_hash: [21u8; 20],
        announce: "https://tracker.test/announce".to_string(),
        announce_list: None,
        name: "sample".to_string(),
        total_size: 1024,
        piece_length: 256,
        num_pieces: 4,
        creation_date: None,
        comment: None,
        created_by: None,
        is_single_file: true,
        private: None,
        file_count: 1,
        files: Vec::new(),
    };
    let Ok(faker) = RatioFaker::new(Arc::new(torrent), config, None) else {
        unreachable!("valid faker")
    };
    faker
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_emulated_client_chooses_how_many_peers_are_asked() {
    let asked = |config| faker_with(config).build_announce_request(TrackerEvent::Started).numwant;
    let client = |id: &str| FakerConfig {
        client_type: ClientType::from_id(id).unwrap_or_default(),
        ..FakerConfig::default()
    };
    assert_eq!(asked(client("qbittorrent")), Some(200));
    assert_eq!(asked(client("transmission")), Some(80));
    // A number chosen is kept
    assert_eq!(asked(FakerConfig { num_want: 12, ..client("qbittorrent") }), Some(12));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_scrape_does_not_cancel_the_recovery_of_a_stopped_faker() {
    let mut faker = faker_with(FakerConfig {
        tracker_error_action: TrackerErrorAction::Stop,
        ..FakerConfig::default()
    });
    faker.mark_tracker_invalid("Tracker unavailable");
    let scrape =
        crate::protocol::ScrapeResponse { complete: 3, incomplete: 2, downloaded: 0, name: None };
    faker.apply_scrape_result(&Ok(scrape), Instant::now());
    assert_eq!(faker.stats.seeders, 3);
    assert!(faker.can_retry_tracker());
    assert!(faker.stats.tracker_retry_at_ms.is_some());
}

#[test]
fn a_failed_completed_announce_is_sent_again_with_the_next_one() {
    let whole = FakerConfig { completion_percent: 100.0, ..FakerConfig::default() };
    let mut faker = sample_faker(43, whole);
    let event = |faker: &mut RatioFaker| {
        faker.build_periodic_announce_plan().request.event.as_str().map(str::to_string)
    };
    faker.begin_start();
    faker.apply_start_result(Ok(announce_ok()));
    faker.apply_completed_announce_result(Err(http_error()));
    assert_eq!(faker.stats.state, FakerState::Running);

    // Until an announce gets through, then never again
    assert_eq!(event(&mut faker).as_deref(), Some("completed"));
    faker.apply_periodic_announce_result(Err(http_error()));
    assert_eq!(event(&mut faker).as_deref(), Some("completed"));

    // The tracker was down for so long that it forgot the peer: "started" goes first
    faker.apply_periodic_announce_result(Err(http_error()));
    faker.stats.last_announce = Instant::now().checked_sub(Duration::from_hours(3));
    assert_eq!(event(&mut faker).as_deref(), Some("started"));
    faker.apply_periodic_announce_result(Ok(announce_ok()));
    assert!(faker.stats.next_announce.is_some_and(|next| next <= Instant::now()), "at once");
    assert_eq!(event(&mut faker).as_deref(), Some("completed"));
    faker.apply_periodic_announce_result(Ok(announce_ok()));
    assert_eq!(event(&mut faker), None);
}

#[test]
fn a_torrent_no_longer_complete_does_not_tell_completed() {
    let whole = FakerConfig { completion_percent: 100.0, ..FakerConfig::default() };
    let mut faker = sample_faker(44, whole.clone());
    faker.begin_start();
    faker.apply_start_result(Ok(announce_ok()));
    faker.apply_completed_announce_result(Err(http_error()));
    let half = FakerConfig { completion_percent: 50.0, ..whole };
    assert!(faker.update_config(half, None).is_ok());
    let request = faker.build_periodic_announce_plan().request;
    assert_eq!(request.event.as_str(), None);
}
