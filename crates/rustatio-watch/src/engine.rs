use crate::archive::{archive_torrent_file, copy_torrent_file, is_inside, validate_archive_dir};
use crate::paths::relative_watch_path;
use crate::scan::{has_torrent_extension, is_torrent_file, scan_torrent_paths};
use crate::types::{EngineConfig, WatchStatus, WatchedFile, WatchedFileStatus};
use async_trait::async_trait;
use notify::event::ModifyKind;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use rustatio_core::{TorrentInfo, TorrentSummary};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use tokio::sync::{mpsc, watch as signal, RwLock};
use tokio::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceSource {
    Manual,
    WatchFolder,
}

#[derive(Clone)]
pub struct InstanceState {
    pub id: String,
    pub info_hash: [u8; 20],
    pub source: InstanceSource,
    pub state: String,
    pub name: String,
}

pub struct NewInstance {
    pub id: String,
    pub info: rustatio_core::TorrentInfo,
    pub config: rustatio_core::FakerConfig,
    pub auto_start: bool,
}

#[async_trait]
pub trait WatchEngine: Send + Sync {
    async fn list_instances(&self) -> Vec<InstanceState>;
    async fn create_instance(&self, instance: NewInstance) -> Result<(), String>;
    async fn start_instance(&self, id: &str) -> Result<(), String>;
    async fn delete_instance_by_info_hash(&self, info_hash: &[u8; 20]) -> Result<(), String>;
    async fn find_instance_by_info_hash(&self, info_hash: &[u8; 20]) -> Option<String>;
    async fn update_instance_source_by_info_hash(
        &self,
        info_hash: &[u8; 20],
        source: InstanceSource,
    ) -> Result<(), String>;
    /// The private flag read in the file of an instance, unknown for those saved by older versions
    async fn learn_private(&self, _info_hash: &[u8; 20], _private: Option<bool>) {}
    /// The trackers read again in the file of an instance, when the file is reloaded: the instance
    /// takes them, and keeps everything else (totals, settings, tags, state).
    async fn reload_trackers(&self, _info_hash: &[u8; 20], _torrent: &TorrentInfo) {}
    async fn default_config(&self) -> Option<rustatio_core::FakerConfig>;
    fn next_instance_id(&self) -> String;
}

pub struct WatchService<E: WatchEngine> {
    config: EngineConfig,
    engine: Arc<E>,
    loaded_hashes: Arc<RwLock<HashSet<[u8; 20]>>>,
    path_to_hash: Arc<RwLock<HashMap<PathBuf, [u8; 20]>>>,
    max_depth: Arc<AtomicU32>,
    auto_start: Arc<AtomicBool>,
    shutdown_tx: Option<mpsc::Sender<()>>,
    /// True once the files already in the folder are loaded (the first scan runs in the
    /// background, so that the app is ready meanwhile).
    indexed: Arc<signal::Sender<bool>>,
}

fn resolve_watch_file(watch_dir: &Path, filename: &str) -> Result<(PathBuf, PathBuf), String> {
    let path = watch_dir.join(filename);

    let canonical_watch =
        watch_dir.canonicalize().map_err(|e| format!("Failed to canonicalize watch dir: {e}"))?;
    let canonical_file = path.canonicalize().map_err(|e| format!("File not found: {e}"))?;

    if !canonical_file.starts_with(&canonical_watch) {
        return Err("Invalid file path".to_string());
    }
    // The delete/reload routes only deal with torrents: any other file of the folder (or the
    // folder itself) is left alone
    if !is_torrent_file(&canonical_file) {
        return Err("Not a .torrent file".to_string());
    }

    let relative = relative_watch_path(&canonical_watch, &canonical_file)?;
    Ok((canonical_file, relative))
}

struct HashDetachCtx<'a, E: WatchEngine> {
    engine: &'a Arc<E>,
    loaded_hashes: &'a Arc<RwLock<HashSet<[u8; 20]>>>,
    path_to_hash: &'a Arc<RwLock<HashMap<PathBuf, [u8; 20]>>>,
}

