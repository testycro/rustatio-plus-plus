use super::*;
use rustatio_core::{FakerConfig, FakerState, PresetSettings, TorrentInfo};

fn torrent() -> TorrentInfo {
    torrent_with_hash(7)
}

#[test]
fn build_faker_config_keeps_existing_seed_time() {
    let config =
        FakerConfig { initial_elapsed_secs: 10, initial_seeding_secs: 4, ..FakerConfig::default() };
    let context = InstanceBuildContext::new("seed", torrent(), config, InstanceSource::Manual);
    let mut existing = ExistingInstanceState {
        cumulative_uploaded: 0,
        cumulative_downloaded: 0,
        elapsed_secs: 3600,
        seeding_secs: 1800,
        created_at: 0,
        source: InstanceSource::Manual,
        tags: Vec::new(),
        completion_percent: None,
    };

    let built = AppState::build_faker_config(&context, &existing);
    assert_eq!(built.initial_elapsed_secs, 3600);
    assert_eq!(built.initial_seeding_secs, 1800);

    existing.elapsed_secs = 5;
    existing.seeding_secs = 0;
    let built = AppState::build_faker_config(&context, &existing);
    assert_eq!(built.initial_elapsed_secs, 10);
    assert_eq!(built.initial_seeding_secs, 4);
}

fn torrent_with_hash(byte: u8) -> TorrentInfo {
    TorrentInfo {
        info_hash: [byte; 20],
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
    }
}

async fn set_instance_state(state: &AppState, id: &str, faker_state: FakerState) {
    let instances = state.instances.read().await;
    let instance = instances.get(id);
    assert!(instance.is_some());
    if let Some(instance) = instance {
        let mut stats = instance.faker.stats_snapshot();
        stats.state = faker_state;
        instance.faker.restore_snapshot(stats).await;
    }
}

#[tokio::test]
async fn apply_vpn_forwarded_port_updates_only_synced_instances() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = temp.unwrap_or_else(|_| panic!("failed to create tempdir"));
    let state = AppState::new(&temp.path().to_string_lossy());

    let synced = FakerConfig { vpn_port_sync: true, port: 6881, ..FakerConfig::default() };

    let fixed = FakerConfig { vpn_port_sync: false, port: 60000, ..FakerConfig::default() };

    let created_synced = state.create_instance("synced", torrent(), synced).await;
    assert!(created_synced.is_ok());
    let created_fixed = state.create_instance("fixed", torrent_with_hash(8), fixed).await;
    assert!(created_fixed.is_ok());

    let applied = state.apply_vpn_forwarded_port(51413).await;
    assert!(applied.is_ok());
    assert_eq!(applied.unwrap_or_default(), 1);

    let instances = state.list_instances().await;
    let synced_inst = instances.iter().find(|inst| inst.id == "synced");
    assert!(synced_inst.is_some());
    assert_eq!(synced_inst.map(|inst| inst.config.port), Some(51413));

    let fixed_inst = instances.iter().find(|inst| inst.id == "fixed");
    assert!(fixed_inst.is_some());
    assert_eq!(fixed_inst.map(|inst| inst.config.port), Some(60000));
}

#[tokio::test]
async fn effective_default_config_uses_forwarded_port_when_sync_enabled() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = temp.unwrap_or_else(|_| panic!("failed to create tempdir"));
    let state = AppState::new(&temp.path().to_string_lossy());

    let config = FakerConfig { vpn_port_sync: true, port: 6881, ..FakerConfig::default() };

    let saved = state.set_default_config(Some(config)).await;
    assert!(saved.is_ok());
    state.set_current_forwarded_port(Some(45123));

    let effective = state.get_effective_default_config().await;
    assert!(effective.vpn_port_sync);
    assert_eq!(effective.port, 45123);
}

#[tokio::test]
async fn changed_config_uses_forwarded_port_when_sync_enabled() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = temp.unwrap_or_else(|_| panic!("failed to create tempdir"));
    let state = AppState::new(&temp.path().to_string_lossy());

    let config = FakerConfig { vpn_port_sync: true, port: 6881, ..FakerConfig::default() };

    let created = state.create_instance("synced", torrent(), config).await;
    assert!(created.is_ok());

    state.set_current_forwarded_port(Some(51413));

    let updated = state
        .change_instance_config(
            "synced",
            &serde_json::json!(FakerConfig {
                vpn_port_sync: true,
                port: 6881,
                ..FakerConfig::default()
            }),
        )
        .await;
    assert!(updated.is_ok());

    let instances = state.list_instances().await;
    let synced_inst = instances.iter().find(|inst| inst.id == "synced");
    assert!(synced_inst.is_some());
    assert_eq!(synced_inst.map(|inst| inst.config.port), Some(51413));
}

#[tokio::test]
async fn changed_config_persists_vpn_sync_flag() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = temp.unwrap_or_else(|_| panic!("failed to create tempdir"));
    let state = AppState::new(&temp.path().to_string_lossy());

    let created = state.create_instance("synced", torrent(), FakerConfig::default()).await;
    assert!(created.is_ok());

    state.set_current_forwarded_port(Some(51413));

    let updated = state
        .change_instance_config(
            "synced",
            &serde_json::json!(FakerConfig {
                vpn_port_sync: true,
                port: 6881,
                ..FakerConfig::default()
            }),
        )
        .await;
    assert!(updated.is_ok());
    // Saved shortly after, with the other changes: no need to wait for it here
    assert!(state.save_state().await.is_ok());

    let reloaded = state.persistence.load().await;
    let persisted = reloaded.instances.get("synced");
    assert!(persisted.is_some());
    assert_eq!(persisted.map(|inst| inst.config.vpn_port_sync), Some(true));
    assert_eq!(persisted.map(|inst| inst.config.port), Some(51413));
}

