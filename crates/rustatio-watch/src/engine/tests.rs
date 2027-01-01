use super::*;
use tempfile::TempDir;

#[derive(Clone, Default)]
struct MockEngine {
    instances: Arc<RwLock<Vec<InstanceState>>>,
    started: Arc<RwLock<Vec<String>>>,
    /// When set, creating an instance waits until it is notified
    gate: Option<Arc<tokio::sync::Notify>>,
    fail_create: bool,
    creations: Arc<std::sync::atomic::AtomicUsize>,
    deleted: Arc<RwLock<Vec<[u8; 20]>>>,
    reloaded: Arc<RwLock<Vec<[u8; 20]>>>,
}

impl MockEngine {
    fn with_instances(instances: Vec<InstanceState>) -> Self {
        Self {
            instances: Arc::new(RwLock::new(instances)),
            started: Arc::new(RwLock::new(Vec::new())),
            gate: None,
            fail_create: false,
            creations: Arc::default(),
            deleted: Arc::default(),
            reloaded: Arc::default(),
        }
    }

    async fn started_ids(&self) -> Vec<String> {
        self.started.read().await.clone()
    }
}

#[async_trait]
impl WatchEngine for MockEngine {
    async fn list_instances(&self) -> Vec<InstanceState> {
        self.instances.read().await.clone()
    }

    async fn create_instance(&self, _instance: NewInstance) -> Result<(), String> {
        self.creations.fetch_add(1, Ordering::Relaxed);
        if let Some(gate) = &self.gate {
            gate.notified().await;
        }
        if self.fail_create {
            return Err("create failed".to_string());
        }
        Ok(())
    }

    async fn start_instance(&self, id: &str) -> Result<(), String> {
        self.started.write().await.push(id.to_string());
        Ok(())
    }

    async fn delete_instance_by_info_hash(&self, info_hash: &[u8; 20]) -> Result<(), String> {
        self.deleted.write().await.push(*info_hash);
        self.instances.write().await.retain(|inst| inst.info_hash != *info_hash);
        Ok(())
    }

    async fn reload_trackers(&self, info_hash: &[u8; 20], _torrent: &TorrentInfo) {
        self.reloaded.write().await.push(*info_hash);
    }

    async fn find_instance_by_info_hash(&self, info_hash: &[u8; 20]) -> Option<String> {
        self.instances
            .read()
            .await
            .iter()
            .find(|inst| inst.info_hash == *info_hash)
            .map(|inst| inst.id.clone())
    }

    async fn update_instance_source_by_info_hash(
        &self,
        info_hash: &[u8; 20],
        source: InstanceSource,
    ) -> Result<(), String> {
        let mut instances = self.instances.write().await;
        for inst in instances.iter_mut() {
            if inst.info_hash == *info_hash {
                inst.source = source;
            }
        }
        Ok(())
    }

    async fn default_config(&self) -> Option<rustatio_core::FakerConfig> {
        None
    }

    fn next_instance_id(&self) -> String {
        "1".to_string()
    }
}

fn watch_instance(id: &str, state: &str) -> InstanceState {
    InstanceState {
        id: id.to_string(),
        info_hash: [1; 20],
        source: InstanceSource::WatchFolder,
        state: state.to_string(),
        name: "watch".to_string(),
    }
}

#[tokio::test]
async fn init_from_state_keeps_the_saved_state_of_watch_instances(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    let engine = MockEngine::with_instances(vec![
        watch_instance("w1", "stopped"),
        watch_instance("w2", "paused"),
    ]);
    let config = EngineConfig {
        watch_dir: temp.path().to_path_buf(),
        auto_start: true,
        enabled: true,
        max_depth: 1,
    };

    let service = WatchService::new(config, Arc::new(engine.clone()));
    service.init_from_state().await;

    // Paused or stopped before the shutdown: they stay that way
    let started = engine.started_ids().await;
    assert_eq!(started, Vec::<String>::new());
    // Their files are known: not loaded a second time
    assert!(service.loaded_hashes.read().await.contains(&[1; 20]));
    Ok(())
}

#[tokio::test]
async fn init_from_state_does_not_restart_running_watch_instances(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    let engine = MockEngine::with_instances(vec![watch_instance("w1", "running")]);
    let config = EngineConfig {
        watch_dir: temp.path().to_path_buf(),
        auto_start: true,
        enabled: true,
        max_depth: 1,
    };

    let service = WatchService::new(config, Arc::new(engine.clone()));
    service.init_from_state().await;

    let started = engine.started_ids().await;
    assert_eq!(started, Vec::<String>::new());
    Ok(())
}