impl<E: WatchEngine> HashDetachCtx<'_, E> {
    async fn detach(
        &self,
        relative: Option<&PathBuf>,
        info_hash: &[u8; 20],
        set_manual_source: bool,
    ) {
        if let Some(path) = relative {
            self.path_to_hash.write().await.remove(path);
        }
        self.loaded_hashes.write().await.remove(info_hash);

        if set_manual_source {
            if let Err(e) = self
                .engine
                .update_instance_source_by_info_hash(info_hash, InstanceSource::Manual)
                .await
            {
                tracing::warn!("Failed to update instance source: {}", e);
            }
        }

        if let Err(e) = self.engine.delete_instance_by_info_hash(info_hash).await {
            tracing::warn!("Failed to delete instance by info hash: {}", e);
        }
    }
}

impl<E: WatchEngine + 'static> WatchService<E> {
    pub fn new(config: EngineConfig, engine: Arc<E>) -> Self {
        let auto_start = config.auto_start;
        let max_depth = config.max_depth;
        Self {
            config,
            engine,
            loaded_hashes: Arc::new(RwLock::new(HashSet::new())),
            path_to_hash: Arc::new(RwLock::new(HashMap::new())),
            max_depth: Arc::new(AtomicU32::new(max_depth)),
            auto_start: Arc::new(AtomicBool::new(auto_start)),
            shutdown_tx: None,
            indexed: Arc::new(signal::channel(false).0),
        }
    }

    /// Resolves once the files that were in the folder at the start are loaded.
    pub async fn wait_indexed(&self) {
        let mut indexed = self.indexed.subscribe();
        let _ = indexed.wait_for(|done| *done).await;
    }

    pub fn config(&self) -> EngineConfig {
        self.config.clone()
    }

    pub fn set_max_depth(&mut self, depth: u32) {
        self.config.max_depth = depth;
        self.max_depth.store(depth, Ordering::Relaxed);
    }

    pub fn set_auto_start(&mut self, enabled: bool) {
        self.config.auto_start = enabled;
        self.auto_start.store(enabled, Ordering::Relaxed);
    }

    /// Registers the instances already loaded, so that their files are not loaded twice.
    ///
    /// Their state is the one the app saved before stopping (running, paused, stopped...) and
    /// the app restores it: it is left as it is here, the auto-start only applies to new
    /// files. This used to start every watch folder instance that was not running, including
    /// the ones paused or stopped on purpose.
    pub async fn init_from_state(&self) {
        let instances = self.engine.list_instances().await;
        self.loaded_hashes
            .write()
            .await
            .extend(instances.iter().map(|instance| instance.info_hash));
    }

    /// Starts watching the folder and returns at once: the files already in it are loaded in
    /// the background (a large folder used to delay the start of the whole app). See
    /// [`Self::wait_indexed`].
    pub async fn start(&mut self) -> Result<(), String> {
        if !self.config.enabled {
            tracing::info!("Watch folder service is disabled");
            self.indexed.send_replace(true);
            return Ok(());
        }
        self.indexed.send_replace(false);

        if !self.config.watch_dir.exists() {
            if let Err(e) = std::fs::create_dir_all(&self.config.watch_dir) {
                return Err(format!("Failed to create watch directory: {e}"));
            }
            tracing::info!("Created watch directory: {:?}", self.config.watch_dir);
        }

        // Before the scan, so that the files of saved instances are not loaded again
        self.init_from_state().await;

        let (shutdown_tx, shutdown_rx) = mpsc::channel(1);
        self.shutdown_tx = Some(shutdown_tx);

        // The events give paths under the watched one: a relative folder, or one reached through a
        // link, would not match the paths of the files loaded
        let watch_dir =
            self.config.watch_dir.canonicalize().unwrap_or_else(|_| self.config.watch_dir.clone());
        let runner = WatchRunner {
            watch_dir,
            auto_start: Arc::clone(&self.auto_start),
            max_depth: Arc::clone(&self.max_depth),
            engine: Arc::clone(&self.engine),
            loaded_hashes: Arc::clone(&self.loaded_hashes),
            path_to_hash: Arc::clone(&self.path_to_hash),
            shutdown_rx,
            indexed: Arc::clone(&self.indexed),
        };

        tokio::spawn(async move {
            if let Err(e) = runner.run().await {
                tracing::error!("Watch service error: {}", e);
            }
        });

        tracing::info!(
            "Watch folder service started: {:?} (auto_start={})",
            self.config.watch_dir,
            self.config.auto_start
        );

        Ok(())
    }

    pub async fn stop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(()).await;
            tracing::info!("Watch folder service stopped");
        }
    }

    pub async fn get_status(&self) -> WatchStatus {
        let loaded_count = self.loaded_hashes.read().await.len();
        let file_count = scan_torrent_paths(&self.config.watch_dir, self.config.max_depth)
            .map_or(0, |entries| entries.len());

        WatchStatus {
            enabled: self.config.enabled,
            watch_dir: self.config.watch_dir.to_string_lossy().to_string(),
            auto_start: self.auto_start.load(Ordering::Relaxed),
            file_count,
            loaded_count,
        }
    }

    pub async fn list_files(&self) -> Vec<WatchedFile> {
        let mut files = Vec::new();
        let loaded_hashes = self.loaded_hashes.read().await;

        let Ok(entries) = scan_torrent_paths(&self.config.watch_dir, self.config.max_depth) else {
            return files;
        };

        for path in entries {
            let Ok(relative) = relative_watch_path(&self.config.watch_dir, &path) else {
                continue;
            };

            let filename = relative.to_string_lossy().to_string();
            let size = std::fs::metadata(&path).map_or(0, |m| m.len());

            let (status, info_hash, name) =
                std::fs::read(&path).map_or((WatchedFileStatus::Invalid, None, None), |data| {
                    match TorrentSummary::from_bytes(&data) {
                        Ok(torrent) => {
                            let hash = torrent.info_hash;
                            let hash_hex = hex::encode(hash);

                            let status = if loaded_hashes.contains(&hash) {
                                WatchedFileStatus::Loaded
                            } else {
                                WatchedFileStatus::Pending
                            };

                            (status, Some(hash_hex), Some(torrent.name))
                        }
                        Err(_) => (WatchedFileStatus::Invalid, None, None),
                    }
                });

            files.push(WatchedFile {
                filename,
                path: path.to_string_lossy().to_string(),
                status,
                info_hash,
                name,
                size,
            });
        }

        files.sort_by(|a, b| a.filename.cmp(&b.filename));
        files
    }

    /// Reads a file of the folder again. The instance of its torrent is kept, totals, settings,
    /// tags and state included: it only takes the trackers of the file. When the file now holds
    /// another torrent, the instance of the previous one is replaced by a new one.
    async fn reload_path(&self, path: &Path, relative: &Path) -> Result<(), String> {
        let data = read_torrent_file(path)?;
        let torrent = TorrentSummary::from_bytes(&data)
            .map_err(|e| format!("Failed to parse torrent: {e}"))?;
        let info_hash = torrent.info_hash;

        let previous = self.path_to_hash.read().await.get(relative).copied();
        if let Some(previous) = previous.filter(|previous| *previous != info_hash) {
            let detach = HashDetachCtx {
                engine: &self.engine,
                loaded_hashes: &self.loaded_hashes,
                path_to_hash: &self.path_to_hash,
            };
            detach.detach(Some(&relative.to_path_buf()), &previous, false).await;
        }

        let known = self.loaded_hashes.read().await.contains(&info_hash);
        let context = WatchContext {
            auto_start: &self.auto_start,
            engine: &self.engine,
            loaded_hashes: &self.loaded_hashes,
            path_to_hash: &self.path_to_hash,
            watch_dir: &self.config.watch_dir,
        };
        process_torrent_file(path, &context).await?;
        if known {
            self.engine.reload_trackers(&info_hash, &torrent.to_info()).await;
        }
        Ok(())
    }

    pub async fn reload_file(&self, filename: &str) -> Result<(), String> {
        let (canonical_file, relative) = resolve_watch_file(&self.config.watch_dir, filename)?;
        self.reload_path(&canonical_file, &relative).await?;
        tracing::info!("Reloaded torrent file: {}", filename);
        Ok(())
    }

    pub async fn reload_all(&self) -> Result<u32, String> {
        if !self.config.watch_dir.exists() {
            return Err("Watch directory does not exist".to_string());
        }

        let entries = scan_torrent_paths(&self.config.watch_dir, self.config.max_depth)
            .map_err(|e| format!("Failed to read watch directory: {e}"))?;

        let mut count = 0;
        for path in entries {
            let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
            let Ok(relative) = relative_watch_path(&self.config.watch_dir, &canonical) else {
                continue;
            };
            match self.reload_path(&path, &relative).await {
                Ok(()) => count += 1,
                Err(e) => tracing::warn!("Failed to process {:?}: {}", path, e),
            }
        }

        if count > 0 {
            tracing::info!("Reloaded {} torrent(s) from watch folder", count);
        }

        Ok(count)
    }

    pub async fn delete_file(&self, filename: &str) -> Result<(), String> {
        let (canonical_file, relative) = resolve_watch_file(&self.config.watch_dir, filename)?;
        let detach = HashDetachCtx {
            engine: &self.engine,
            loaded_hashes: &self.loaded_hashes,
            path_to_hash: &self.path_to_hash,
        };

        let info_hash = {
            let path_to_hash = self.path_to_hash.read().await;
            path_to_hash.get(&relative).copied()
        };

        std::fs::remove_file(&canonical_file).map_err(|e| format!("Failed to delete file: {e}"))?;

        if let Some(hash) = info_hash {
            detach.detach(Some(&relative), &hash, true).await;
        }

        Ok(())
    }

    /// The archive folder must be valid and outside the watch folder: a torrent archived inside
    /// it would be picked up and loaded again by the watcher.
    fn check_archive_dir(&self, archive_dir: &Path) -> Result<(), String> {
        validate_archive_dir(archive_dir)?;
        if is_inside(archive_dir, &self.config.watch_dir)? {
            return Err("Archive folder must be outside the watch folder".to_string());
        }
        Ok(())
    }

    /// Like [`Self::delete_file`], but moves the torrent file to `archive_dir` instead of
    /// deleting it. The file is left untouched when it cannot be archived.
    pub async fn archive_file(
        &self,
        filename: &str,
        archive_dir: &Path,
    ) -> Result<PathBuf, String> {
        let (canonical_file, relative) = resolve_watch_file(&self.config.watch_dir, filename)?;
        self.check_archive_dir(archive_dir)?;

        let detach = HashDetachCtx {
            engine: &self.engine,
            loaded_hashes: &self.loaded_hashes,
            path_to_hash: &self.path_to_hash,
        };

        let info_hash = {
            let path_to_hash = self.path_to_hash.read().await;
            path_to_hash.get(&relative).copied()
        };

        let destination = archive_torrent_file(&canonical_file, archive_dir)?;

        if let Some(hash) = info_hash {
            detach.detach(Some(&relative), &hash, true).await;
        }

        Ok(destination)
    }

    /// Archives the watch folder files of the instance with this info hash, copies included: one
    /// left there would be loaded again at the next start. Returns the new place of the first, or
    /// `Ok(None)` when there is no such file. The instance itself is left to the caller.
    pub async fn archive_by_info_hash(
        &self,
        info_hash: &[u8; 20],
        archive_dir: &Path,
    ) -> Result<Option<PathBuf>, String> {
        let mut files = self.files_of(info_hash).await;
        if files.is_empty() {
            return Ok(None);
        }
        files.sort();
        self.check_archive_dir(archive_dir)?;

        let mut first = None;
        for relative in &files {
            // Forgotten before the watcher sees that it left: it would remove the instance too
            let mut path_to_hash = self.path_to_hash.write().await;
            let destination =
                archive_torrent_file(&self.config.watch_dir.join(relative), archive_dir)?;
            path_to_hash.remove(relative);
            first.get_or_insert(destination);
        }
        self.loaded_hashes.write().await.remove(info_hash);

        Ok(first)
    }

    async fn files_of(&self, info_hash: &[u8; 20]) -> Vec<PathBuf> {
        let path_to_hash = self.path_to_hash.read().await;
        path_to_hash
            .iter()
            .filter(|(path, hash)| *hash == info_hash && self.config.watch_dir.join(path).is_file())
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// Is a torrent file with this info hash in the watch folder?
    pub async fn has_file(&self, info_hash: &[u8; 20]) -> bool {
        !self.files_of(info_hash).await.is_empty()
    }

    /// Copies the torrent file with this info hash to `archive_dir`, and leaves it in the watch
    /// folder. Nothing is done when there is none.
    pub async fn copy_to_archive(
        &self,
        info_hash: &[u8; 20],
        archive_dir: &Path,
    ) -> Result<(), String> {
        // Its copies hold the same torrent
        let Some(relative) = self.files_of(info_hash).await.into_iter().min() else {
            return Ok(());
        };
        self.check_archive_dir(archive_dir)?;
        copy_torrent_file(&self.config.watch_dir.join(relative), archive_dir).map(|_| ())
    }

    /// Takes every torrent file with this info hash out of the watch folder: moved to
    /// `archive_dir`, or deleted without one. Returns how many there were. The instance itself is
    /// left to the caller.
    pub async fn remove_files_by_info_hash(
        &self,
        info_hash: &[u8; 20],
        archive_dir: Option<&Path>,
    ) -> Result<usize, String> {
        let files = self.files_of(info_hash).await;
        if let (false, Some(dir)) = (files.is_empty(), archive_dir) {
            self.check_archive_dir(dir)?;
        }
        for relative in &files {
            let file = self.config.watch_dir.join(relative);
            // Forgotten before the watcher sees that it left: it would remove the instance too
            let mut path_to_hash = self.path_to_hash.write().await;
            match archive_dir {
                Some(dir) => {
                    archive_torrent_file(&file, dir)?;
                }
                None => std::fs::remove_file(&file)
                    .map_err(|e| format!("Failed to delete {}: {e}", file.display()))?,
            }
            path_to_hash.remove(relative);
        }
        self.loaded_hashes.write().await.remove(info_hash);
        Ok(files.len())
    }

    /// Writes the trackers of `torrent` in its files of the watch folder. Returns how many files
    /// have them now.
    pub async fn write_trackers(&self, torrent: &TorrentInfo) -> Result<usize, String> {
        let files = self.files_of(&torrent.info_hash).await;
        for relative in &files {
            let name = relative.to_string_lossy();
            let (file, _) = resolve_watch_file(&self.config.watch_dir, &name)?;
            rewrite_file(&file, |data| torrent.write_trackers(data))
                .map_err(|e| format!("{name}: {e}"))?;
        }
        Ok(files.len())
    }

    pub async fn remove_info_hash(&self, info_hash: &[u8; 20]) {
        let removed = self.loaded_hashes.write().await.remove(info_hash);
        if removed {
            tracing::info!("Removed info_hash {} from watch service", hex::encode(info_hash));
        }
    }
}