#[tokio::test]
async fn apply_vpn_forwarded_port_updates_running_instance_port_immediately() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = temp.unwrap_or_else(|_| panic!("failed to create tempdir"));
    let state = AppState::new(&temp.path().to_string_lossy());

    let created = state
        .create_instance(
            "synced",
            torrent(),
            FakerConfig { vpn_port_sync: true, port: 40000, ..FakerConfig::default() },
        )
        .await;
    assert!(created.is_ok());

    let started = state.start_instance("synced").await;
    assert!(started.is_ok());

    let applied = state.apply_vpn_forwarded_port(51413).await;
    assert!(applied.is_ok());
    assert_eq!(applied.unwrap_or_default(), 1);

    let instances = state.list_instances().await;
    let synced_inst = instances.iter().find(|inst| inst.id == "synced");
    assert!(synced_inst.is_some());
    assert_eq!(synced_inst.map(|inst| inst.config.port), Some(51413));
}

#[tokio::test]
async fn restored_instances_take_the_port_the_vpn_has_now() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = tempfile::tempdir()?;
    let path = temp.path().to_string_lossy().to_string();
    let state = AppState::new(&path);
    for (id, byte, vpn_port_sync) in [("synced", 1, true), ("manual", 2, false)] {
        let config = FakerConfig { vpn_port_sync, port: 50000, ..FakerConfig::default() };
        state.create_instance(id, torrent_with_hash(byte), config).await?;
    }

    let restored = AppState::new(&path);
    restored.set_current_forwarded_port(Some(51413));
    restored.load_saved_state().await?;
    for (id, port) in [("synced", 51413), ("manual", 50000)] {
        let instances = restored.instances.read().await;
        assert_eq!(instances[id].config.port, port);
        assert_eq!(instances[id].faker.effective_port().await, port);
    }
    Ok(())
}

#[tokio::test]
async fn desired_peer_port_rejects_mixed_forwarded_and_manual_active_ports() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = temp.unwrap_or_else(|_| panic!("failed to create tempdir"));
    let state = AppState::new(&temp.path().to_string_lossy());

    let created_synced = state
        .create_instance(
            "synced",
            torrent(),
            FakerConfig { vpn_port_sync: true, port: 64429, ..FakerConfig::default() },
        )
        .await;
    assert!(created_synced.is_ok());

    let created_manual = state
        .create_instance(
            "manual",
            torrent_with_hash(8),
            FakerConfig { vpn_port_sync: false, port: 50000, ..FakerConfig::default() },
        )
        .await;
    assert!(created_manual.is_ok());

    set_instance_state(&state, "synced", FakerState::Running).await;
    set_instance_state(&state, "manual", FakerState::Running).await;
    state.set_current_forwarded_port(Some(53226));

    let desired = state.desired_peer_port_from_instances().await;
    assert!(desired.is_err());
    assert_eq!(
        desired.err(),
        Some("multiple active peer ports configured: 53226, 50000".to_string())
    );
}

#[tokio::test]
async fn save_and_load_restores_paused_runtime_state() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = match temp {
        Ok(value) => value,
        Err(e) => panic!("failed to create tempdir: {e}"),
    };
    let path = temp.path().to_string_lossy().to_string();
    let state = AppState::new(&path);

    let created = state.create_instance("paused", torrent(), FakerConfig::default()).await;
    assert!(created.is_ok());

    {
        let instances = state.instances.read().await;
        let instance = instances.get("paused");
        assert!(instance.is_some());
        if let Some(instance) = instance {
            let mut stats = instance.faker.stats_snapshot();
            stats.state = FakerState::Paused;
            stats.uploaded = 7_000;
            stats.downloaded = 3_000;
            stats.ratio = 6.8359;
            stats.session_uploaded = 2_000;
            stats.session_downloaded = 500;
            stats.session_ratio = 1.9531;
            stats.elapsed_time = Duration::from_hours(2);
            stats.seed_time_progress = 50.0;
            stats.stop_condition_met = false;
            stats.post_stop_action = PostStopAction::Idle;
            instance.faker.restore_snapshot(stats).await;
        }
    }

    let saved = state.save_state().await;
    assert!(saved.is_ok());

    let restored = AppState::new(&path);
    let loaded = restored.load_saved_state().await;
    assert!(loaded.is_ok());
    let restored_count = loaded.unwrap_or(0);
    assert_eq!(restored_count, 1);

    let instances = restored.list_instances().await;
    assert_eq!(instances.len(), 1);
    let stats = &instances[0].stats;
    assert!(matches!(stats.state, FakerState::Paused));
    assert_eq!(stats.uploaded, 7_000);
    assert_eq!(stats.downloaded, 3_000);
    // A restart starts a new session: the totals stay
    assert_eq!(stats.session_uploaded, 0);
    assert_eq!(stats.session_downloaded, 0);
    assert_eq!(stats.session_time, Duration::ZERO);
    assert_eq!(stats.elapsed_time.as_secs(), 7200);
}

#[tokio::test]
async fn custom_and_default_presets_persist_to_state_file() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = match temp {
        Ok(value) => value,
        Err(e) => panic!("failed to create tempdir: {e}"),
    };
    let state = AppState::new(&temp.path().to_string_lossy());

    let preset = CustomPreset {
        id: "custom-one".to_string(),
        name: "Custom One".to_string(),
        description: "Saved on server".to_string(),
        icon: "star".to_string(),
        custom: true,
        created_at: "2026-03-24T00:00:00Z".to_string(),
        settings: PresetSettings { upload_rate: Some(123.0), ..PresetSettings::default() },
    };

    let saved_preset = state.upsert_custom_preset(preset.clone()).await;
    assert!(saved_preset.is_ok());

    let default_saved = state
        .set_default_preset(Some(DefaultPreset {
            id: preset.id.clone(),
            name: preset.name.clone(),
            settings: preset.settings.clone(),
        }))
        .await;
    assert!(default_saved.is_ok());

    let persisted = state.persistence.load().await;
    assert_eq!(persisted.custom_presets.len(), 1);
    assert_eq!(persisted.custom_presets[0].id, "custom-one");
    assert_eq!(persisted.default_preset.as_ref().map(|item| item.id.as_str()), Some("custom-one"));
    assert_eq!(
        persisted.default_preset.as_ref().map(|item| item.name.as_str()),
        Some("Custom One")
    );
    assert_eq!(persisted.default_config.as_ref().map(|cfg| cfg.upload_rate), Some(123.0));
}