#[tokio::test]
async fn init_from_state_does_not_start_when_auto_start_is_disabled(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    let engine = MockEngine::with_instances(vec![watch_instance("w1", "stopped")]);
    let config = EngineConfig {
        watch_dir: temp.path().to_path_buf(),
        auto_start: false,
        enabled: true,
        max_depth: 1,
    };

    let service = WatchService::new(config, Arc::new(engine.clone()));
    service.init_from_state().await;

    let started = engine.started_ids().await;
    assert_eq!(started, Vec::<String>::new());
    Ok(())
}

#[tokio::test]
async fn remove_files_by_info_hash_takes_every_copy() -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    std::fs::create_dir_all(&watch_dir)?;
    let archive = temp.path().join("archive");
    let config = EngineConfig {
        watch_dir: watch_dir.clone(),
        auto_start: false,
        enabled: true,
        max_depth: 1,
    };
    let service = WatchService::new(config, Arc::new(MockEngine::with_instances(vec![])));
    let hash = [7_u8; 20];
    let put = || async {
        for name in ["one.torrent", "copy.torrent", "other.torrent"] {
            std::fs::write(watch_dir.join(name), name)?;
            let hash = if name == "other.torrent" { [8; 20] } else { hash };
            service.path_to_hash.write().await.insert(PathBuf::from(name), hash);
            service.loaded_hashes.write().await.insert(hash);
        }
        Ok::<(), std::io::Error>(())
    };

    put().await?;
    assert_eq!(service.remove_files_by_info_hash(&hash, None).await?, 2);
    assert!(!service.has_file(&hash).await && service.has_file(&[8; 20]).await);
    assert!(!service.loaded_hashes.read().await.contains(&hash));

    put().await?;
    let inside = watch_dir.join("archive");
    assert!(service.remove_files_by_info_hash(&hash, Some(&inside)).await.is_err());
    assert!(service.has_file(&hash).await);
    assert_eq!(service.remove_files_by_info_hash(&hash, Some(&archive)).await?, 2);
    assert!(archive.join("one.torrent").is_file() && archive.join("copy.torrent").is_file());
    assert!(!service.has_file(&hash).await && service.has_file(&[8; 20]).await);
    // Nothing left: not an error
    assert_eq!(service.remove_files_by_info_hash(&hash, Some(&archive)).await?, 0);

    // A copy leaves the files where they are, and is never made in the watch folder
    put().await?;
    assert!(service.copy_to_archive(&hash, &inside).await.is_err());
    let before = std::fs::read_dir(&archive)?.count();
    service.copy_to_archive(&hash, &archive).await?;
    service.copy_to_archive(&[9; 20], &archive).await?;
    assert_eq!(std::fs::read_dir(&archive)?.count(), before, "already archived");
    assert!(service.has_file(&hash).await && !inside.exists());

    // The archive asked with a deletion takes the copies too
    put().await?;
    let moved = service.archive_by_info_hash(&hash, &archive).await?;
    assert_eq!(moved, Some(archive.join("copy (1).torrent")));
    assert!(archive.join("one (1).torrent").is_file());
    assert!(!service.has_file(&hash).await && service.has_file(&[8; 20]).await);
    Ok(())
}

#[test]
fn resolve_watch_file_only_accepts_torrents_of_the_folder() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    std::fs::create_dir_all(watch_dir.join("tracker"))?;
    std::fs::write(watch_dir.join("tracker").join("one.torrent"), b"d4:infod4:name1:aee")?;
    std::fs::write(watch_dir.join("notes.txt"), b"keep me")?;
    std::fs::write(temp.path().join("outside.torrent"), b"x")?;

    let (_, relative) = resolve_watch_file(&watch_dir, "tracker/one.torrent")?;
    assert_eq!(relative, PathBuf::from("tracker/one.torrent"));

    assert!(resolve_watch_file(&watch_dir, "notes.txt").is_err());
    assert!(resolve_watch_file(&watch_dir, "tracker").is_err());
    assert!(resolve_watch_file(&watch_dir, "").is_err());
    assert!(resolve_watch_file(&watch_dir, "../outside.torrent").is_err());
    Ok(())
}