struct WatchContext<'a, E: WatchEngine> {
    auto_start: &'a Arc<AtomicBool>,
    engine: &'a Arc<E>,
    loaded_hashes: &'a Arc<RwLock<HashSet<[u8; 20]>>>,
    path_to_hash: &'a Arc<RwLock<HashMap<PathBuf, [u8; 20]>>>,
    watch_dir: &'a Path,
}

/// Largest `.torrent` file read from the watch folder.
const MAX_TORRENT_FILE_BYTES: u64 = 50 * 1024 * 1024;

fn read_torrent_file(path: &Path) -> Result<Vec<u8>, String> {
    // A FIFO or a huge file dropped in the watch folder must not block or exhaust memory
    let meta = std::fs::metadata(path).map_err(|e| format!("Failed to read torrent file: {e}"))?;
    if !meta.is_file() {
        return Err("Not a regular file".to_string());
    }
    if meta.len() > MAX_TORRENT_FILE_BYTES {
        return Err(format!("Torrent file too large ({} bytes)", meta.len()));
    }
    std::fs::read(path).map_err(|e| format!("Failed to read torrent file: {e}"))
}

/// Replaces a file in one step: an interrupted write never leaves a truncated torrent.
fn rewrite_file(
    file: &Path,
    edit: impl Fn(&[u8]) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    let data = read_torrent_file(file)?;
    let edited = edit(&data)?;
    if edited == data {
        return Ok(());
    }
    // Not a .torrent name: the watcher ignores it
    let mut temporary = file.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let written = std::fs::write(&temporary, edited)
        .and_then(|()| std::fs::set_permissions(&temporary, std::fs::metadata(file)?.permissions()))
        .and_then(|()| std::fs::rename(&temporary, file));
    written.map_err(|e| {
        let _ = std::fs::remove_file(&temporary);
        format!("Failed to write torrent file: {e}")
    })
}

