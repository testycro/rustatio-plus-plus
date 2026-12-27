use std::sync::Arc;

use axum::{extract::State, http::StatusCode, Json};
use rustatio_core::{FakerConfig, TorrentInfo, TorrentSummary};

use super::{grid_delete, has_grid_import_items, is_torrent_upload_field, GridDeleteRequest};
use crate::api::ServerState;
use crate::services::{AppState, WatchConfig, WatchService};

#[tokio::test]
async fn grid_delete_archives_only_in_the_allowed_folders() {
    let temp = tempfile::tempdir().expect("tempdir");
    let app = AppState::new(&temp.path().to_string_lossy());
    let (config, _) = WatchConfig::from_env();
    let watch = Arc::new(tokio::sync::RwLock::new(WatchService::new(config, app.clone())));
    let torrent: TorrentInfo = serde_json::from_value(serde_json::json!({
        "info_hash": vec![7u8; 20], "announce": "https://tracker.test/announce",
        "name": "sample", "total_size": 1024, "piece_length": 256, "num_pieces": 4,
        "is_single_file": true, "file_count": 1, "files": [],
    }))
    .expect("torrent");
    app.create_instance("a", torrent, FakerConfig::default()).await.expect("instance");

    // Neither the data folder of this test nor one of the folders of the environment
    let dir = temp.path().join("elsewhere");
    let request = GridDeleteRequest {
        ids: vec!["a".to_string()],
        archive_dir: Some(dir.display().to_string()),
    };
    let state = ServerState {
        app: app.clone(),
        watch,
        daemon: None,
        updates: crate::updates::UpdateService::new(std::env::temp_dir().as_path()),
    };
    let response = grid_delete(State(state), Json(request)).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(app.instance_exists("a").await && !dir.exists());
}

#[tokio::test]
async fn thousands_of_configs_are_updated_in_one_request() {
    use tower::ServiceExt;

    let temp = tempfile::tempdir().expect("tempdir");
    let app = AppState::new(&temp.path().to_string_lossy());
    let (config, _) = WatchConfig::from_env();
    let watch = Arc::new(tokio::sync::RwLock::new(WatchService::new(config, app.clone())));
    let entries: Vec<_> = (0..5000)
        .map(|id| serde_json::json!({ "id": id.to_string(), "config": FakerConfig::default() }))
        .collect();
    let body = serde_json::to_vec(&entries).expect("json");
    assert!(body.len() > 2 * 1024 * 1024);
    let request = axum::http::Request::post("/grid/bulk-update-configs")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(body))
        .expect("request");
    let state = ServerState {
        app,
        watch,
        daemon: None,
        updates: crate::updates::UpdateService::new(std::env::temp_dir().as_path()),
    };
    let response = super::router().with_state(state).oneshot(request).await.expect("answer");
    assert_eq!(response.status(), StatusCode::OK);
}

#[test]
fn torrent_upload_field_accepts_known_names() {
    assert!(is_torrent_upload_field(Some("file"), None));
    assert!(is_torrent_upload_field(Some("files"), None));
}

#[test]
fn torrent_upload_field_accepts_named_file_parts() {
    assert!(is_torrent_upload_field(Some("upload"), Some("sample.torrent")));
    assert!(is_torrent_upload_field(None, Some("sample.torrent")));
}

#[test]
fn torrent_upload_field_skips_config_and_empty_parts() {
    assert!(!is_torrent_upload_field(Some("config"), None));
    assert!(!is_torrent_upload_field(Some("unknown"), None));
    assert!(!is_torrent_upload_field(None, None));
}

#[test]
fn grid_import_items_treat_duplicates_as_valid_result() {
    let torrents: Vec<(String, TorrentSummary)> = Vec::new();
    let duplicates = vec!["sample.torrent: already imported".to_string()];
    let errors: Vec<String> = Vec::new();

    assert!(has_grid_import_items(&torrents, &duplicates, &errors));
}

#[test]
fn grid_import_items_require_torrents_duplicates_or_errors() {
    let torrents: Vec<(String, TorrentSummary)> = Vec::new();
    let duplicates: Vec<String> = Vec::new();
    let errors: Vec<String> = Vec::new();

    assert!(!has_grid_import_items(&torrents, &duplicates, &errors));
}