#[tokio::test]
async fn editing_the_default_custom_preset_updates_the_default_config() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = temp.unwrap_or_else(|_| panic!("failed to create tempdir"));
    let state = AppState::new(&temp.path().to_string_lossy());

    let preset = CustomPreset {
        id: "custom-one".to_string(),
        name: "Custom One".to_string(),
        description: String::new(),
        icon: "star".to_string(),
        custom: true,
        created_at: "2026-03-24T00:00:00Z".to_string(),
        settings: PresetSettings { upload_rate: Some(100.0), ..PresetSettings::default() },
    };
    let other = CustomPreset {
        id: "custom-two".to_string(),
        name: "Custom Two".to_string(),
        settings: PresetSettings { upload_rate: Some(7.0), ..PresetSettings::default() },
        ..preset.clone()
    };
    assert!(state.upsert_custom_preset(preset.clone()).await.is_ok());
    assert!(state.upsert_custom_preset(other.clone()).await.is_ok());
    let default_saved = state
        .set_default_preset(Some(DefaultPreset {
            id: preset.id.clone(),
            name: preset.name.clone(),
            settings: preset.settings.clone(),
        }))
        .await;
    assert!(default_saved.is_ok());

    // Editing another preset leaves the default alone
    let edited_other = CustomPreset {
        settings: PresetSettings { upload_rate: Some(8.0), ..PresetSettings::default() },
        ..other
    };
    assert!(state.upsert_custom_preset(edited_other).await.is_ok());
    assert_eq!(state.get_default_config().await.map(|cfg| cfg.upload_rate), Some(100.0));

    // Editing the default preset refreshes the preset and the config new torrents use
    let edited = CustomPreset {
        name: "Renamed".to_string(),
        settings: PresetSettings { upload_rate: Some(250.0), ..PresetSettings::default() },
        ..preset
    };
    assert!(state.upsert_custom_preset(edited).await.is_ok());

    let default_preset = state.get_default_preset().await;
    assert_eq!(default_preset.as_ref().map(|item| item.name.as_str()), Some("Renamed"));
    assert_eq!(state.get_default_config().await.map(|cfg| cfg.upload_rate), Some(250.0));
    assert_eq!(state.get_effective_default_config().await.upload_rate, 250.0);

    let persisted = state.persistence.load().await;
    assert_eq!(persisted.default_config.as_ref().map(|cfg| cfg.upload_rate), Some(250.0));
    assert_eq!(persisted.default_preset.as_ref().map(|item| item.name.as_str()), Some("Renamed"));
}

#[tokio::test]
async fn duplicate_instance_id_ignores_same_id_but_finds_other_instances() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = temp.unwrap_or_else(|_| panic!("failed to create tempdir"));
    let state = AppState::new(&temp.path().to_string_lossy());

    let one = state.create_instance("one", torrent(), FakerConfig::default()).await;
    assert!(one.is_ok());

    let same = state.duplicate_instance_id("one", &[7u8; 20]).await;
    assert!(same.is_none());

    let other = state.duplicate_instance_id("two", &[7u8; 20]).await;
    assert_eq!(other.as_deref(), Some("one"));
}

#[tokio::test]
async fn save_and_load_restores_tracker_error_runtime_state() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = match temp {
        Ok(value) => value,
        Err(e) => panic!("failed to create tempdir: {e}"),
    };
    let path = temp.path().to_string_lossy().to_string();
    let state = AppState::new(&path);

    let created = state.create_instance("invalid", torrent(), FakerConfig::default()).await;
    assert!(created.is_ok());

    {
        let instances = state.instances.read().await;
        let instance = instances.get("invalid");
        assert!(instance.is_some());
        if let Some(instance) = instance {
            let mut stats = instance.faker.stats_snapshot();
            stats.state = FakerState::Stopped;
            stats.tracker_error = Some("Torrent not found on tracker".to_string());
            stats.current_upload_rate = 0.0;
            stats.current_download_rate = 0.0;
            instance.faker.restore_snapshot(stats).await;
        }
    }

    let saved = state.save_state().await;
    assert!(saved.is_ok());

    let restored = AppState::new(&path);
    let loaded = restored.load_saved_state().await;
    assert!(loaded.is_ok());

    let instances = restored.list_instances().await;
    assert_eq!(instances.len(), 1);
    let stats = &instances[0].stats;
    assert!(matches!(stats.state, FakerState::Stopped));
    assert_eq!(stats.tracker_error.as_deref(), Some("Torrent not found on tracker"));
}

#[tokio::test]
async fn final_save_keeps_the_state_before_the_shutdown() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok(), "failed to create tempdir");
    let Ok(temp) = temp else {
        return;
    };
    let path = temp.path().to_string_lossy().to_string();
    let state = AppState::new(&path);

    for (byte, id) in [(21u8, "running"), (22, "paused"), (23, "stopped")] {
        let created =
            state.create_instance(id, torrent_with_hash(byte), FakerConfig::default()).await;
        assert!(created.is_ok());
    }
    // As left by the shutdown: everything stopped, values kept
    {
        let instances = state.instances.read().await;
        for instance in instances.values() {
            let mut stats = instance.faker.stats_snapshot();
            stats.state = FakerState::Stopped;
            stats.uploaded = 4_096;
            stats.elapsed_time = Duration::from_hours(5);
            instance.faker.restore_snapshot(stats).await;
        }
    }

    let before = HashMap::from([
        ("running".to_string(), FakerState::Running),
        ("paused".to_string(), FakerState::Paused),
    ]);
    assert!(state.save_final_state(&before).await.is_ok());
    // A save from a task still finishing must not overwrite it
    assert!(state.save_state().await.is_ok());

    let saved = state.persistence.load().await;
    let saved_state = |id: &str| saved.instances.get(id).map(|instance| instance.state);
    assert!(matches!(saved_state("running"), Some(FakerState::Running)));
    assert!(matches!(saved_state("paused"), Some(FakerState::Paused)));
    assert!(matches!(saved_state("stopped"), Some(FakerState::Stopped)));
    assert_eq!(saved.instances.len(), 3);
    for instance in saved.instances.values() {
        assert_eq!(instance.cumulative_uploaded, 4_096);
        assert_eq!(instance.runtime.as_ref().map(|runtime| runtime.elapsed_secs), Some(18_000));
    }
}