async fn process_torrent_file<E: WatchEngine>(
    path: &Path,
    context: &WatchContext<'_, E>,
) -> Result<(), String> {
    let auto_start = context.auto_start.load(Ordering::Relaxed);
    let data = read_torrent_file(path)?;

    let torrent =
        TorrentSummary::from_bytes(&data).map_err(|e| format!("Failed to parse torrent: {e}"))?;

    let info_hash = torrent.info_hash;

    // Claimed at once: the same file seen twice (scan and event, two reloads) makes one instance
    let claimed = context.loaded_hashes.write().await.insert(info_hash);
    if !claimed {
        if context.engine.find_instance_by_info_hash(&info_hash).await.is_some() {
            if let Err(e) = context
                .engine
                .update_instance_source_by_info_hash(&info_hash, InstanceSource::WatchFolder)
                .await
            {
                tracing::warn!("Failed to update instance source: {}", e);
            }
        }

        context.engine.learn_private(&info_hash, torrent.private).await;

        let canonical_path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if let Ok(relative) = relative_watch_path(context.watch_dir, &canonical_path) {
            let known = context.path_to_hash.write().await.insert(relative, info_hash);
            // The file of this instance was only written again, such as with other trackers
            if known == Some(info_hash) {
                return Ok(());
            }
            // Or moved within the folder: its old place is forgotten once settled
            let mapping = context.path_to_hash.read().await;
            let copies = mapping.iter().filter(|(path, hash)| {
                **hash == info_hash && context.watch_dir.join(path).is_file()
            });
            if copies.count() <= 1 {
                return Ok(());
            }
        }

        tracing::warn!(
            "Skipping duplicate torrent '{}' (info_hash: {})",
            torrent.name,
            hex::encode(info_hash)
        );
        return Ok(());
    }

    let new_id = context.engine.next_instance_id();
    let config = context
        .engine
        .default_config()
        .await
        .unwrap_or_else(|| rustatio_core::FakerConfig::default().with_default_client());
    let instance = NewInstance { id: new_id.clone(), info: torrent.to_info(), config, auto_start };

    // The file is tracked before the instance exists: a rule (daemon, stop condition) may delete
    // the instance and its file as soon as it is created, and must find the file
    let canonical_path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let relative = relative_watch_path(context.watch_dir, &canonical_path);
    if let Ok(relative) = &relative {
        context.path_to_hash.write().await.insert(relative.clone(), info_hash);
    }

    if let Err(error) = context.engine.create_instance(instance).await {
        if let Ok(relative) = &relative {
            context.path_to_hash.write().await.remove(relative);
        }
        context.loaded_hashes.write().await.remove(&info_hash);
        return Err(error);
    }
    relative?;

    tracing::info!("Loaded torrent '{}' from watch folder as instance", torrent.name);

    if auto_start {
        if let Err(e) = context.engine.start_instance(&new_id).await {
            tracing::warn!("Failed to auto-start instance {}: {}", new_id, e);
        }
    }

    Ok(())
}