#[tokio::test]
async fn archive_file_moves_the_torrent_out_of_the_watch_folder(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    std::fs::create_dir_all(&watch_dir)?;
    std::fs::write(watch_dir.join("one.torrent"), b"torrent")?;
    let archive = temp.path().join("archive");
    let config = EngineConfig { watch_dir, auto_start: false, enabled: true, max_depth: 1 };
    let service = WatchService::new(config.clone(), Arc::new(MockEngine::default()));

    let moved = service.archive_file("one.torrent", &archive).await?;

    assert_eq!(moved, archive.join("one.torrent"));
    assert!(!config.watch_dir.join("one.torrent").exists());
    assert_eq!(std::fs::read(&moved)?, b"torrent");
    Ok(())
}

#[tokio::test]
async fn archive_file_refuses_a_folder_inside_the_watch_folder(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    std::fs::create_dir_all(&watch_dir)?;
    std::fs::write(watch_dir.join("one.torrent"), b"torrent")?;
    let config = EngineConfig {
        watch_dir: watch_dir.clone(),
        auto_start: false,
        enabled: true,
        max_depth: 1,
    };
    let service = WatchService::new(config, Arc::new(MockEngine::default()));

    let result = service.archive_file("one.torrent", &watch_dir.join("archive")).await;

    assert!(result.is_err());
    assert!(watch_dir.join("one.torrent").exists());
    Ok(())
}

#[tokio::test]
async fn archive_by_info_hash_finds_the_file_of_a_watch_instance(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    std::fs::create_dir_all(watch_dir.join("tracker"))?;
    std::fs::write(watch_dir.join("tracker").join("one.torrent"), b"torrent")?;
    let archive = temp.path().join("archive");
    let config = EngineConfig {
        watch_dir: watch_dir.clone(),
        auto_start: false,
        enabled: true,
        max_depth: 2,
    };
    let service = WatchService::new(config, Arc::new(MockEngine::default()));
    service.path_to_hash.write().await.insert(PathBuf::from("tracker/one.torrent"), [7; 20]);
    service.loaded_hashes.write().await.insert([7; 20]);

    // Unknown hash: nothing to archive
    assert_eq!(service.archive_by_info_hash(&[9; 20], &archive).await?, None);

    let moved = service.archive_by_info_hash(&[7; 20], &archive).await?;

    assert_eq!(moved, Some(archive.join("one.torrent")));
    assert!(!watch_dir.join("tracker").join("one.torrent").exists());
    assert!(service.path_to_hash.read().await.is_empty());
    assert!(!service.loaded_hashes.read().await.contains(&[7; 20]));
    // File already gone: no error, nothing archived
    assert_eq!(service.archive_by_info_hash(&[7; 20], &archive).await?, None);
    Ok(())
}

fn torrent_bytes(name: &str) -> Vec<u8> {
    let mut data = format!(
        "d8:announce21:http://127.0.0.1:1/an4:infod6:lengthi1e4:name{}:{name}\
         12:piece lengthi16384e6:pieces20:",
        name.len()
    )
    .into_bytes();
    data.extend_from_slice(&[7; 20]);
    data.extend_from_slice(b"ee");
    data
}

#[tokio::test]
async fn files_dropped_together_are_loaded_together() -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    let config = EngineConfig {
        watch_dir: temp.path().to_path_buf(),
        auto_start: false,
        enabled: true,
        max_depth: 1,
    };
    let mut service = WatchService::new(config, Arc::new(MockEngine::default()));
    service.start().await?;
    // Let the watcher start
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    for i in 0..40 {
        let name = format!("t{i:02}");
        std::fs::write(temp.path().join(format!("{name}.torrent")), torrent_bytes(&name))?;
    }
    std::fs::remove_file(temp.path().join("t00.torrent"))?;

    // One after the other, they took at least 20 s
    let mut loaded = 0;
    for _ in 0..50 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        loaded = service.loaded_hashes.read().await.len();
        if loaded == 39 {
            break;
        }
    }
    assert_eq!(loaded, 39, "all the files but the removed one are loaded within 5 s");
    service.stop().await;
    Ok(())
}