#[tokio::test]
async fn bulk_update_configs_persists_successful_updates() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = temp.unwrap_or_else(|_| panic!("failed to create tempdir"));
    let state = AppState::new(&temp.path().to_string_lossy());

    let created = state.create_instance("bulk", torrent(), FakerConfig::default()).await;
    assert!(created.is_ok());

    let updated = FakerConfig {
        upload_rate: 333.0,
        port: 51413,
        stop_at_ratio: Some(4.0),
        ..FakerConfig::default()
    };

    let (succeeded, failed) =
        state.bulk_update_configs(vec![("bulk".to_string(), serde_json::json!(updated))]).await;

    assert_eq!(succeeded, vec!["bulk".to_string()]);
    assert!(failed.is_empty(), "no config updates should fail");

    let persisted = state.persistence.load().await;
    let saved = persisted.instances.get("bulk");
    assert!(saved.is_some());
    let saved = saved.unwrap_or_else(|| unreachable!());
    assert_eq!(saved.config.upload_rate, updated.upload_rate);
    assert_eq!(saved.config.port, updated.port);
    assert_eq!(saved.config.stop_at_ratio, updated.stop_at_ratio);
}

#[tokio::test]
async fn changes_of_the_page_and_of_the_daemon_add_up() {
    let temp = tempfile::tempdir().expect("tempdir");
    let state = AppState::new(&temp.path().to_string_lossy());
    let config = FakerConfig { upload_rate: 50.0, num_want: 7, ..FakerConfig::default() };
    assert!(state.create_instance("a", torrent(), config).await.is_ok());

    // The page enables the progressive rates, then a daemon rule that read the instance
    // earlier only sends its own change
    let page = serde_json::json!({ "progressive_rates": true, "target_upload_rate": 50 });
    let (_, failed) = state.bulk_update_configs(vec![("a".to_string(), page)]).await;
    assert_eq!(failed, Vec::new());
    let daemon = serde_json::json!({ "upload_rate": 0 });
    assert!(state.change_instance_config("a", &daemon).await.is_ok());
    assert!(state.change_instance_config("a", &serde_json::json!({ "port": "x" })).await.is_err());

    let config = state.list_instances().await.remove(0).config;
    assert!(config.progressive_rates);
    assert_eq!((config.upload_rate, config.target_upload_rate), (0.0, Some(0.0)));
    assert_eq!(config.num_want, 7);
}

#[tokio::test]
async fn settings_changes_are_pushed_to_the_other_clients() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = tempfile::tempdir()?;
    let state = AppState::new(&temp.path().to_string_lossy());
    state.create_instance("a", torrent(), FakerConfig::default()).await?;
    let mut events = state.subscribe_instance_events();

    let changes = serde_json::json!({ "upload_rate": 333 });
    state.change_instance_config("a", &changes).await?;
    state
        .bulk_update_configs(vec![
            ("a".to_string(), changes.clone()),
            ("missing".to_string(), changes),
        ])
        .await;
    // A change that fails is not pushed
    assert!(state.change_instance_config("a", &serde_json::json!({ "port": "x" })).await.is_err());

    for _ in 0..2 {
        let InstanceEvent::Updated { instances } = events.try_recv()? else {
            return Err("expected an Updated event".into());
        };
        assert_eq!(instances.len(), 1);
        assert_eq!(instances[0].id, "a");
        assert!((instances[0].config.upload_rate - 333.0).abs() < f64::EPSILON);
    }
    assert!(events.try_recv().is_err());
    Ok(())
}

#[tokio::test]
async fn bulk_delete_only_removes_selected_instances_after_reload() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok(), "failed to create tempdir");
    let Ok(temp) = temp else {
        return;
    };
    let path = temp.path().to_string_lossy().to_string();
    let state = AppState::new(&path);

    for i in 0..10u8 {
        let created = state
            .create_instance(&format!("inst-{i}"), torrent_with_hash(i + 1), FakerConfig::default())
            .await;
        assert!(created.is_ok());
    }

    let ids: Vec<String> = (0..5u8).map(|i| format!("inst-{i}")).collect();
    let (succeeded, failed) = state.delete_instances(&ids, true).await;
    assert_eq!(succeeded.len(), 5, "every selected instance should be deleted");
    assert!(failed.is_empty(), "no delete should fail");

    let restored = AppState::new(&path);
    let loaded = restored.load_saved_state().await;
    assert!(loaded.is_ok());
    assert_eq!(loaded.unwrap_or(0), 5, "only the unselected instances must remain");

    let remaining: BTreeSet<String> =
        restored.list_instances().await.into_iter().map(|inst| inst.id).collect();
    let expected: BTreeSet<String> = (5..10u8).map(|i| format!("inst-{i}")).collect();
    assert_eq!(remaining, expected, "bulk delete must not touch unselected instances");
}

/// A tracker that accepts the connections and never answers.
async fn silent_tracker() -> Result<(String, tokio::task::JoinHandle<()>), std::io::Error> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let announce = format!("http://{}/announce", listener.local_addr()?);
    let task = tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            // Kept open, without an answer
            tokio::spawn(async move {
                let _socket = socket;
                std::future::pending::<()>().await;
            });
        }
    });
    Ok((announce, task))
}

#[tokio::test]
async fn deleting_does_not_wait_for_a_silent_tracker() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let state = AppState::new(&temp.path().to_string_lossy());
    let (announce, tracker) = silent_tracker().await?;
    for (id, byte) in [("a", 1), ("b", 2), ("c", 3)] {
        let torrent = TorrentInfo { announce: announce.clone(), ..torrent_with_hash(byte) };
        state.create_instance(id, torrent, FakerConfig::default()).await?;
        set_instance_state(&state, id, FakerState::Running).await;
    }

    let deletions = async {
        let (succeeded, failed) =
            state.delete_instances(&["a".to_string(), "b".to_string()], true).await;
        assert_eq!((succeeded.len(), failed.len()), (2, 0));
        state.delete_instance_by_info_hash(&[3; 20]).await
    };
    tokio::time::timeout(std::time::Duration::from_secs(5), deletions).await??;
    assert!(state.list_instances().await.is_empty());
    tracker.abort();
    Ok(())
}