pub struct WatchRunner<E: WatchEngine> {
    watch_dir: PathBuf,
    auto_start: Arc<AtomicBool>,
    max_depth: Arc<AtomicU32>,
    engine: Arc<E>,
    loaded_hashes: Arc<RwLock<HashSet<[u8; 20]>>>,
    path_to_hash: Arc<RwLock<HashMap<PathBuf, [u8; 20]>>>,
    shutdown_rx: mpsc::Receiver<()>,
    indexed: Arc<signal::Sender<bool>>,
}

/// A file is read when nothing was written to it for this long: one copy sends several events,
/// and files dropped together wait together instead of one after the other.
const SETTLE_DELAY: std::time::Duration = std::time::Duration::from_millis(500);

impl<E: WatchEngine> WatchRunner<E> {
    /// Loads the files of `pending` that are complete.
    async fn load_settled(&self, pending: &mut HashMap<PathBuf, Instant>) {
        let now = Instant::now();
        let mut ready: Vec<PathBuf> =
            pending.iter().filter(|(_, due)| **due <= now).map(|(path, _)| path.clone()).collect();
        ready.sort();

        let context = WatchContext {
            auto_start: &self.auto_start,
            engine: &self.engine,
            loaded_hashes: &self.loaded_hashes,
            path_to_hash: &self.path_to_hash,
            watch_dir: &self.watch_dir,
        };
        // A file moved within the folder is found at its new place before its old place is
        // forgotten: its instance stays
        let (present, gone): (Vec<PathBuf>, Vec<PathBuf>) =
            ready.into_iter().partition(|path| path.exists());
        for path in present {
            pending.remove(&path);
            if path.is_dir() {
                self.load_folder(&path, pending, &context).await;
                continue;
            }
            if let Err(e) = process_torrent_file(&path, &context).await {
                tracing::warn!("Failed to process {:?}: {}", path, e);
            }
        }
        // A folder still to be read may be where these files went
        let arriving = pending.keys().any(|path| path.is_dir());
        for path in gone {
            if arriving {
                pending.insert(path, now + SETTLE_DELAY);
                continue;
            }
            pending.remove(&path);
            self.forget_moved_out(&path).await;
        }
    }

