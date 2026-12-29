//! Deletion of several instances at once.

use super::AppState;
use rustatio_watch::InstanceSource;

impl AppState {
    /// Removes the instances: the watch folder forgets their torrents (a copy of the file is then
    /// loaded again, as after a single delete), the trackers are told in the background (the
    /// app no longer waits for each of them) and the state is saved at once. Returns the
    /// instances removed and those that were not found.
    pub async fn remove_instances(&self, ids: &[u32]) -> (Vec<u32>, Vec<u32>) {
        let removed: Vec<_> = {
            let mut fakers = self.fakers.write().await;
            ids.iter().map(|id| (*id, fakers.remove(id))).collect()
        };

        let mut succeeded = Vec::new();
        let mut missing = Vec::new();
        let mut watched = Vec::new();
        for (id, instance) in removed {
            let Some(instance) = instance else {
                missing.push(id);
                continue;
            };
            if matches!(instance.source, InstanceSource::WatchFolder) {
                watched.push(instance.summary.info_hash);
            }
            let label = instance.summary.name.clone();
            tokio::spawn(rustatio_core::logger::with_instance(
                &id.to_string(),
                label,
                async move {
                    let _ = instance.faker.stop().await;
                },
            ));
            succeeded.push(id);
        }

        if !watched.is_empty() {
            let watch = self.watch.read().await;
            if let Some(watch) = watch.as_ref() {
                for info_hash in &watched {
                    watch.remove_info_hash(info_hash).await;
                }
            }
        }
        if !succeeded.is_empty() {
            if let Err(e) = self.save_state().await {
                log::warn!("Failed to save the state after deleting instances: {e}");
            }
        }
        self.refresh_peer_listener_port().await;
        (succeeded, missing)
    }
}