#[tokio::test]
async fn start_returns_before_the_first_scan_ends() -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    std::fs::write(temp.path().join("old.torrent"), torrent_bytes("old"))?;
    let gate = Arc::new(tokio::sync::Notify::new());
    let engine = MockEngine { gate: Some(Arc::clone(&gate)), ..MockEngine::default() };
    let config = EngineConfig {
        watch_dir: temp.path().to_path_buf(),
        auto_start: false,
        enabled: true,
        max_depth: 1,
    };
    let mut service = WatchService::new(config, Arc::new(engine));

    // The creation of the instance is held: start must not wait for it
    tokio::time::timeout(std::time::Duration::from_secs(2), service.start()).await??;
    assert!(service.loaded_hashes.read().await.is_empty());
    let pending =
        tokio::time::timeout(std::time::Duration::from_millis(200), service.wait_indexed());
    assert!(pending.await.is_err(), "not indexed while the scan is held");

    gate.notify_one();
    tokio::time::timeout(std::time::Duration::from_secs(5), service.wait_indexed()).await?;
    assert_eq!(service.loaded_hashes.read().await.len(), 1);
    service.stop().await;
    Ok(())
}

#[tokio::test]
async fn a_disabled_service_is_indexed_at_once() -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    let config = EngineConfig {
        watch_dir: temp.path().to_path_buf(),
        auto_start: false,
        enabled: false,
        max_depth: 1,
    };
    let mut service = WatchService::new(config, Arc::new(MockEngine::default()));
    service.start().await?;
    tokio::time::timeout(std::time::Duration::from_secs(1), service.wait_indexed()).await?;
    Ok(())
}

#[tokio::test]
async fn a_stop_ends_the_first_scan() -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    for name in ["a", "b", "c"] {
        std::fs::write(temp.path().join(format!("{name}.torrent")), torrent_bytes(name))?;
    }
    let gate = Arc::new(tokio::sync::Notify::new());
    let engine = MockEngine { gate: Some(Arc::clone(&gate)), ..MockEngine::default() };
    let config = EngineConfig {
        watch_dir: temp.path().to_path_buf(),
        auto_start: false,
        enabled: true,
        max_depth: 1,
    };
    let mut service = WatchService::new(config, Arc::new(engine));
    service.start().await?;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;

    // Stopped while the first file is being loaded: the next ones are left to the service that
    // replaces it
    service.stop().await;
    gate.notify_one();
    tokio::time::timeout(std::time::Duration::from_secs(5), service.wait_indexed()).await?;
    assert_eq!(service.loaded_hashes.read().await.len(), 1);
    Ok(())
}

type ServiceWithFile = (TempDir, PathBuf, WatchService<MockEngine>);

/// A watch folder (`<temp>/watch`) holding `sample.torrent`.
fn service_with_file(engine: MockEngine) -> Result<ServiceWithFile, Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    std::fs::create_dir_all(&watch_dir)?;
    let file = watch_dir.join("sample.torrent");
    std::fs::write(&file, torrent_bytes("sample"))?;
    let config = EngineConfig { watch_dir, auto_start: false, enabled: true, max_depth: 1 };
    Ok((temp, file, WatchService::new(config, Arc::new(engine))))
}