    /// A folder that arrived with its files: the ones written before it was watched sent no event.
    /// Those still being written did since, they are loaded once settled.
    async fn load_folder(
        &self,
        folder: &Path,
        pending: &HashMap<PathBuf, Instant>,
        context: &WatchContext<'_, E>,
    ) {
        let max_depth = self.max_depth.load(Ordering::Relaxed);
        let mut files = match scan_torrent_paths(folder, 0) {
            Ok(files) => files,
            Err(e) => {
                tracing::warn!("Failed to scan {:?}: {}", folder, e);
                return;
            }
        };
        files.sort();
        for path in files {
            if pending.contains_key(&path)
                || !crate::paths::is_within_depth(&self.watch_dir, &path, max_depth, false)
            {
                continue;
            }
            if let Err(e) = process_torrent_file(&path, context).await {
                tracing::warn!("Failed to process {:?}: {}", path, e);
            }
        }
    }

    /// The files known below a folder that is no longer there.
    async fn files_below(&self, folder: &Path) -> Vec<PathBuf> {
        let Ok(relative) = relative_watch_path(&self.watch_dir, folder) else {
            return Vec::new();
        };
        let mapping = self.path_to_hash.read().await;
        mapping
            .keys()
            .filter(|path| path.starts_with(&relative) && **path != relative)
            .map(|path| self.watch_dir.join(path))
            .collect()
    }