#[tokio::test]
async fn a_finished_instance_is_deleted_without_a_browser() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = tempfile::tempdir()?;
    let state = AppState::new(&temp.path().to_string_lossy());
    for (id, byte) in [("delete", 1), ("stop", 2)] {
        state.create_instance(id, torrent_with_hash(byte), FakerConfig::default()).await?;
        // Chosen after the creation
        let action = if id == "delete" { "delete_instance" } else { "stop_seeding" };
        let changes = serde_json::json!({ "stop_at_seed_time": 0, "post_stop_action": action });
        state.change_instance_config(id, &changes).await?;
        set_instance_state(&state, id, FakerState::Running).await;
        state.update_stats_only(id).await?;
    }

    let left: Vec<String> = state.list_instances().await.into_iter().map(|i| i.id).collect();
    assert_eq!(left, ["stop"]);
    Ok(())
}

#[tokio::test]
async fn the_same_torrent_loaded_again_goes_on_from_the_live_totals(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let state = AppState::new(&temp.path().to_string_lossy());
    let config = FakerConfig { upload_rate: 5000.0, ..FakerConfig::default() };
    state.create_instance("a", torrent(), config).await?;
    set_instance_state(&state, "a", FakerState::Running).await;
    let before = Arc::clone(&state.instances.read().await["a"].faker);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;

    state.create_idle_instance("a", torrent()).await?;
    while before.state() != FakerState::Stopped {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let told = before.stats_snapshot().uploaded;
    assert!(told > 0);
    assert_eq!(state.get_stats("a").await?.uploaded, told);
    Ok(())
}

#[tokio::test]
async fn an_instance_being_deleted_at_the_shutdown_is_deleted_after_it(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().to_string_lossy().to_string();
    let (announce, tracker) = silent_tracker().await?;
    let state = AppState::new(&path);
    for (id, byte, action) in [("delete", 1, "delete_instance"), ("stop", 2, "stop_seeding")] {
        let torrent = TorrentInfo { announce: announce.clone(), ..torrent_with_hash(byte) };
        state.create_instance(id, torrent, FakerConfig::default()).await?;
        let changes = serde_json::json!({ "stop_at_seed_time": 0, "post_stop_action": action });
        state.change_instance_config(id, &changes).await?;
        set_instance_state(&state, id, FakerState::Running).await;
        let updated = state.clone();
        tokio::spawn(async move { updated.update_instance(id).await });
    }
    while state.list_instances().await.iter().any(|i| i.stats.state != FakerState::Stopping) {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    state.save_final_state(&HashMap::new()).await?;
    tracker.abort();

    let restored = AppState::new(&path);
    restored.load_saved_state().await?;
    let states: HashMap<String, FakerState> =
        restored.list_instances().await.into_iter().map(|i| (i.id, i.stats.state)).collect();
    assert_eq!(states["stop"], FakerState::Stopped);
    // Runs again until its limit, reached at once, deletes it
    while restored.get_stats("delete").await?.state != FakerState::Running {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    // This tracker is gone: as if it had answered
    let faker = Arc::clone(&restored.instances.read().await["delete"].faker);
    let stats = FakerStats { tracker_error: None, ..faker.stats_snapshot() };
    faker.restore_snapshot(stats).await;
    restored.update_instance("delete").await?;
    let left: Vec<String> = restored.list_instances().await.into_iter().map(|i| i.id).collect();
    assert_eq!(left, ["stop"]);
    Ok(())
}

#[tokio::test]
async fn the_torrent_file_of_a_finished_instance_goes_with_it() {
    let temp = tempfile::tempdir().expect("tempdir");
    let state = AppState::new(&temp.path().join("data").to_string_lossy());
    let folder = temp.path().join("watch");
    std::fs::create_dir_all(&folder).expect("watch folder");
    for name in ["deleted", "refused", "no_folder", "running", "kept"] {
        let data = format!(
            "d8:announce11:http://x/an4:infod6:lengthi1024e4:name{}:{name}\
             12:piece lengthi1024e6:pieces20:aaaaaaaaaaaaaaaaaaaaee",
            name.len()
        );
        std::fs::write(folder.join(format!("{name}.torrent")), data).expect("torrent");
    }
    let mut config = crate::services::WatchConfig::from_env().0;
    config.watch_dir.clone_from(&folder);
    config.auto_start = false;
    config.enabled = true;
    let mut watch = crate::services::WatchService::new(config, state.clone());
    watch.start().await.expect("watch");
    watch.wait_indexed().await;
    state.attach_watch(Arc::new(RwLock::new(watch)));

    let outside = temp.path().join("elsewhere");
    for instance in state.list_instances().await {
        let name = instance.torrent.name.clone();
        let mut changes = serde_json::json!({
            "stop_at_seed_time": 0, "post_stop_action": "delete_instance",
            "archive_on_delete": !["deleted", "kept"].contains(&name.as_str()),
            "delete_torrent_file": name != "kept",
        });
        if name == "refused" {
            changes["archive_dir"] = serde_json::json!(outside);
        }
        state.change_instance_config(&instance.id, &changes).await.expect("changed");
        if name != "running" {
            set_instance_state(&state, &instance.id, FakerState::Running).await;
            state.update_stats_only(&instance.id).await.expect("updated");
        }
    }

    // Nothing is lost when the file cannot be archived
    let mut left: Vec<String> =
        state.list_instances().await.into_iter().map(|i| i.torrent.name.clone()).collect();
    left.sort();
    assert_eq!(left, ["no_folder", "refused", "running"]);
    for name in ["deleted", "no_folder", "refused", "running", "kept"] {
        assert_eq!(folder.join(format!("{name}.torrent")).exists(), name != "deleted");
    }
    assert!(!outside.exists());
}

#[tokio::test]
async fn the_initial_upload_applies_until_something_is_sent() {
    let temp = tempfile::tempdir().expect("tempdir");
    let path = temp.path().to_string_lossy().to_string();
    let state = AppState::new(&path);
    let config = FakerConfig { completion_percent: 100.0, ..FakerConfig::default() };
    state.create_instance("a", torrent(), config).await.expect("created");
    let change = |value: u64| {
        let state = state.clone();
        async move {
            let changes = serde_json::json!({ "initial_uploaded": value });
            state.change_instance_config("a", &changes).await.expect("changed");
            let stats = state.get_stats("a").await.expect("stats");
            (stats.uploaded, stats.ratio)
        }
    };

    assert_eq!(change(2048).await, (2048, 2.0));
    assert_eq!(change(1024).await, (1024, 1.0));
    state.save_state().await.expect("saved");
    let restored = AppState::new(&path);
    restored.load_saved_state().await.expect("restored");
    assert_eq!(restored.get_stats("a").await.expect("stats").uploaded, 1024);

    // Something was sent: the totals are kept
    let faker = Arc::clone(&state.instances.read().await["a"].faker);
    let mut stats = faker.stats_snapshot();
    stats.uploaded = 5000;
    faker.restore_snapshot(stats).await;
    assert_eq!(change(9000).await.0, 5000);
}

#[tokio::test]
async fn replacing_the_torrent_of_an_instance_stops_the_first_one() {
    let temp = tempfile::tempdir().expect("tempdir");
    let state = AppState::new(&temp.path().to_string_lossy());
    state.create_instance("a", torrent_with_hash(1), FakerConfig::default()).await.expect("a");
    set_instance_state(&state, "a", FakerState::Running).await;
    let first = Arc::clone(&state.instances.read().await["a"].faker);
    state.create_instance("a", torrent_with_hash(2), FakerConfig::default()).await.expect("b");
    for _ in 0..100 {
        if first.state() != FakerState::Running {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the first torrent still runs");
}

#[tokio::test]
async fn the_random_ratio_drawn_is_kept_after_a_restart() {
    let temp = tempfile::tempdir().expect("tempdir");
    let path = temp.path().to_string_lossy().to_string();
    let config = FakerConfig {
        stop_at_ratio: Some(100.0),
        randomize_ratio: true,
        random_ratio_range_percent: 50.0,
        ..FakerConfig::default()
    };
    let state = AppState::new(&path);
    state.create_instance("a", torrent(), config).await.expect("created");
    let drawn = state.get_stats("a").await.expect("stats").effective_stop_at_ratio;
    assert!(drawn.is_some());
    state.save_state().await.expect("saved");

    for _ in 0..2 {
        let restored = AppState::new(&path);
        restored.load_saved_state().await.expect("restored");
        // Any change shows the target that the engine really uses
        let change = |changes: serde_json::Value| {
            let restored = restored.clone();
            async move {
                restored.change_instance_config("a", &changes).await.expect("changed");
                restored.get_stats("a").await.expect("stats").effective_stop_at_ratio
            }
        };
        assert_eq!(change(serde_json::json!({ "upload_rate": 12.0 })).await, drawn);
        restored.save_state().await.expect("saved");
        // Another limit draws another target
        let other = change(serde_json::json!({ "stop_at_ratio": 1.0 })).await;
        assert!(other.is_some_and(|ratio| (0.5..=1.5).contains(&ratio)));
    }
}

#[tokio::test]
async fn an_import_is_saved_once_with_its_tags() {
    let temp = tempfile::tempdir().expect("tempdir");
    let path = temp.path().to_string_lossy().to_string();
    let state = AppState::new(&path);
    let tags = vec!["SR".to_string()];

    for i in 0..5u8 {
        let context = InstanceBuildContext::new(
            &format!("inst-{i}"),
            torrent_with_hash(i + 1),
            FakerConfig::default(),
            InstanceSource::Manual,
        );
        assert!(state.import_instance(context, tags.clone()).await.is_ok());
    }
    assert!(!temp.path().join("state.json").exists(), "nothing is written per torrent");

    assert!(state.save_state().await.is_ok());
    let restored = AppState::new(&path);
    assert_eq!(restored.load_saved_state().await.unwrap_or(0), 5);
    assert!(restored.list_instances().await.iter().all(|inst| inst.tags == tags));
}

#[tokio::test]
async fn changes_made_together_are_saved_once_after_the_delay() {
    let temp = tempfile::tempdir().expect("tempdir");
    let state = AppState::new(&temp.path().to_string_lossy());
    for i in 0..5u8 {
        let id = format!("inst-{i}");
        let torrent = torrent_with_hash(i + 1);
        let created =
            state.create_instance_with_event(&id, torrent, FakerConfig::default(), false).await;
        assert!(created.is_ok());
    }
    assert!(!temp.path().join("state.json").exists(), "nothing is written per instance");

    tokio::time::sleep(SAVE_DELAY + Duration::from_millis(500)).await;
    assert_eq!(state.persistence.load().await.instances.len(), 5);
    assert!(!state.save_scheduled.load(Ordering::Acquire), "a next change is saved too");
}

#[tokio::test]
async fn a_save_never_overwrites_the_final_one() {
    let temp = tempfile::tempdir().expect("tempdir");
    let state = AppState::new(&temp.path().to_string_lossy());
    assert!(state.create_instance("a", torrent(), FakerConfig::default()).await.is_ok());

    // The final save is asked, then a late one, while another save is running
    let running = state.save_lock.lock().await;
    let (last, late) = (state.clone(), state.clone());
    let before = HashMap::from([("a".to_string(), FakerState::Running)]);
    let last = tokio::spawn(async move { last.save_final_state(&before).await });
    tokio::task::yield_now().await;
    let late = tokio::spawn(async move { late.save_state().await });
    tokio::task::yield_now().await;
    drop(running);
    assert!(last.await.is_ok_and(|saved| saved.is_ok()));
    assert!(late.await.is_ok_and(|saved| saved.is_ok()));
    assert_eq!(state.persistence.load().await.instances["a"].state, FakerState::Running);
}

#[tokio::test]
async fn proxy_settings_round_trip_through_saved_state() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = temp.unwrap_or_else(|_| unreachable!());
    let dir = temp.path().to_string_lossy().to_string();

    let state = AppState::new(&dir);
    let settings = ProxySettings {
        enabled: true,
        url: "socks5h://127.0.0.1:1080".to_string(),
        ..ProxySettings::default()
    };
    assert!(state.set_proxy_settings(settings.clone()).await.is_ok());

    let restored = AppState::new(&dir);
    assert!(restored.load_saved_state().await.is_ok());
    assert_eq!(restored.proxy_settings().await, settings);
}

#[tokio::test]
async fn set_proxy_settings_rejects_unsupported_scheme() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = temp.unwrap_or_else(|_| unreachable!());
    let state = AppState::new(&temp.path().to_string_lossy());

    let invalid = ProxySettings {
        enabled: true,
        url: "ftp://proxy:21".to_string(),
        ..ProxySettings::default()
    };
    assert!(state.set_proxy_settings(invalid).await.is_err());
    assert_eq!(state.proxy_settings().await, ProxySettings::default());
}

#[tokio::test]
async fn the_default_preset_following_the_latest_version_is_resolved() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let Ok(temp) = temp else {
        return;
    };
    let state = AppState::new(&temp.path().to_string_lossy());
    let client = rustatio_core::ClientType::default();
    let versions = client.definition().versions;
    let oldest = versions.last().cloned();
    let preset = |follow| DefaultPreset {
        id: "p".to_string(),
        name: "p".to_string(),
        settings: PresetSettings {
            selected_client: Some(client.clone()),
            selected_client_version: oldest.clone(),
            use_latest_client_version: Some(follow),
            ..PresetSettings::default()
        },
    };

    assert!(state.set_default_preset(Some(preset(true))).await.is_ok());
    let latest = versions
        .iter()
        .max_by_key(|v| v.split('.').filter_map(|p| p.parse::<u64>().ok()).collect::<Vec<_>>())
        .cloned();
    assert_eq!(state.get_effective_default_config().await.client_version, latest);

    assert!(state.set_default_preset(Some(preset(false))).await.is_ok());
    assert_eq!(state.get_effective_default_config().await.client_version, oldest);
}

#[tokio::test]
async fn the_default_preset_without_client_follows_the_default_client() {
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let Ok(temp) = temp else {
        return;
    };
    let state = AppState::new(&temp.path().to_string_lossy());
    let preset = DefaultPreset {
        id: "p".to_string(),
        name: "p".to_string(),
        settings: PresetSettings {
            port: Some(1234),
            upload_rate: Some(77.0),
            ..PresetSettings::default()
        },
    };
    assert!(state.set_default_preset(Some(preset)).await.is_ok());

    // The default client changes after the preset was chosen
    let mut transmission = rustatio_core::client_definitions()
        .into_iter()
        .find(|definition| definition.id == "transmission");
    assert!(transmission.is_some());
    let Some(mut transmission) = transmission.take() else {
        return;
    };
    transmission.is_default = true;
    let version = transmission.versions.last().cloned().unwrap_or_default();
    transmission.default_version.clone_from(&version);
    assert!(rustatio_core::upsert_client_definition(transmission.clone()).is_ok());

    let config = state.get_effective_default_config().await;
    assert_eq!(config.client_type.id(), "transmission");
    assert_eq!(config.client_version, Some(version));
    assert_eq!(config.port, 1234);
    assert_eq!(config.upload_rate, 77.0);
}

#[test]
fn the_saved_runtime_keeps_the_seeding_time() {
    let mut stats = rustatio_core::RatioFaker::stats_from_config(&FakerConfig::default());
    stats.seeding_time = std::time::Duration::from_secs(7_000);
    let runtime = AppState::runtime_from_stats(&stats);
    assert_eq!(runtime.seeding_secs, 7_000);

    let restored = AppState::stats_from_runtime(
        &runtime,
        FakerState::Stopped,
        rustatio_core::PostStopAction::default(),
    );
    assert_eq!(restored.seeding_time.as_secs(), 7_000);

    // Saved by an older version
    let mut json = serde_json::to_value(&runtime).unwrap_or_default();
    json.as_object_mut().map(|fields| fields.remove("seeding_secs"));
    let old: crate::services::persistence::PersistedRuntime =
        serde_json::from_value(json).unwrap_or_else(|_| unreachable!());
    assert_eq!(old.seeding_secs, 0);
}

/// A state file holding `instance` (JSON) under the id "old".
async fn restored_from(instance: serde_json::Value) -> (tempfile::TempDir, AppState) {
    let temp = tempfile::tempdir().expect("tempdir");
    let state = serde_json::json!({ "instances": { "old": instance }, "version": 2 });
    std::fs::write(temp.path().join("state.json"), state.to_string()).expect("state file");
    let restored = AppState::new(&temp.path().to_string_lossy());
    assert_eq!(restored.load_saved_state().await, Ok(1));
    (temp, restored)
}

fn saved_instance(state: &str) -> serde_json::Value {
    let config = FakerConfig {
        completion_percent: 100.0,
        initial_elapsed_secs: 3_600,
        initial_seeding_secs: 3_000,
        stop_at_seed_time: Some(6_000),
        ..FakerConfig::default()
    };
    serde_json::json!({
        "id": "old",
        "torrent": torrent().summary(),
        "config": config,
        "cumulative_uploaded": 5_000_000,
        "cumulative_downloaded": 1_024,
        "state": state,
        "created_at": 1,
        "updated_at": 1,
    })
}

#[tokio::test]
async fn an_instance_saved_without_its_last_run_keeps_its_totals() {
    let (_temp, restored) = restored_from(saved_instance("Stopped")).await;
    let stats = &restored.list_instances().await[0].stats;
    // Before the fix: 0 sent, nothing left to download and no seed time
    assert_eq!(stats.uploaded, 5_000_000);
    assert_eq!(stats.downloaded, 1_024);
    assert_eq!(stats.elapsed_time.as_secs(), 3_600);
    assert_eq!(stats.seeding_time.as_secs(), 3_000);
    assert_eq!(stats.left, 0);
    assert_eq!(stats.seed_time_progress, 50.0, "shown before any start");
}

#[tokio::test]
async fn a_restart_starts_a_new_session_running_paused_or_stopped() {
    for state in ["Running", "Paused", "Stopped"] {
        let mut instance = saved_instance(state);
        let mut stats = rustatio_core::RatioFaker::stats_from_config(&FakerConfig::default());
        stats.uploaded = 5_000_000;
        stats.session_uploaded = 2_000_000;
        stats.session_time = Duration::from_secs(600);
        stats.average_upload_rate = 50.0;
        stats.elapsed_time = Duration::from_secs(3_600);
        stats.seeding_time = Duration::from_mins(50);
        instance["runtime"] =
            serde_json::to_value(AppState::runtime_from_stats(&stats)).expect("json");

        let (_temp, restored) = restored_from(instance).await;
        let stats = restored.list_instances().await[0].stats.clone();
        assert_eq!(stats.session_uploaded, 0, "{state}");
        assert_eq!(stats.session_time, Duration::ZERO, "{state}");
        assert_eq!(stats.average_upload_rate, 0.0, "{state}");
        assert_eq!(stats.uploaded, 5_000_000, "{state}");
        assert_eq!(stats.seeding_time.as_secs(), 3_000, "{state}");
    }
}

#[test]
fn a_save_without_seeding_time_takes_the_run_time_of_a_complete_torrent() {
    let runtime = |version: u32, left: u64, seeding: Option<u64>| {
        let mut stats = rustatio_core::RatioFaker::stats_from_config(&FakerConfig::default());
        stats.left = left;
        stats.elapsed_time = Duration::from_secs(7_200);
        stats.seeding_time = Duration::from_secs(seeding.unwrap_or(0));
        let mut runtime = serde_json::to_value(AppState::runtime_from_stats(&stats)).expect("json");
        if seeding.is_none() {
            runtime.as_object_mut().map(|fields| fields.remove("seeding_secs"));
        }
        let mut instance = saved_instance("Stopped");
        instance["runtime"] = runtime;
        instance["config"].as_object_mut().map(|fields| fields.remove("initial_seeding_secs"));
        let file = serde_json::json!({ "instances": { "old": instance }, "version": version });
        let (state, _) =
            crate::services::persistence::parse_state(&file.to_string()).expect("state");
        let instance = &state.instances["old"];
        (instance.runtime.as_ref().map(|rt| rt.seeding_secs), instance.config.initial_seeding_secs)
    };
    // Complete: all its time was seeding (the config is complete too)
    assert_eq!(runtime(1, 0, None), (Some(7_200), 3_600));
    // Still downloading: none of it
    assert_eq!(runtime(1, 10, None), (Some(0), 3_600));
    // Counted from 0 by the version that introduced it: repaired
    assert_eq!(runtime(1, 0, Some(60)), (Some(7_200), 3_600));
    // A current save is kept
    assert_eq!(runtime(2, 0, Some(60)).0, Some(60));
}

/// A tracker that answers and keeps the event and the client of each announce ("started qB").
async fn recording_tracker() -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let announce = format!("http://{}/announce", listener.local_addr().unwrap());
    let events = Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = Arc::clone(&events);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = [0u8; 4096];
            let read = socket.read(&mut buf).await.unwrap_or(0);
            let request = String::from_utf8_lossy(&buf[..read]).to_string();
            let get = |name: &str| {
                request
                    .split(['?', '&', ' '])
                    .find_map(|part| part.strip_prefix(name)?.strip_prefix('='))
                    .unwrap_or_default()
                    .to_string()
            };
            let client = get("peer_id").chars().skip(1).take(2).collect::<String>();
            log.lock().unwrap().push(format!("{} {client}", get("event")));
            let body = "d8:completei5e10:incompletei5e8:intervali1800e5:peers0:e";
            let answer = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(answer.as_bytes()).await;
        }
    });
    (announce, events)
}