#[tokio::test]
async fn the_file_is_tracked_before_its_instance_exists() -> Result<(), Box<dyn std::error::Error>>
{
    let gate = Arc::new(tokio::sync::Notify::new());
    let engine = MockEngine { gate: Some(Arc::clone(&gate)), ..MockEngine::default() };
    let (temp, file, service) = service_with_file(engine)?;
    let archive = temp.path().join("archive");
    let hash = TorrentSummary::from_bytes(&torrent_bytes("sample"))?.info_hash;

    let (loaded, archived) = tokio::join!(service.reload_file("sample.torrent"), async {
        // While the instance is being created, a rule deletes it with its file
        for _ in 0..50 {
            if !service.path_to_hash.read().await.is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let archived = service.archive_by_info_hash(&hash, &archive).await;
        gate.notify_one();
        archived
    });
    loaded?;

    assert_eq!(archived?, Some(archive.join("sample.torrent")), "the file is found");
    assert!(!file.exists());
    Ok(())
}

#[tokio::test]
async fn a_failed_creation_leaves_nothing_tracked() -> Result<(), Box<dyn std::error::Error>> {
    let engine = MockEngine { fail_create: true, ..MockEngine::default() };
    let (_temp, file, service) = service_with_file(engine)?;

    assert!(service.reload_file("sample.torrent").await.is_err());
    assert!(file.exists());
    assert!(service.path_to_hash.read().await.is_empty());
    assert!(service.loaded_hashes.read().await.is_empty(), "it can be loaded again");
    Ok(())
}

#[tokio::test]
async fn one_file_seen_twice_makes_one_instance() -> Result<(), Box<dyn std::error::Error>> {
    let gate = Arc::new(tokio::sync::Notify::new());
    let engine = MockEngine { gate: Some(Arc::clone(&gate)), ..MockEngine::default() };
    let creations = Arc::clone(&engine.creations);
    let (_temp, _file, service) = service_with_file(engine)?;

    let first = service.reload_file("sample.torrent");
    let second = async {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let context = WatchContext {
            auto_start: &service.auto_start,
            engine: &service.engine,
            loaded_hashes: &service.loaded_hashes,
            path_to_hash: &service.path_to_hash,
            watch_dir: &service.config.watch_dir,
        };
        let path = service.config.watch_dir.join("sample.torrent");
        // The first load is still creating its instance
        let result = process_torrent_file(&path, &context).await;
        gate.notify_one();
        result
    };
    // Before the fix, both loads created an instance and waited for each other
    let (first, second) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::join!(first, second)
    })
    .await?;
    first?;
    second?;
    assert_eq!(creations.load(Ordering::Relaxed), 1, "one instance");
    Ok(())
}

fn instance_of(id: &str, info_hash: [u8; 20]) -> InstanceState {
    InstanceState { info_hash, ..watch_instance(id, "running") }
}