    /// A file that left the folder through a rename (moved elsewhere) is handled like a deleted
    /// one: its instance is removed, unless another file of the folder holds the same torrent.
    async fn forget_moved_out(&self, path: &Path) {
        let Ok(relative) = relative_watch_path(&self.watch_dir, path) else {
            return;
        };
        let info_hash = {
            let mut mapping = self.path_to_hash.write().await;
            let Some(info_hash) = mapping.remove(&relative) else {
                return;
            };
            if mapping.values().any(|hash| *hash == info_hash) {
                return;
            }
            info_hash
        };
        tracing::info!("Torrent file moved out of the watch folder: {:?}", relative);
        let detach = HashDetachCtx {
            engine: &self.engine,
            loaded_hashes: &self.loaded_hashes,
            path_to_hash: &self.path_to_hash,
        };
        detach.detach(None, &info_hash, true).await;
    }

    /// Loads the files already in the folder. Returns false when the service was stopped
    /// meanwhile: the files left are then for the service that replaces it.
    async fn scan_existing(&mut self) -> bool {
        let max_depth = self.max_depth.load(Ordering::Relaxed);
        let entries = match scan_torrent_paths(&self.watch_dir, max_depth) {
            Ok(entries) => entries,
            Err(e) => {
                tracing::warn!("Failed to scan watch directory: {}", e);
                return true;
            }
        };

        for path in entries {
            if self.shutdown_rx.try_recv().is_ok() {
                return false;
            }
            let context = WatchContext {
                auto_start: &self.auto_start,
                engine: &self.engine,
                loaded_hashes: &self.loaded_hashes,
                path_to_hash: &self.path_to_hash,
                watch_dir: &self.watch_dir,
            };
            if let Err(e) = process_torrent_file(&path, &context).await {
                tracing::warn!("Failed to process {:?}: {}", path, e);
            }
        }
        tracing::info!(
            "Watch folder scanned: {} torrent(s) loaded",
            self.loaded_hashes.read().await.len()
        );
        true
    }