async fn wait_for_events(events: &std::sync::Mutex<Vec<String>>, count: usize) -> Vec<String> {
    for _ in 0..200 {
        if events.lock().unwrap().len() >= count {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    events.lock().unwrap().clone()
}

#[tokio::test]
async fn the_tracker_is_told_about_a_client_changed_while_running() {
    let temp = tempfile::tempdir().unwrap();
    let state = AppState::new(&temp.path().to_string_lossy());
    let (announce, events) = recording_tracker().await;
    let torrent = TorrentInfo { announce, ..torrent() };
    let config = FakerConfig::default()
        .with_changes(&serde_json::json!({ "client_type": "qbittorrent" }))
        .unwrap();
    state.create_instance("a", torrent, config).await.unwrap();
    state.start_instance("a").await.unwrap();

    // Another setting, with or without the version in use: nothing is said
    let version = rustatio_core::client_definitions()
        .into_iter()
        .find(|client| client.id == "qbittorrent")
        .unwrap()
        .default_version;
    let same = serde_json::json!({ "upload_rate": 12.0, "client_version": version });
    state.change_instance_config("a", &same).await.unwrap();
    assert_eq!(wait_for_events(&events, 1).await, ["started qB"]);

    let other = serde_json::json!({ "client_type": "transmission" });
    let (done, failed) = state.bulk_update_configs(vec![("a".to_string(), other)]).await;
    assert_eq!((done.len(), failed.len()), (1, 0));
    assert_eq!(wait_for_events(&events, 3).await, ["started qB", "stopped qB", "started TR"]);
    let instances = state.instances.read().await;
    assert_eq!(instances["a"].faker.state(), FakerState::Running);
}

#[tokio::test]
async fn a_silent_tracker_does_not_hold_a_client_change() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = tempfile::tempdir()?;
    let state = AppState::new(&temp.path().to_string_lossy());
    let (announce, tracker) = silent_tracker().await?;
    let mut entries = Vec::new();
    for byte in 1..=20 {
        let id = byte.to_string();
        let torrent = TorrentInfo { announce: announce.clone(), ..torrent_with_hash(byte) };
        state.create_instance(&id, torrent, FakerConfig::default()).await?;
        set_instance_state(&state, &id, FakerState::Running).await;
        entries.push((id, serde_json::json!({ "client_type": "deluge" })));
    }
    let change = state.bulk_update_configs(entries);
    let (done, _) = tokio::time::timeout(std::time::Duration::from_secs(3), change).await?;
    assert_eq!(done.len(), 20);
    assert_eq!(state.list_instances().await.len(), 20);
    tracker.abort();
    Ok(())
}
