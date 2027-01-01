use crate::persistence;
use crate::persistence::{DaemonSettings, PersistedState};
use crate::state::{AppState, FakerInstance, InstanceInfo};
use rustatio_core::{
    AppConfig, FakerConfig, FakerState, PeerListenerStatus, ProxySettings, RatioFaker,
    RatioFakerHandle, TorrentInfo,
};
use rustatio_watch::InstanceSource;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};
use tokio::sync::{Mutex, RwLock};

fn state_path_test_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn torrent() -> TorrentInfo {
    TorrentInfo {
        info_hash: [3u8; 20],
        announce: "https://tracker.test/announce".to_string(),
        announce_list: None,
        name: "saved-torrent".to_string(),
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

fn app_state() -> AppState {
    AppState {
        fakers: Arc::new(RwLock::new(HashMap::new())),
        next_instance_id: Arc::new(RwLock::new(1)),
        config: Arc::new(RwLock::new(AppConfig::default())),
        http_client: Arc::new(RwLock::new(rustatio_core::reqwest::Client::new())),
        proxy_settings: Arc::new(RwLock::new(None)),
        peer_sharing: Arc::default(),
        watch: Arc::new(RwLock::new(None)),
        default_config: Arc::new(RwLock::new(None)),
        default_preset_settings: Arc::new(RwLock::new(None)),
        watch_settings: Arc::new(RwLock::new(None)),
        daemon_settings: Arc::new(RwLock::new(None)),
        should_exit: Arc::new(AtomicBool::new(false)),
        close_prompt_open: Arc::new(AtomicBool::new(false)),
        peer_listener: Arc::new(RwLock::new(None)),
        peer_listener_status: Arc::new(RwLock::new(PeerListenerStatus::default())),
        final_state_saved: Arc::default(),
        config_changes: Arc::default(),
        changed_configs: Arc::default(),
        save_lock: Arc::default(),
    }
}

async fn insert_instance(state: &AppState, id: u32, config: FakerConfig) {
    let info = torrent();
    let torrent = Arc::new(info.clone());
    let summary = Arc::new(info.summary());
    let faker =
        RatioFaker::new(Arc::clone(&torrent), config.clone(), Some(state.http_client().await));
    assert!(faker.is_ok());
    let faker = faker.unwrap_or_else(|_| unreachable!());

    state.fakers.write().await.insert(
        id,
        FakerInstance {
            faker: Arc::new(RatioFakerHandle::new(faker)),
            torrent,
            summary,
            config,
            cumulative_uploaded: 0,
            cumulative_downloaded: 0,
            tags: vec!["alpha".to_string()],
            created_at: 7,
            source: InstanceSource::WatchFolder,
        },
    );
}

#[tokio::test]
async fn build_summary_exposes_instance_metadata_and_source() {
    let state = app_state();
    insert_instance(&state, 5, FakerConfig::default()).await;

    let fakers = state.fakers.read().await;
    assert!(fakers.contains_key(&5));
    let Some(instance) = fakers.get(&5) else {
        return;
    };

    let summary =
        instance.faker.with_stats(|stats| crate::state::build_summary(5, instance, stats));

    assert_eq!(summary.id, "5");
    assert_eq!(summary.name, "saved-torrent");
    assert_eq!(summary.info_hash, "0303030303030303030303030303030303030303");
    assert_eq!(summary.primary_tracker_host.as_deref(), Some("tracker.test"));
    assert_eq!(summary.state, "stopped");
    assert_eq!(summary.source, "watch_folder");
    assert_eq!(summary.tags, vec!["alpha".to_string()]);
    assert_eq!(summary.total_size, 1024);
    assert_eq!(summary.created_at, 7);
}

#[tokio::test]
async fn build_persisted_state_keeps_instance_config_as_source_of_truth() {
    let state = app_state();
    let config = FakerConfig {
        upload_rate: 321.0,
        port: 51413,
        stop_at_ratio: Some(3.5),
        ..FakerConfig::default()
    };

    insert_instance(&state, 5, config.clone()).await;

    let persisted = state.build_persisted_state().await;
    assert_eq!(persisted.instances.len(), 1);

    let saved = persisted.instances.get(&5);
    assert!(saved.is_some());
    let saved = saved.unwrap_or_else(|| unreachable!());
    assert_eq!(saved.config.upload_rate, config.upload_rate);
    assert_eq!(saved.config.port, config.port);
    assert_eq!(saved.config.stop_at_ratio, config.stop_at_ratio);
    assert!(saved.from_watch_folder);
    assert_eq!(saved.tags, vec!["alpha".to_string()]);
}

#[tokio::test]
async fn build_persisted_state_blocking_matches_async_snapshot() {
    let state = app_state();
    let config = FakerConfig {
        upload_rate: 321.0,
        port: 51413,
        stop_at_ratio: Some(3.5),
        ..FakerConfig::default()
    };

    insert_instance(&state, 5, config).await;

    let async_state = state.build_persisted_state().await;
    let blocking_state = tokio::task::spawn_blocking({
        let state = state.clone();
        move || state.build_persisted_state_blocking()
    })
    .await;
    assert!(blocking_state.is_ok());
    let blocking_state = blocking_state.unwrap_or_else(|_| unreachable!());

    assert_eq!(blocking_state.next_instance_id, async_state.next_instance_id);
    assert_eq!(blocking_state.version, async_state.version);

    let async_default = serde_json::to_value(async_state.default_config);
    assert!(async_default.is_ok());
    let async_default = async_default.unwrap_or_else(|_| unreachable!());

    let blocking_default = serde_json::to_value(blocking_state.default_config);
    assert!(blocking_default.is_ok());
    let blocking_default = blocking_default.unwrap_or_else(|_| unreachable!());
    assert_eq!(blocking_default, async_default);

    let async_watch = serde_json::to_value(async_state.watch_settings);
    assert!(async_watch.is_ok());
    let async_watch = async_watch.unwrap_or_else(|_| unreachable!());

    let blocking_watch = serde_json::to_value(blocking_state.watch_settings);
    assert!(blocking_watch.is_ok());
    let blocking_watch = blocking_watch.unwrap_or_else(|_| unreachable!());
    assert_eq!(blocking_watch, async_watch);

    let async_instance = async_state.instances.get(&5);
    assert!(async_instance.is_some());
    let async_instance = async_instance.unwrap_or_else(|| unreachable!());

    let blocking_instance = blocking_state.instances.get(&5);
    assert!(blocking_instance.is_some());
    let blocking_instance = blocking_instance.unwrap_or_else(|| unreachable!());

    assert_eq!(blocking_instance.id, async_instance.id);
    assert_eq!(blocking_instance.cumulative_uploaded, async_instance.cumulative_uploaded);
    assert_eq!(blocking_instance.cumulative_downloaded, async_instance.cumulative_downloaded);
    assert_eq!(blocking_instance.created_at, async_instance.created_at);
    assert_eq!(blocking_instance.tags, async_instance.tags);
    assert_eq!(blocking_instance.from_watch_folder, async_instance.from_watch_folder);
    assert!(blocking_instance.updated_at >= async_instance.updated_at);
    assert!(blocking_instance.updated_at <= async_instance.updated_at.saturating_add(1));

    let async_torrent = serde_json::to_value(&async_instance.torrent);
    assert!(async_torrent.is_ok());
    let async_torrent = async_torrent.unwrap_or_else(|_| unreachable!());

    let blocking_torrent = serde_json::to_value(&blocking_instance.torrent);
    assert!(blocking_torrent.is_ok());
    let blocking_torrent = blocking_torrent.unwrap_or_else(|_| unreachable!());
    assert_eq!(blocking_torrent, async_torrent);

    let async_config = serde_json::to_value(&async_instance.config);
    assert!(async_config.is_ok());
    let async_config = async_config.unwrap_or_else(|_| unreachable!());

    let blocking_config = serde_json::to_value(&blocking_instance.config);
    assert!(blocking_config.is_ok());
    let blocking_config = blocking_config.unwrap_or_else(|_| unreachable!());
    assert_eq!(blocking_config, async_config);

    let async_state_value = serde_json::to_value(async_instance.state);
    assert!(async_state_value.is_ok());
    let async_state_value = async_state_value.unwrap_or_else(|_| unreachable!());

    let blocking_state_value = serde_json::to_value(blocking_instance.state);
    assert!(blocking_state_value.is_ok());
    let blocking_state_value = blocking_state_value.unwrap_or_else(|_| unreachable!());
    assert_eq!(blocking_state_value, async_state_value);
}

#[test]
fn instance_info_serializes_server_style_shape() {
    let info = InstanceInfo {
        id: "5".to_string(),
        torrent: torrent().summary(),
        config: FakerConfig::default(),
        stats: RatioFaker::stats_from_config(&FakerConfig::default()),
        created_at: 7,
        source: "watch_folder".to_string(),
        tags: vec!["alpha".to_string()],
    };

    let json = serde_json::to_value(info);
    assert!(json.is_ok());
    let json = json.unwrap_or_else(|_| unreachable!());

    assert_eq!(json.get("id").and_then(serde_json::Value::as_str), Some("5"));
    assert!(json.get("torrent").is_some());
    assert!(json.get("config").is_some());
    assert!(json.get("stats").is_some());
    assert_eq!(json.get("source").and_then(serde_json::Value::as_str), Some("watch_folder"));
}

#[tokio::test]
async fn the_change_marker_follows_the_instances_and_their_changes() {
    let state = app_state();
    let mut seen = vec![state.change_marker().await];
    insert_instance(&state, 5, FakerConfig::default()).await;
    seen.push(state.change_marker().await);
    insert_instance(&state, 6, FakerConfig::default()).await;
    seen.push(state.change_marker().await);
    assert_eq!(seen.last(), Some(&state.change_marker().await), "no change, same number");

    let faker = state.fakers.read().await.get(&5).map(|i| Arc::clone(&i.faker));
    assert!(faker.unwrap_or_else(|| unreachable!()).pause().await.is_ok());
    seen.push(state.change_marker().await);
    if let Some(instance) = state.fakers.write().await.get_mut(&6) {
        instance.tags.push("SR".to_string());
    }
    seen.push(state.change_marker().await);
    let changes = serde_json::json!({ "stop_at_ratio": 2 });
    assert!(state.change_config(6, &changes).await.is_ok());
    seen.push(state.change_marker().await);

    let distinct: std::collections::HashSet<u64> = seen.iter().copied().collect();
    assert_eq!(distinct.len(), seen.len());
}

#[tokio::test]
async fn the_exit_keeps_the_states_and_stops_everything() {
    let _guard = state_path_test_lock().lock().await;
    let temp = tempfile::tempdir().unwrap_or_else(|_| unreachable!());
    persistence::set_test_state_file_path(Some(temp.path().join("desktop-state.json")));

    let state = app_state();
    insert_instance(&state, 5, FakerConfig::default()).await;
    let faker = state.fakers.read().await.get(&5).map(|i| Arc::clone(&i.faker));
    let faker = faker.unwrap_or_else(|| unreachable!());
    assert!(faker.pause().await.is_ok());
    let before = faker.state();
    assert_ne!(before, rustatio_core::FakerState::Stopped);

    let exiting = state.clone();
    let saved = tokio::task::spawn_blocking(move || exiting.save_final_state_blocking()).await;
    assert!(saved.is_ok_and(|result| result.is_ok()));
    state.stop_all(std::time::Duration::from_secs(5)).await;
    assert_ne!(faker.state(), before);
    assert!(state.save_state().await.is_ok());

    let restored = persistence::load_state().instances.remove(&5);
    assert_eq!(restored.map(|instance| instance.state), Some(before));
    persistence::set_test_state_file_path(None);
}

#[tokio::test]
async fn apply_instance_config_saves_updated_state_immediately() {
    let _guard = state_path_test_lock().lock().await;
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = temp.unwrap_or_else(|_| unreachable!());
    let path = temp.path().join("desktop-state.json");
    persistence::set_test_state_file_path(Some(path));

    let state = app_state();
    insert_instance(&state, 5, FakerConfig::default()).await;

    let updated = FakerConfig {
        upload_rate: 444.0,
        download_rate: 222.0,
        port: 51413,
        stop_at_ratio: Some(4.0),
        ..FakerConfig::default()
    };

    let result = state.apply_instance_config(5, &serde_json::json!(updated)).await;
    assert!(result.is_ok());

    let persisted = persistence::load_state();
    let saved = persisted.instances.get(&5);
    assert!(saved.is_some());
    let saved = saved.unwrap_or_else(|| unreachable!());
    assert_eq!(saved.config.upload_rate, updated.upload_rate);
    assert_eq!(saved.config.port, updated.port);
    assert_eq!(saved.config.stop_at_ratio, updated.stop_at_ratio);

    persistence::set_test_state_file_path(None);
}

#[tokio::test]
async fn apply_instance_config_rolls_back_when_save_fails() {
    let _guard = state_path_test_lock().lock().await;
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = temp.unwrap_or_else(|_| unreachable!());
    let blocker = temp.path().join("blocked-parent");
    let blocker_write = std::fs::write(&blocker, b"not a directory");
    assert!(blocker_write.is_ok());
    let path = blocker.join("desktop-state.json");
    persistence::set_test_state_file_path(Some(path));

    let state = app_state();
    let original = FakerConfig { upload_rate: 111.0, port: 40000, ..FakerConfig::default() };
    insert_instance(&state, 5, original.clone()).await;

    let updated = FakerConfig { upload_rate: 444.0, port: 51413, ..FakerConfig::default() };

    let result = state.apply_instance_config(5, &serde_json::json!(updated)).await;
    assert!(result.is_err());

    let fakers = state.fakers.read().await;
    let instance = fakers.get(&5);
    assert!(instance.is_some());
    let instance = instance.unwrap_or_else(|| unreachable!());
    assert_eq!(instance.config.upload_rate, original.upload_rate);
    assert_eq!(instance.config.port, original.port);
    assert_eq!(instance.faker.effective_port().await, original.port);

    persistence::set_test_state_file_path(None);
}

#[tokio::test]
async fn save_state_persists_bulk_style_config_changes() {
    let _guard = state_path_test_lock().lock().await;
    let temp = tempfile::tempdir();
    assert!(temp.is_ok());
    let temp = temp.unwrap_or_else(|_| unreachable!());
    let path = temp.path().join("desktop-state.json");
    persistence::set_test_state_file_path(Some(path));

    let state = app_state();
    let updated = FakerConfig {
        upload_rate: 777.0,
        port: 42424,
        stop_at_ratio: Some(5.0),
        ..FakerConfig::default()
    };

    insert_instance(&state, 5, FakerConfig::default()).await;

    {
        let mut fakers = state.fakers.write().await;
        let instance = fakers.get_mut(&5);
        assert!(instance.is_some());
        let instance = instance.unwrap_or_else(|| unreachable!());
        instance.config = updated.clone();
    }

    let saved = state.save_state().await;
    assert!(saved.is_ok());

    let persisted = persistence::load_state();
    let saved = persisted.instances.get(&5);
    assert!(saved.is_some());
    let saved = saved.unwrap_or_else(|| unreachable!());
    assert_eq!(saved.config.upload_rate, updated.upload_rate);
    assert_eq!(saved.config.port, updated.port);
    assert_eq!(saved.config.stop_at_ratio, updated.stop_at_ratio);

    persistence::set_test_state_file_path(None);
}

#[tokio::test]
async fn proxy_settings_are_included_in_persisted_state() {
    let state = app_state();
    let settings = ProxySettings {
        enabled: true,
        url: "socks5h://127.0.0.1:1080".to_string(),
        ..ProxySettings::default()
    };
    *state.proxy_settings.write().await = Some(settings.clone());

    let persisted = state.build_persisted_state().await;
    assert_eq!(persisted.proxy_settings, Some(settings.clone()));

    let blocking = tokio::task::spawn_blocking({
        let state = state.clone();
        move || state.build_persisted_state_blocking()
    })
    .await;
    assert!(blocking.is_ok());
    let blocking = blocking.unwrap_or_else(|_| unreachable!());
    assert_eq!(blocking.proxy_settings, Some(settings));
}

#[tokio::test]
async fn daemon_settings_are_included_in_persisted_state() {
    let state = app_state();
    let mut settings = DaemonSettings { autostart: true, ..DaemonSettings::default() };
    settings.env.insert("DRY_RUN".to_string(), serde_json::json!(true));
    *state.daemon_settings.write().await = Some(settings.clone());

    let persisted = state.build_persisted_state().await;
    assert_eq!(persisted.daemon_settings, Some(settings.clone()));

    let json = serde_json::to_string(&persisted).unwrap_or_default();
    let restored: Result<PersistedState, _> = serde_json::from_str(&json);
    assert_eq!(restored.ok().and_then(|restored| restored.daemon_settings), Some(settings));
}

#[test]
fn state_files_without_daemon_settings_still_load() {
    let restored: Result<PersistedState, _> =
        serde_json::from_str(r#"{"instances":{},"next_instance_id":1,"version":1}"#);
    assert!(restored.is_ok_and(|restored| restored.daemon_settings.is_none()));
}

#[tokio::test]
async fn set_proxy_settings_rejects_invalid_url() {
    let state = app_state();
    let invalid = ProxySettings {
        enabled: true,
        url: "ftp://proxy:21".to_string(),
        ..ProxySettings::default()
    };

    assert!(state.set_proxy_settings(invalid).await.is_err());
    assert_eq!(state.proxy_settings().await, ProxySettings::default());
}

fn uploaded_of(state_faker: &RatioFakerHandle) -> u64 {
    state_faker.with_stats(|stats| stats.uploaded)
}

#[tokio::test]
async fn the_initial_upload_is_taken_until_something_is_sent() {
    let state = app_state();
    insert_instance(&state, 5, FakerConfig::default()).await;
    let mb = 1024 * 1024;

    // Chosen before the first start (bulk edit, form, daemon): the instance takes it
    let changes = serde_json::json!({ "initial_uploaded": 100 * mb });
    assert!(state.change_config(5, &changes).await.is_ok());
    let faker = state.fakers.read().await.get(&5).map(|i| Arc::clone(&i.faker));
    let faker = faker.unwrap_or_else(|| unreachable!());
    assert_eq!(uploaded_of(&faker), 100 * mb);
    assert_eq!(state.fakers.read().await[&5].cumulative_uploaded, 100 * mb);

    // Something sent: the totals are kept
    faker.set_initial_uploaded(150 * mb).await;
    state.fakers.write().await.get_mut(&5).unwrap_or_else(|| unreachable!()).cumulative_uploaded =
        150 * mb;
    let changes = serde_json::json!({ "initial_uploaded": 300 * mb });
    assert!(state.change_config(5, &changes).await.is_ok());
    assert_eq!(uploaded_of(&faker), 150 * mb);
    assert_eq!(state.fakers.read().await[&5].cumulative_uploaded, 150 * mb);

    // The start keeps the value asked for only while nothing is sent
    assert!(super::nothing_sent(0, 0));
    assert!(super::nothing_sent(100, 100));
    assert!(!super::nothing_sent(150, 100));
}

#[tokio::test]
async fn the_form_sets_the_initial_upload_of_a_new_instance() {
    let _guard = state_path_test_lock().lock().await;
    let temp = tempfile::tempdir().unwrap_or_else(|_| unreachable!());
    persistence::set_test_state_file_path(Some(temp.path().join("desktop-state.json")));

    let state = app_state();
    insert_instance(&state, 5, FakerConfig::default()).await;
    let config = FakerConfig { initial_uploaded: 42, ..FakerConfig::default() };
    assert!(state.apply_instance_config(5, &serde_json::json!(config)).await.is_ok());
    let fakers = state.fakers.read().await;
    assert_eq!((fakers[&5].cumulative_uploaded, uploaded_of(&fakers[&5].faker)), (42, 42));
    drop(fakers);

    persistence::set_test_state_file_path(None);
}

// The engine takes its ids with `block_in_place`
#[tokio::test(flavor = "multi_thread")]
async fn deleting_several_instances_frees_their_watch_folder_files() {
    let _guard = state_path_test_lock().lock().await;
    let temp = tempfile::tempdir().unwrap_or_else(|_| unreachable!());
    let state_file = temp.path().join("desktop-state.json");
    persistence::set_test_state_file_path(Some(state_file.clone()));
    let folder = temp.path().join("watch");
    std::fs::create_dir_all(&folder).unwrap_or_else(|_| unreachable!());
    std::fs::write(
        folder.join("sample.torrent"),
        "d8:announce11:http://x/an4:infod6:lengthi1024e4:name6:sample\
         12:piece lengthi1024e6:pieces20:aaaaaaaaaaaaaaaaaaaaee",
    )
    .unwrap_or_else(|_| unreachable!());

    let state = app_state();
    let engine = crate::watch::DesktopWatchEngine::new(state.clone());
    let config = rustatio_watch::EngineConfig {
        watch_dir: folder,
        auto_start: false,
        enabled: true,
        max_depth: 1,
    };
    let mut watch = rustatio_watch::WatchService::new(config, Arc::new(engine));
    assert!(watch.start().await.is_ok());
    watch.wait_indexed().await;
    *state.watch.write().await = Some(watch);
    let ids: Vec<u32> = state.fakers.read().await.keys().copied().collect();
    assert_eq!(ids.len(), 1);

    let (removed, missing) = state.remove_instances(&[ids[0], 999]).await;
    assert_eq!((removed, missing), (ids.clone(), vec![999]));
    assert!(state.fakers.read().await.is_empty());
    assert!(persistence::load_state().instances.is_empty(), "saved at once");

    // Before the fix, the file stayed "loaded" without an instance, and a copy was ignored
    let watch = state.watch.read().await;
    let watch = watch.as_ref().unwrap_or_else(|| unreachable!());
    let files = watch.list_files().await;
    assert_eq!(files[0].status, rustatio_watch::WatchedFileStatus::Pending);
    assert!(watch.reload_file("sample.torrent").await.is_ok());
    assert_eq!(state.fakers.read().await.len(), 1);
    drop(state_file);

    persistence::set_test_state_file_path(None);
}

#[test]
fn a_save_without_seeding_time_takes_the_run_time_of_a_complete_torrent() {
    let instance = |version: u32, completion: f64, seeding: Option<u64>| {
        let config = FakerConfig {
            completion_percent: completion,
            initial_elapsed_secs: 7_200,
            initial_seeding_secs: seeding.unwrap_or(0),
            ..FakerConfig::default()
        };
        let mut config = serde_json::to_value(config).unwrap_or_default();
        if seeding.is_none() {
            config.as_object_mut().map(|fields| fields.remove("initial_seeding_secs"));
        }
        let file = serde_json::json!({
            "instances": { "1": {
                "id": 1, "torrent": torrent().summary(), "config": config,
                "cumulative_uploaded": 0, "cumulative_downloaded": 0, "state": "Stopped",
                "created_at": 1, "updated_at": 1,
            } },
            "next_instance_id": 2,
            "version": version,
        });
        let (state, _) =
            persistence::parse_state(&file.to_string()).unwrap_or_else(|e| panic!("{e}"));
        state.instances[&1].config.initial_seeding_secs
    };
    assert_eq!(instance(1, 100.0, None), 7_200, "complete: all of its time");
    assert_eq!(instance(1, 40.0, None), 0, "still downloading: none of it");
    assert_eq!(instance(1, 100.0, Some(60)), 7_200, "counted from 0: repaired");
    assert_eq!(instance(2, 100.0, Some(60)), 60, "a current save is kept");
}

#[tokio::test]
async fn the_final_save_counts_the_last_seconds_of_a_running_torrent() {
    let state = app_state();
    insert_instance(&state, 5, FakerConfig { upload_rate: 100.0, ..FakerConfig::default() }).await;
    let faker = state.fakers.read().await.get(&5).map(|i| Arc::clone(&i.faker));
    let faker = faker.unwrap_or_else(|| unreachable!());
    let mut running = faker.stats_snapshot();
    running.state = rustatio_core::FakerState::Running;
    faker.restore_snapshot(running).await;
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;

    state.settle_all().await;
    // Before the fix, what was sent since the last update was not saved
    assert!(faker.stats_snapshot().elapsed_time >= std::time::Duration::from_secs(1));
    assert!(faker.stats_snapshot().uploaded > 0);
}

#[test]
fn a_reimported_torrent_goes_on_from_its_current_totals() {
    // Settings of the form: 50 MB already sent, created at 0 %
    let mut config = FakerConfig { initial_uploaded: 50 << 20, ..FakerConfig::default() };
    let mut stats = rustatio_core::RatioFaker::stats_from_config(&config);
    stats.uploaded = 900 << 20;
    stats.downloaded = 300 << 20;
    stats.elapsed_time = std::time::Duration::from_secs(5_000);
    stats.seeding_time = std::time::Duration::from_secs(4_000);
    stats.torrent_completion = 100.0;

    crate::commands::instances::continue_from(&mut config, &stats);
    assert_eq!((config.initial_uploaded, config.initial_downloaded), (900 << 20, 300 << 20));
    assert_eq!((config.initial_elapsed_secs, config.initial_seeding_secs), (5_000, 4_000));
    assert_eq!(config.completion_percent, 100.0);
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
    let state = app_state();
    let (announce, events) = recording_tracker().await;
    let config = FakerConfig::default()
        .with_changes(&serde_json::json!({ "client_type": "qbittorrent" }))
        .unwrap();
    insert_instance(&state, 9, config).await;
    let faker = Arc::clone(&state.fakers.read().await[&9].faker);
    faker.set_torrent(Arc::new(TorrentInfo { announce, ..torrent() })).await;
    faker.start().await.unwrap();

    let other = serde_json::json!({ "client_type": "transmission" });
    state.change_config(9, &other).await.unwrap();
    assert_eq!(wait_for_events(&events, 3).await, ["started qB", "stopped qB", "started TR"]);
    assert_eq!(faker.state(), rustatio_core::FakerState::Running);
}

#[tokio::test]
async fn another_torrent_starts_without_the_totals_of_the_previous_one() {
    use crate::commands::place_torrent;

    let state = app_state();
    let config = FakerConfig {
        upload_rate: 77.0,
        completion_percent: 100.0,
        initial_uploaded: 400,
        initial_seeding_secs: 60,
        ..FakerConfig::default()
    };
    insert_instance(&state, 5, config).await;
    if let Some(instance) = state.fakers.write().await.get_mut(&5) {
        instance.cumulative_uploaded = 500;
        instance.cumulative_downloaded = 300;
    }

    let other = TorrentInfo { info_hash: [9u8; 20], ..torrent() };
    assert!(place_torrent(&state, 5, other).await.is_ok());

    let fakers = state.fakers.read().await;
    let instance = fakers.get(&5).unwrap_or_else(|| unreachable!());
    assert_eq!((instance.cumulative_uploaded, instance.cumulative_downloaded), (0, 0));
    assert_eq!(instance.config.upload_rate, 77.0, "the settings stay");
    let stats = instance.faker.stats_snapshot();
    assert_eq!((stats.uploaded, stats.downloaded, stats.seeding_time.as_secs()), (0, 0, 0));
    assert_eq!(stats.torrent_completion, 0.0);
}

#[test]
fn one_unreadable_instance_does_not_hide_the_others() {
    let config = serde_json::to_value(FakerConfig::default()).unwrap_or_default();
    let instance = |id: u32| {
        serde_json::json!({
            "id": id, "torrent": torrent().summary(), "config": config,
            "cumulative_uploaded": 1, "cumulative_downloaded": 0, "state": "Stopped",
            "created_at": 0, "updated_at": 0,
        })
    };
    let mut bad = instance(2);
    bad["config"]["port"] = serde_json::json!("not a port");
    let file = serde_json::json!({
        "instances": { "1": instance(1), "2": bad }, "next_instance_id": 3, "version": 1,
    });
    let (state, lost) =
        persistence::parse_state(&file.to_string()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(state.instances.keys().collect::<Vec<_>>(), [&1]);
    assert_eq!(lost.len(), 1);
    assert!(lost[0].starts_with("2: "), "{lost:?}");
}

#[tokio::test]
async fn a_value_no_torrent_can_have_is_refused() {
    let state = app_state();
    insert_instance(&state, 7, FakerConfig::default()).await;
    for changes in [
        serde_json::json!({ "port": 0 }),
        serde_json::json!({ "upload_rate": -5.0 }),
        serde_json::json!({ "completion_percent": 150.0 }),
    ] {
        assert!(state.change_config(7, &changes).await.is_err(), "{changes}");
    }
    assert!(state.change_config(7, &serde_json::json!({ "upload_rate": 0.0 })).await.is_ok());
    assert_eq!(state.fakers.read().await[&7].config.port, FakerConfig::default().port);
}

#[tokio::test]
async fn a_restart_keeps_the_tracker_retries_and_what_is_still_to_be_told() {
    let state = app_state();
    insert_instance(&state, 1, FakerConfig::default()).await;
    let saved = |state: PersistedState| state.instances[&1].clone();
    {
        let faker = Arc::clone(&state.fakers.read().await[&1].faker);
        let mut stats = faker.stats_snapshot();
        stats.left = 0;
        stats.completion_due = true;
        stats.stop_condition_met = true;
        stats.tracker_error = Some("Tracker unavailable".to_string());
        faker.restore_snapshot(stats).await;
    }
    let mut instance = saved(state.build_persisted_state().await);
    let json = serde_json::to_string(&instance).unwrap();
    let state = Arc::new(state);
    let same = Arc::clone(&state);
    let blocking = tokio::task::spawn_blocking(move || same.build_persisted_state_blocking());
    assert_eq!(serde_json::to_string(&saved(blocking.await.unwrap())).unwrap(), json);
    instance.config.completion_percent = 100.0;
    instance.config.post_stop_action = rustatio_core::PostStopAction::DeleteInstance;

    for (before, retries, starts, after) in [
        (FakerState::Stopped, true, false, FakerState::Stopped),
        (FakerState::Running, false, true, FakerState::Stopped),
        // The app was closed before the instance that reached its limit was deleted
        (FakerState::Stopping, false, true, FakerState::Stopped),
        (FakerState::Paused, false, false, FakerState::Paused),
    ] {
        instance.state = before;
        let client = rustatio_core::reqwest::Client::new();
        let faker = instance.restore(Arc::new(torrent()), client).await.unwrap();
        assert_eq!(faker.can_retry_tracker().await, retries, "{before:?}");
        assert_eq!(instance.starts_again(), starts, "{before:?}");
        let stats = faker.stats_snapshot();
        assert_eq!(stats.tracker_retry_at_ms.is_some(), retries, "{before:?}");
        assert_eq!(stats.state, after, "{before:?}");
        assert!(stats.completion_due, "{before:?}");
    }
    instance.state = FakerState::Stopping;
    instance.stop_condition_met = false;
    assert!(!instance.starts_again(), "stopped by the user");
}

#[tokio::test]
async fn one_setting_of_the_form_leaves_those_the_daemon_changed() {
    let _guard = state_path_test_lock().lock().await;
    let temp = tempfile::tempdir().unwrap_or_else(|_| unreachable!());
    persistence::set_test_state_file_path(Some(temp.path().join("desktop-state.json")));

    let state = app_state();
    insert_instance(&state, 5, FakerConfig::default()).await;
    let daemon = serde_json::json!({ "upload_rate": 12.0 });
    assert!(state.change_config(5, &daemon).await.is_ok());
    let form = serde_json::json!({ "port": 40000 });
    assert!(state.apply_instance_config(5, &form).await.is_ok());

    let config = state.fakers.read().await[&5].config.clone();
    assert_eq!((config.upload_rate, config.port), (12.0, 40000));
    let told = state.changed_configs.lock().map_or_default(|ids| ids.clone());
    assert_eq!(told, std::collections::HashSet::from([5]));
    persistence::set_test_state_file_path(None);
}

#[tokio::test]
async fn a_torrent_loaded_in_a_new_instance_gets_the_default_settings() {
    let state = app_state();
    *state.default_config.write().await =
        Some(FakerConfig { upload_rate: 321.0, ..FakerConfig::default() });
    assert!(crate::commands::place_torrent(&state, 7, torrent()).await.is_ok());
    assert_eq!(state.fakers.read().await[&7].config.upload_rate, 321.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_instance_archives_and_deletes_its_file_as_asked() {
    let _guard = state_path_test_lock().lock().await;
    let temp = tempfile::tempdir().unwrap();
    persistence::set_test_state_file_path(Some(temp.path().join("desktop-state.json")));
    for (archive, delete) in [(false, true), (true, true), (true, false), (false, false)] {
        let case = temp.path().join(format!("{archive}-{delete}"));
        let (folder, archived) = (case.join("watch"), case.join("archive"));
        std::fs::create_dir_all(&folder).unwrap();
        let data = "d8:announce11:http://x/an4:infod6:lengthi1024e4:name3:one\
                    12:piece lengthi1024e6:pieces20:aaaaaaaaaaaaaaaaaaaaee";
        std::fs::write(folder.join("one.torrent"), data).unwrap();

        let state = app_state();
        let config = rustatio_watch::EngineConfig {
            watch_dir: folder.clone(),
            auto_start: false,
            enabled: true,
            max_depth: 1,
        };
        let engine = crate::watch::DesktopWatchEngine::new(state.clone());
        let mut watch = rustatio_watch::WatchService::new(config, Arc::new(engine));
        watch.start().await.unwrap();
        watch.wait_indexed().await;
        *state.watch.write().await = Some(watch);
        let id = *state.fakers.read().await.keys().next().unwrap();
        {
            let mut fakers = state.fakers.write().await;
            let config = &mut fakers.get_mut(&id).unwrap().config;
            (config.archive_on_delete, config.delete_torrent_file) = (archive, delete);
        }

        // Without an archive folder nothing is lost
        if archive {
            assert!(!crate::scheduler::delete(&state, id).await);
            assert!(folder.join("one.torrent").exists());
            state.fakers.write().await.get_mut(&id).unwrap().config.archive_dir =
                Some(archived.display().to_string());
        }
        assert!(crate::scheduler::delete(&state, id).await);
        assert!(state.fakers.read().await.is_empty());
        assert_eq!(archived.join("one.torrent").exists(), archive, "{archive} {delete}");
        assert_eq!(folder.join("one.torrent").exists(), !delete, "{archive} {delete}");
    }
    persistence::set_test_state_file_path(None);
}