    async fn run(mut self) -> Result<(), String> {
        let (tx, mut rx) = mpsc::channel(100);

        // The watcher starts before the scan: a file dropped meanwhile is not missed (one seen
        // twice is loaded once)
        let watcher = RecommendedWatcher::new(
            move |res: Result<Event, notify::Error>| {
                if let Ok(event) = res {
                    let _ = tx.blocking_send(event);
                }
            },
            Config::default(),
        )
        .map_err(|e| format!("Failed to create watcher: {e}"))
        .and_then(|mut watcher| {
            watcher
                .watch(&self.watch_dir, RecursiveMode::Recursive)
                .map(|()| watcher)
                .map_err(|e| format!("Failed to watch directory: {e}"))
        });

        // Loaded even when the folder cannot be watched, as before
        let running = self.scan_existing().await;
        self.indexed.send_replace(true);
        if !running {
            return Ok(());
        }
        let _watcher = watcher?;

        // Files to load, with the time from which they are considered complete
        let mut pending: HashMap<PathBuf, Instant> = HashMap::new();

        loop {
            let next = pending.values().min().copied();
            tokio::select! {
                _ = self.shutdown_rx.recv() => {
                    break;
                }
                () = async { tokio::time::sleep_until(next.unwrap_or_else(Instant::now)).await },
                    if next.is_some() =>
                {
                    self.load_settled(&mut pending).await;
                }
                Some(event) = rx.recv() => {
                    if matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)) {
                        let arrived = matches!(
                            event.kind,
                            EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_))
                        );
                        for path in event.paths {
                            // A folder copied or moved here, or moved away with its files
                            if arrived && path != self.watch_dir {
                                if path.is_dir() {
                                    pending.insert(path, Instant::now() + SETTLE_DELAY);
                                    continue;
                                }
                                if !path.exists() {
                                    for file in self.files_below(&path).await {
                                        // After the new place, when its event comes a little later
                                        pending.insert(file, Instant::now() + 2 * SETTLE_DELAY);
                                    }
                                }
                            }
                            let max_depth = self.max_depth.load(Ordering::Relaxed);
                            // A file renamed away no longer exists: it is forgotten when settled
                            let torrent = is_torrent_file(&path)
                                || (!path.exists() && has_torrent_extension(&path));
                            if torrent
                                && crate::paths::is_within_depth(&self.watch_dir, &path, max_depth, false)
                            {
                                pending.insert(path, Instant::now() + SETTLE_DELAY);
                            }
                        }
                    } else if matches!(event.kind, EventKind::Remove(_)) {
                        let detach = HashDetachCtx {
                            engine: &self.engine,
                            loaded_hashes: &self.loaded_hashes,
                            path_to_hash: &self.path_to_hash,
                        };

                        for path in event.paths {
                            pending.remove(&path);
                            let (info_hash, matched_path) = {
                                let mapping = self.path_to_hash.read().await;
                                let relative = relative_watch_path(&self.watch_dir, &path).ok();

                                relative.map_or((None, None), |relative| {
                                    mapping.get(&relative).map_or((None, None), |&hash| {
                                        (Some(hash), Some(relative.clone()))
                                    })
                                })
                            };

                            if let Some(hash) = info_hash {
                                detach.detach(matched_path.as_ref(), &hash, true).await;
                            }
                        }
                    }
                }
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests;