#[tokio::test]
async fn a_reload_keeps_the_instance_and_takes_the_trackers(
) -> Result<(), Box<dyn std::error::Error>> {
    let engine = MockEngine::default();
    let (_temp, _file, service) = service_with_file(engine.clone())?;
    let hash = TorrentSummary::from_bytes(&torrent_bytes("sample"))?.info_hash;

    service.reload_file("sample.torrent").await?;
    assert_eq!(engine.creations.load(Ordering::Relaxed), 1);
    engine.instances.write().await.push(instance_of("1", hash));

    // Before the fix, each reload deleted the instance and made a new one
    service.reload_file("sample.torrent").await?;
    assert_eq!(service.reload_all().await?, 1);
    assert_eq!(engine.creations.load(Ordering::Relaxed), 1, "the instance is kept");
    assert!(engine.deleted.read().await.is_empty());
    assert_eq!(*engine.reloaded.read().await, [hash, hash], "its trackers are read again");
    assert_eq!(engine.instances.read().await.len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_file_holding_another_torrent_replaces_its_instance(
) -> Result<(), Box<dyn std::error::Error>> {
    let engine = MockEngine::default();
    let (_temp, file, service) = service_with_file(engine.clone())?;
    let hash = TorrentSummary::from_bytes(&torrent_bytes("sample"))?.info_hash;
    service.reload_file("sample.torrent").await?;
    engine.instances.write().await.push(instance_of("1", hash));

    std::fs::write(&file, torrent_bytes("other"))?;
    service.reload_file("sample.torrent").await?;
    let other = TorrentSummary::from_bytes(&torrent_bytes("other"))?.info_hash;
    assert_eq!(*engine.deleted.read().await, [hash], "the previous instance goes");
    assert_eq!(engine.creations.load(Ordering::Relaxed), 2, "a new one is made");
    assert!(engine.reloaded.read().await.is_empty());
    let tracked: Vec<_> = service.path_to_hash.read().await.values().copied().collect();
    assert_eq!(tracked, [other]);
    assert_eq!(*service.loaded_hashes.read().await, HashSet::from([other]));
    Ok(())
}

/// Waits up to 5 s for `done`.
async fn eventually(mut done: impl AsyncFnMut() -> bool) -> bool {
    for _ in 0..50 {
        if done().await {
            return true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    false
}

#[tokio::test]
async fn a_file_moved_out_of_the_folder_removes_its_instance(
) -> Result<(), Box<dyn std::error::Error>> {
    let engine = MockEngine::default();
    let (temp, file, mut service) = service_with_file(engine.clone())?;
    let hash = TorrentSummary::from_bytes(&torrent_bytes("sample"))?.info_hash;
    service.start().await?;
    service.wait_indexed().await;
    engine.instances.write().await.push(instance_of("1", hash));

    // Renamed within the folder: the same instance, found at the new place
    let renamed = file.with_file_name("renamed.torrent");
    std::fs::rename(&file, &renamed)?;
    assert!(
        eventually(async || {
            service.path_to_hash.read().await.keys().eq([&PathBuf::from("renamed.torrent")])
        })
        .await,
        "the new place is tracked, the old one forgotten"
    );
    assert!(engine.deleted.read().await.is_empty(), "the instance stays");

    // Moved out: like a deleted file
    std::fs::rename(&renamed, temp.path().join("outside.torrent"))?;
    assert!(eventually(async || !engine.deleted.read().await.is_empty()).await);
    assert_eq!(*engine.deleted.read().await, [hash]);
    assert!(service.path_to_hash.read().await.is_empty());
    assert!(service.loaded_hashes.read().await.is_empty());
    service.stop().await;
    Ok(())
}

/// A service on `watch_dir`, started, with an engine that holds nothing.
async fn started(
    watch_dir: PathBuf,
) -> Result<(MockEngine, WatchService<MockEngine>), Box<dyn std::error::Error>> {
    let engine = MockEngine::default();
    let config = EngineConfig { watch_dir, auto_start: false, enabled: true, max_depth: 1 };
    let mut service = WatchService::new(config, Arc::new(engine.clone()));
    service.start().await?;
    service.wait_indexed().await;
    Ok((engine, service))
}

#[tokio::test]
async fn a_file_deleted_from_a_relative_folder_removes_its_instance(
) -> Result<(), Box<dyn std::error::Error>> {
    // The default folder of the desktop app is "torrents", without a full path
    let temp = tempfile::Builder::new().prefix("watch-test-").tempdir_in(".")?;
    let watch_dir = PathBuf::from(temp.path().file_name().ok_or("no name")?);
    let file = watch_dir.join("sample.torrent");
    std::fs::write(&file, torrent_bytes("sample"))?;
    let hash = TorrentSummary::from_bytes(&torrent_bytes("sample"))?.info_hash;

    let (engine, mut service) = started(watch_dir).await?;
    assert!(service.loaded_hashes.read().await.contains(&hash));
    std::fs::remove_file(&file)?;
    assert!(eventually(async || *engine.deleted.read().await == [hash]).await);
    service.stop().await;
    Ok(())
}

#[tokio::test]
async fn a_folder_of_torrents_moved_in_then_out_is_followed(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let outside = temp.path().join("pack");
    std::fs::create_dir_all(&watch_dir)?;
    std::fs::create_dir_all(outside.join("too-deep"))?;
    for name in ["one", "two"] {
        std::fs::write(outside.join(format!("{name}.torrent")), torrent_bytes(name))?;
    }
    std::fs::write(outside.join("too-deep/three.torrent"), torrent_bytes("three"))?;

    let (engine, mut service) = started(watch_dir.clone()).await?;
    let inside = watch_dir.join("pack");
    std::fs::rename(&outside, &inside)?;
    assert!(eventually(async || service.loaded_hashes.read().await.len() == 2).await);
    // The file below the depth asked is not loaded later either
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    assert_eq!(service.loaded_hashes.read().await.len(), 2);

    std::fs::rename(&inside, &outside)?;
    assert!(eventually(async || engine.deleted.read().await.len() == 2).await);
    assert!(service.path_to_hash.read().await.is_empty());
    service.stop().await;
    Ok(())
}

#[tokio::test]
async fn a_folder_renamed_in_the_watch_folder_keeps_its_instances(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    let before = temp.path().join("before");
    std::fs::create_dir(&before)?;
    for i in 0..30 {
        std::fs::write(before.join(format!("{i}.torrent")), torrent_bytes(&format!("t{i}")))?;
    }
    let (engine, mut service) = started(temp.path().to_path_buf()).await?;
    std::fs::rename(&before, temp.path().join("after"))?;
    let moved = async || {
        let mapping = service.path_to_hash.read().await;
        mapping.len() == 30 && mapping.keys().all(|path| path.starts_with("after"))
    };
    assert!(eventually(moved).await);
    assert!(engine.deleted.read().await.is_empty());
    assert_eq!(engine.creations.load(Ordering::Relaxed), 30, "none created again");
    service.stop().await;
    Ok(())
}
