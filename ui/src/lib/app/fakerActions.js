import { get } from 'svelte/store';
import { t } from '$lib/i18n/index.js';
import { api, getRunMode } from '$lib/api.js';
import {
  instances,
  activeInstance,
  activeInstanceId,
  instanceActions,
  buildNewInstanceDefaults,
  getStatsSeedSeconds,
  getStatsSeedingSeconds,
} from '$lib/core/instanceStore.js';
import { viewMode, gridActions } from '$lib/grid/gridStore.js';
import { getPausedStatus, getRunningStatus, getStatusFromStats } from '$lib/core/status.js';
import { sameId } from '$lib/core/utils.js';
import { buildFakerConfig, forgetProgress, sameTorrent } from '$lib/core/fakerConfig.js';
import { ratioOf } from '$lib/core/aggregate.js';
import { devLog } from '$lib/core/devLog.js';

// Check if running in Tauri
// Desktop app running its own instances, not controlling a remote server
function isLocalDesktop() {
  return getRunMode() === 'desktop';
}

// Actions of the standard view on the instance shown and on all instances: torrent selection,
// start, stop, pause, resume and manual update.
// polling: from createInstancePolling(); getClientVersions: () => versions by client;
// isServerMode: () => boolean; syncConfig: id => void, sends the settings shown to the backend;
// showErrorDialog: (title, message) => void.
export function createFakerActions({
  polling,
  getClientVersions,
  isServerMode,
  syncConfig,
  showErrorDialog,
}) {
  const {
    getInstance,
    clearInstanceIntervals,
    startLiveStatsForInstance,
    stopLiveStats,
    startPollingForInstance,
    isLiveStatsInstance,
  } = polling;

  // Select torrent file (called from TorrentSelector with File object)
  async function selectTorrent(file) {
    if (!get(activeInstance)) {
      alert(t('No active instance'));
      return;
    }

    // Another instance may be shown by the time the tracker answers
    const active = get(activeInstance);
    const id = active.id;

    if (!file) {
      // User cancelled - only update status if no torrent is loaded
      if (!active.torrent) {
        instanceActions.updateInstance(id, {
          statusMessage: t('Select a torrent file to begin'),
          statusType: 'warning',
        });
      } else {
        // Keep existing status (torrent still loaded)
        instanceActions.updateInstance(id, {
          statusMessage: t('Ready to start faking'),
          statusType: 'idle',
        });
      }
      return;
    }

    try {
      instanceActions.updateInstance(id, {
        statusMessage: t('Loading torrent...'),
        statusType: 'running',
      });

      // Register the torrent with the backend instance
      // This ensures the instance appears in grid view's listSummaries
      const torrent = await api.loadInstanceTorrent(id, file);
      devLog('log', 'Loaded torrent:', torrent);

      // For desktop (Tauri): save the full file path
      // For web: save the torrent name (we'll serialize the torrent object itself)
      const torrentPath = isLocalDesktop() ? file : file.name;

      // Update instance with torrent info
      const summary = await api.getInstanceSummary(id).catch(() => null);
      const loaded = summary || torrent;

      // The session that ran was ended by the backend, whatever the torrent
      clearInstanceIntervals(id);
      // Another torrent: the totals, times and progress of the previous one are not its own
      const fresh =
        active.torrent && !sameTorrent(active.torrent, loaded)
          ? forgetProgress(await buildNewInstanceDefaults().catch(() => ({})), active)
          : {};

      instanceActions.updateInstance(id, {
        ...fresh,
        isRunning: false,
        isPaused: false,
        torrent: loaded,
        torrentPath,
        statusMessage: t('Torrent loaded successfully'),
        statusType: 'success',
      });
      // Only this page has the settings chosen before the torrent, and those of the default preset
      syncConfig(id);

      setTimeout(() => {
        // Only update status if the instance is not running
        const instance = get(instances).find(i => sameId(i.id, id));
        if (instance && !instance.isRunning) {
          instanceActions.updateInstance(id, {
            statusMessage: t('Ready to start faking'),
            statusType: 'idle',
            statusIcon: null,
          });
        }
      }, 2000);
    } catch (error) {
      const message = t('Failed to load torrent: ') + error;
      instanceActions.updateInstance(id, {
        statusMessage: message,
        statusType: 'error',
      });
      showErrorDialog(t('Torrent Load Failed'), message);
    }
  }

  // Start faking
  async function startFaking() {
    if (!get(activeInstance)) {
      alert(t('No active instance'));
      return;
    }

    // Another instance may be shown by the time the tracker answers
    const active = get(activeInstance);
    const id = active.id;

    if (!active.torrent) {
      instanceActions.updateInstance(id, {
        statusMessage: t('Please select a torrent file first'),
        statusType: 'error',
      });
      alert(t('Please select a torrent file first'));
      return;
    }

    try {
      // Calculate downloaded from completion percentage and torrent size
      const torrentSize = active.torrent?.total_size || 0;
      const completed = Math.floor((parseFloat(active.completionPercent ?? 0) / 100) * torrentSize);

      // For display purposes (placeholder stats), use cumulative values if available
      // This ensures the UI shows the correct totals immediately while starting
      const hasCumulativeStats = active.cumulativeUploaded > 0 || active.cumulativeDownloaded > 0;
      const displayUploaded = hasCumulativeStats
        ? parseInt(active.cumulativeUploaded ?? 0) * 1024 * 1024
        : parseInt(active.initialUploaded ?? 0) * 1024 * 1024;
      const displayDownloaded = hasCumulativeStats
        ? parseInt(active.cumulativeDownloaded ?? 0) * 1024 * 1024
        : 0;

      // Preserve cumulative stats display while starting
      // Create initial stats object to show cumulative values immediately
      const calculatedLeft = torrentSize - completed;

      // Ratio progress is based on session ratio (starts at 0), not cumulative ratio
      // So initial ratio progress should always be 0 when starting a new session

      const placeholderStats = hasCumulativeStats
        ? {
            // Cumulative (from previous sessions)
            uploaded: displayUploaded,
            downloaded: displayDownloaded,
            ratio: ratioOf(displayUploaded, completed),

            // Torrent state
            left: calculatedLeft,
            seeders: 0,
            leechers: 0,
            state: 'Starting',

            // Session (starts fresh)
            session_uploaded: 0,
            session_downloaded: 0,
            session_ratio: 0.0,
            session_time: { secs: 0, nanos: 0 },
            elapsed_time: active.stats?.elapsed_time ?? { secs: 0, nanos: 0 },
            seeding_time: active.stats?.seeding_time ?? { secs: 0, nanos: 0 },

            // Rates
            current_upload_rate: 0,
            current_download_rate: 0,
            average_upload_rate: 0,
            average_download_rate: 0,

            // Progress (given by the backend)
            upload_progress: 0,
            download_progress: 0,
            ratio_progress: 0,
            seed_time_progress: 0,

            // ETA
            eta_ratio: null,
            eta_uploaded: null,
            eta_seed_time: null,

            // History
            upload_rate_history: [],
            download_rate_history: [],
            ratio_history: [],
          }
        : null;

      instanceActions.updateInstance(id, {
        stats: placeholderStats,
        statusMessage: t('Starting ratio faker...'),
        statusType: 'running',
      });

      const fakerConfig = buildFakerConfig(active, getClientVersions(), {
        isServerMode: isServerMode(),
        // Browser-only build: the totals live in the page, the module forgets them on a reload
        keptTotals: getRunMode() === 'wasm',
      });

      await api.startFaker(id, active.torrent, fakerConfig);

      // Update instance status
      instanceActions.updateInstance(id, {
        isRunning: true,
        isPaused: false,
        statusMessage: t('Actively faking ratio...'),
        statusType: 'running',
        statusIcon: 'rocket',
      });

      // Start polling intervals for UI updates
      const intervalSeconds = active.updateIntervalSeconds ?? 5;
      startPollingForInstance(id, intervalSeconds);

      // Get initial stats
      const initialStats = await api.getStats(id);
      const initialUpdates = { stats: initialStats };
      // Sync backend's effective ratio to frontend on start
      if (initialStats.effective_stop_at_ratio != null) {
        initialUpdates.effectiveStopAtRatio = initialStats.effective_stop_at_ratio;
      }
      instanceActions.updateInstance(id, initialUpdates);
    } catch (error) {
      instanceActions.updateInstance(id, {
        statusMessage: t('Failed to start: ') + error,
        statusType: 'error',
      });
      alert(t('Failed to start faker: ') + error);
    }
  }

  // Stop faking
  async function stopFaking() {
    if (!get(activeInstance)) {
      alert(t('No active instance'));
      return;
    }

    // Another instance may be shown by the time the tracker answers
    const active = get(activeInstance);
    const id = active.id;

    try {
      instanceActions.updateInstance(id, {
        statusMessage: t('Stopping faker...'),
        statusType: 'running',
      });

      // Get final stats from backend before stopping to save cumulative totals
      let finalStats = null;
      try {
        finalStats = await api.getStats(id);
      } catch (error) {
        console.warn('Failed to get final stats before stopping:', error);
        finalStats = getInstance(id)?.stats; // Fallback to current stats
      }

      await api.stopFaker(id);

      // Clear intervals
      clearInstanceIntervals(id);

      // Save cumulative stats for next session
      const updates = {
        isRunning: false,
        updateInterval: null,
        statusMessage: t('Stopped successfully - Stats available for review'),
        statusType: 'success',
        statusIcon: null,
      };

      // Update cumulative stats with final totals (convert bytes to MB)
      if (finalStats) {
        updates.cumulativeUploaded = Math.round(finalStats.uploaded / (1024 * 1024));
        updates.cumulativeDownloaded = Math.round(finalStats.downloaded / (1024 * 1024));
        updates.cumulativeUploadedBytes = finalStats.uploaded;
        updates.cumulativeDownloadedBytes = finalStats.downloaded;
        const finalSeedSecs = getStatsSeedSeconds(finalStats);
        if (finalSeedSecs !== null) {
          updates.cumulativeSeedTime = Math.max(
            finalSeedSecs,
            getInstance(id)?.cumulativeSeedTime || 0
          );
        }
        const finalSeedingSecs = getStatsSeedingSeconds(finalStats);
        if (finalSeedingSecs !== null) {
          updates.cumulativeSeedingTime = Math.max(
            finalSeedingSecs,
            getInstance(id)?.cumulativeSeedingTime || 0
          );
        }
      }

      // Update instance - keep stats visible for review
      instanceActions.updateInstance(id, updates);

      setTimeout(() => {
        // Only update status if the instance is not running
        const instance = get(instances).find(i => sameId(i.id, id));
        if (instance && !instance.isRunning) {
          instanceActions.updateInstance(id, {
            statusMessage: t('Ready to start a new session'),
            statusType: 'idle',
            statusIcon: null,
          });
        }
      }, 2000);
    } catch (error) {
      instanceActions.updateInstance(id, {
        statusMessage: t('Failed to stop: ') + error,
        statusType: 'error',
        statusIcon: null,
      });
      alert(t('Failed to stop faker: ') + error);
    }
  }

  // Pause faking
  async function pauseFaking() {
    if (!get(activeInstance)) {
      alert(t('No active instance'));
      return;
    }

    // Another instance may be shown by the time the tracker answers
    const active = get(activeInstance);
    const id = active.id;

    try {
      await api.pauseFaker(id);
      instanceActions.updateInstance(id, {
        isPaused: true,
        ...getPausedStatus(),
      });
    } catch (error) {
      devLog('error', 'Pause error:', error);
      instanceActions.updateInstance(id, {
        statusMessage: t('Failed to pause: ') + error,
        statusType: 'error',
      });
    }
  }

  async function resumeInstance(id) {
    await api.resumeFaker(id);
    const stats = await api.getStats(id);
    instanceActions.updateInstance(id, {
      isRunning: true,
      isPaused: false,
      stats,
      ...getStatusFromStats(stats),
    });
    if (
      getRunMode() === 'desktop' &&
      get(viewMode) === 'standard' &&
      sameId(get(activeInstanceId), id)
    ) {
      startLiveStatsForInstance(id);
    }
  }

  // Resume faking
  async function resumeFaking() {
    if (!get(activeInstance)) {
      alert(t('No active instance'));
      return;
    }

    const id = get(activeInstance).id;
    try {
      await resumeInstance(id);
    } catch (error) {
      devLog('error', 'Resume error:', error);
      instanceActions.updateInstance(id, {
        statusMessage: t('Failed to resume: ') + error,
        statusType: 'error',
      });
    }
  }

  // Browser-only build: after a reload of the page the module knows none of the instances, their
  // torrents and totals are in the page. Each one is started as from its own page.
  async function startAllInBrowser(list) {
    await Promise.all(
      list.map(async instance => {
        const { id } = instance;
        const config = buildFakerConfig(instance, getClientVersions(), { keptTotals: true });
        try {
          await api.startFaker(id, instance.torrent, config);
          instanceActions.updateInstance(id, {
            isRunning: true,
            isPaused: false,
            stats: await api.getStats(id),
            statusMessage: t('Actively faking ratio...'),
            statusType: 'running',
            statusIcon: 'rocket',
          });
          startPollingForInstance(id, instance.updateIntervalSeconds ?? 5);
        } catch (error) {
          instanceActions.updateInstance(id, {
            statusMessage: t('Failed to start: ') + error,
            statusType: 'error',
          });
        }
      })
    );
    if (get(viewMode) === 'grid') await gridActions.fetchSummaries();
  }

  // Start all instances with torrents loaded (bulk)
  async function startAllInstances() {
    const currentInstances = get(instances);
    const instancesToStart = currentInstances.filter(inst => inst.torrent && !inst.isRunning);

    if (instancesToStart.length === 0) return;

    if (getRunMode() === 'wasm') {
      await startAllInBrowser(instancesToStart);
      return;
    }

    // Build per-instance configs and sync to backend
    const configEntries = instancesToStart.map(instance => ({
      id: instance.id,
      config: buildFakerConfig(instance, getClientVersions(), { isServerMode: isServerMode() }),
    }));

    try {
      await api.bulkUpdateConfigs(configEntries);
    } catch (error) {
      console.error('Failed to sync configs before bulk start:', error);
      return;
    }

    // Start all instances via single bulk command
    const ids = instancesToStart.map(inst => inst.id);
    try {
      await gridActions.startMany(ids);
    } catch (error) {
      console.error('Failed to bulk start instances:', error);
      return;
    }

    // startMany() updated the UI state: start polling for each
    for (const instance of instancesToStart) {
      const intervalSeconds = instance.updateIntervalSeconds ?? 5;
      startPollingForInstance(instance.id, intervalSeconds);
    }
  }

  // Stop all running instances (bulk)
  async function stopAllInstances() {
    const currentInstances = get(instances);
    const instancesToStop = currentInstances.filter(inst => inst.isRunning);

    if (instancesToStop.length === 0) return;

    const ids = instancesToStop.map(inst => inst.id);
    try {
      await gridActions.stopMany(ids);
    } catch (error) {
      console.error('Failed to bulk stop instances:', error);
      return;
    }

    // Update UI state and stop polling for each
    for (const instance of instancesToStop) {
      if (instance.updateInterval) clearInterval(instance.updateInterval);
      if (isLiveStatsInstance(instance.id)) {
        stopLiveStats();
      }
    }
    instanceActions.updateInstances(ids, {
      isRunning: false,
      updateInterval: null,
      statusMessage: t('Stopped successfully'),
      statusType: 'success',
      statusIcon: null,
    });
  }

  function logFailedActions(action, result) {
    for (const { id, error } of result?.failed ?? []) {
      console.error(`Failed to ${action} instance ${id}:`, error);
    }
  }

  // Pause all running instances (bulk)
  async function pauseAllInstances() {
    const ids = get(instances)
      .filter(inst => inst.isRunning && !inst.isPaused)
      .map(inst => inst.id);
    if (ids.length === 0) return;

    try {
      logFailedActions('pause', await gridActions.pauseMany(ids));
    } catch (error) {
      console.error('Failed to bulk pause instances:', error);
    }
  }

  // Resume all paused instances (bulk)
  async function resumeAllInstances() {
    const ids = get(instances)
      .filter(inst => inst.isRunning && inst.isPaused)
      .map(inst => inst.id);
    if (ids.length === 0) return;

    try {
      logFailedActions('resume', await gridActions.resumeMany(ids));
    } catch (error) {
      console.error('Failed to bulk resume instances:', error);
      return;
    }
    const activeId = get(activeInstanceId);
    if (
      getRunMode() === 'desktop' &&
      get(viewMode) === 'standard' &&
      ids.some(id => sameId(id, activeId))
    ) {
      startLiveStatsForInstance(activeId);
    }
  }

  // Manual update
  async function manualUpdate() {
    if (!get(activeInstance) || !get(activeInstance).isRunning) {
      return;
    }

    // Another instance may be shown by the time the tracker answers
    const active = get(activeInstance);
    const id = active.id;

    try {
      const isPausedBeforeUpdate = active.isPaused;

      instanceActions.updateInstance(id, {
        statusMessage: t('Manually updating stats...'),
        statusType: 'running',
      });

      await api.updateFaker(id);
      const stats = await api.getStats(id);

      // Restore the correct status message based on paused state or idling
      let statusMessage, statusType, statusIcon;
      if (isPausedBeforeUpdate) {
        ({ statusMessage, statusType, statusIcon } = getPausedStatus());
      } else {
        const statusFromStats = getStatusFromStats(stats);
        statusMessage = statusFromStats.statusMessage;
        statusType = statusFromStats.statusType;
        statusIcon = statusFromStats.statusIcon;
      }

      instanceActions.updateInstance(id, {
        stats,
        statusMessage,
        statusType,
        statusIcon,
      });
    } catch (error) {
      devLog('error', 'Manual update error:', error);
      instanceActions.updateInstance(id, {
        statusMessage: t('Update failed: ') + error,
        statusType: 'error',
      });

      setTimeout(() => {
        // Only update status if the instance is still running
        const instance = get(instances).find(i => sameId(i.id, id));
        if (instance && instance.isRunning) {
          let statusMessage, statusType, statusIcon;
          if (instance.isPaused) {
            ({ statusMessage, statusType, statusIcon } = getPausedStatus());
          } else if (instance.stats?.is_idling) {
            const statusFromStats = getStatusFromStats(instance.stats);
            statusMessage = statusFromStats.statusMessage;
            statusType = statusFromStats.statusType;
            statusIcon = statusFromStats.statusIcon;
          } else {
            ({ statusMessage, statusType, statusIcon } = getRunningStatus());
          }
          instanceActions.updateInstance(id, {
            statusMessage,
            statusType,
            statusIcon,
          });
        }
      }, 2000);
    }
  }

  return {
    selectTorrent,
    startFaking,
    stopFaking,
    pauseFaking,
    resumeFaking,
    startAllInstances,
    stopAllInstances,
    pauseAllInstances,
    resumeAllInstances,
    manualUpdate,
  };
}
