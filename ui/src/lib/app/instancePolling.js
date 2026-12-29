import { get } from 'svelte/store';
import { t } from '$lib/i18n/index.js';
import { api, getRunMode } from '$lib/api.js';
import {
  instances,
  activeInstanceId,
  instanceActions,
  saveSession,
  getStatsSeedSeconds,
  getStatsSeedingSeconds,
} from '$lib/core/instanceStore.js';
import { getStatusFromStats } from '$lib/core/status.js';
import { sameId } from '$lib/core/utils.js';
import { statsMode } from '$lib/core/viewMode.js';
import { viewMode } from '$lib/grid/gridStore.js';
import { devLog } from '$lib/core/devLog.js';

// Polling of the running instances: tracker announces (WASM build only), live stats of the
// instance shown, stop conditions and tracker retries.
// isWindowVisible: () => boolean, false while the desktop window is hidden.
export function createInstancePolling({ isWindowVisible }) {
  let trackerRetryIntervalId = null;

  // =============================================================================
  // Polling Helper Functions
  // =============================================================================

  // Get instance by ID from the store
  function getInstance(instanceId) {
    return get(instances).find(i => sameId(i.id, instanceId));
  }

  // Clear all polling intervals for an instance
  function clearInstanceIntervals(instanceId) {
    const instance = getInstance(instanceId);
    if (instance) {
      if (instance.updateInterval) clearInterval(instance.updateInterval);
    }
    // Clear active live stats if this instance owns it
    if (sameId(activeLiveStatsInstanceId, instanceId)) {
      stopLiveStats();
    }
  }

  // Handle auto-stop when a stop condition is met
  async function handleAutoStop(instanceId, stats) {
    if (stats?.tracker_error) {
      clearInstanceIntervals(instanceId);
      instanceActions.updateInstance(instanceId, {
        isRunning: false,
        isPaused: false,
        updateInterval: null,
        stats,
        ...getStatusFromStats(stats),
      });
      return;
    }

    // Desktop and server schedulers already called stop() when the condition
    // was met. Only WASM still needs the frontend to stop its faker.
    if (getRunMode() === 'wasm') {
      try {
        await api.stopFaker(instanceId);
      } catch (error) {
        console.warn('Failed to stop faker on backend:', error);
      }
    }

    clearInstanceIntervals(instanceId);

    // Save cumulative stats (convert bytes to MB)
    const cumulativeUploaded = Math.round(stats.uploaded / (1024 * 1024));
    const cumulativeDownloaded = Math.round(stats.downloaded / (1024 * 1024));
    const seedSecs = getStatsSeedSeconds(stats);
    const currentSeed = get(instances).find(i => sameId(i.id, instanceId))?.cumulativeSeedTime || 0;
    const cumulativeSeedTime = seedSecs !== null ? Math.max(seedSecs, currentSeed) : currentSeed;
    const seedingSecs = getStatsSeedingSeconds(stats);
    const currentSeeding =
      get(instances).find(i => sameId(i.id, instanceId))?.cumulativeSeedingTime || 0;
    const cumulativeSeedingTime =
      seedingSecs !== null ? Math.max(seedingSecs, currentSeeding) : currentSeeding;

    instanceActions.updateInstance(instanceId, {
      isRunning: false,
      updateInterval: null,
      statusMessage: t('Stopped automatically - condition met'),
      statusType: 'success',
      statusIcon: null,
      cumulativeUploaded,
      cumulativeDownloaded,
      cumulativeUploadedBytes: stats.uploaded,
      cumulativeDownloadedBytes: stats.downloaded,
      cumulativeSeedTime,
      cumulativeSeedingTime,
    });

    if (getRunMode() === 'wasm') {
      await saveSession(get(instances), instanceId);
    }
  }

  // Handle post-stop delete action (delete_instance)
  // Backend stopped the faker; this removes the instance from the frontend store.
  async function handlePostStopDelete(instanceId, stats) {
    if (!stats.stop_condition_met || stats.post_stop_action !== 'delete_instance') {
      return false;
    }

    clearInstanceIntervals(instanceId);

    // The desktop and the server own deletion and emit instance-deleted; removing
    // here would race with that event and issue a redundant backend delete.
    if (getRunMode() !== 'wasm') {
      return true;
    }

    // Use removeInstance which creates a replacement empty instance when deleting the last one
    try {
      await instanceActions.removeInstance(instanceId, true);
    } catch (error) {
      console.warn('Post-stop delete cleanup error:', error);
    }
    return true;
  }

  // Handle polling error
  function handlePollingError(instanceId, error) {
    devLog('error', 'Polling error:', error);
    clearInstanceIntervals(instanceId);

    instanceActions.updateInstance(instanceId, {
      isRunning: false,
      updateInterval: null,
      statusMessage: t('Error: ') + error,
      statusType: 'error',
      statusIcon: null,
    });
  }

  // Check if stats indicate the faker should auto-stop
  function shouldAutoStop(stats) {
    return stats.state === 'Stopped';
  }

  function shouldRetryTracker(stats) {
    return stats?.state === 'Stopped' && stats?.tracker_error === 'Tracker unavailable';
  }

  async function refreshTrackerRetryStatuses() {
    const currentInstances = get(instances);
    const retryable = currentInstances.filter(inst => shouldRetryTracker(inst.stats));

    for (const instance of retryable) {
      try {
        const stats = await api.getStats(instance.id);
        instanceActions.updateInstance(instance.id, {
          isRunning: stats.state !== 'Stopped',
          isPaused: false,
          stats,
          ...getStatusFromStats(stats),
        });

        if (!shouldRetryTracker(stats)) {
          if (stats.state !== 'Stopped') {
            startPollingForInstance(instance.id, instance.updateIntervalSeconds ?? 5);
          }
          continue;
        }

        if (getRunMode() !== 'server' && stats.tracker_retry_at_ms != null) {
          if (stats.tracker_retry_at_ms <= Date.now()) {
            const nextStats = await api.recoverTrackerFaker(instance.id);
            instanceActions.updateInstance(instance.id, {
              isRunning: nextStats.state !== 'Stopped',
              isPaused: false,
              stats: nextStats,
              ...getStatusFromStats(nextStats),
            });

            if (nextStats.state !== 'Stopped') {
              startPollingForInstance(instance.id, instance.updateIntervalSeconds ?? 5);
            }
          }
        }
      } catch (error) {
        console.debug('Tracker retry refresh error:', error);
      }
    }
  }

  function startTrackerRetryPolling() {
    if (trackerRetryIntervalId) return;
    trackerRetryIntervalId = setInterval(() => {
      refreshTrackerRetryStatuses();
    }, 1000);
    refreshTrackerRetryStatuses();
  }

  function stopTrackerRetryPolling() {
    if (!trackerRetryIntervalId) return;
    clearInterval(trackerRetryIntervalId);
    trackerRetryIntervalId = null;
  }

  // =============================================================================
  // Polling Intervals
  // =============================================================================

  // Create tracker announce interval. Only WASM calls this; desktop and
  // server advance fakers in their backend schedulers.
  function createTrackerAnnounceInterval(instanceId, intervalMs) {
    return setInterval(async () => {
      const instance = getInstance(instanceId);

      if (!instance || !instance.isRunning) {
        devLog('log', 'Update skipped - not running');
        return;
      }

      if (instance.isPaused) {
        devLog('log', 'Update skipped - paused');
        return;
      }

      try {
        await api.updateFaker(instanceId);
        const stats = await api.getStats(instanceId);

        const updates = {
          stats,
          ...getStatusFromStats(stats),
        };

        if (stats.torrent_completion !== undefined) {
          updates.completionPercent = stats.torrent_completion;
        }

        // Sync backend's effective ratio to frontend
        if (stats.effective_stop_at_ratio != null) {
          updates.effectiveStopAtRatio = stats.effective_stop_at_ratio;
        }

        instanceActions.updateInstance(instanceId, updates);

        if (await handlePostStopDelete(instanceId, stats)) {
          return;
        }
        if (shouldAutoStop(stats)) {
          await handleAutoStop(instanceId, stats);
        }
      } catch (error) {
        handlePollingError(instanceId, error);
      }
    }, intervalMs);
  }

  // Create live stats interval (updates UI every second for the active instance)
  // Desktop and server read stats while their backend schedulers advance them.
  // WASM still advances stats locally because it has no backend scheduler.
  function createLiveStatsInterval(instanceId) {
    const mode = getRunMode();
    const isServer = mode === 'server';

    return setInterval(
      async () => {
        const instance = getInstance(instanceId);

        if (!instance || !instance.isRunning || instance.isPaused) {
          return;
        }

        try {
          const stats =
            mode === 'wasm'
              ? await api.updateStatsOnly(instanceId)
              : await api.getStats(instanceId);

          if (stats && instance.isRunning) {
            const updates = {
              stats,
              ...getStatusFromStats(stats),
            };

            if (stats.torrent_completion !== undefined) {
              updates.completionPercent = stats.torrent_completion;
            }

            // Sync backend's effective ratio to frontend
            if (stats.effective_stop_at_ratio != null) {
              updates.effectiveStopAtRatio = stats.effective_stop_at_ratio;
            }

            instanceActions.updateInstance(instanceId, updates);

            if (await handlePostStopDelete(instanceId, stats)) {
              return;
            }
            if (shouldAutoStop(stats)) {
              await handleAutoStop(instanceId, stats);
            }
          }
        } catch (error) {
          console.debug('Live stats fetch error:', error);
        }
      },
      isServer ? 5000 : 1000
    );
  }

  // =============================================================================
  // Main Polling Entry Point
  // =============================================================================

  // Track the current live stats interval (only one at a time — the active instance)
  let activeLiveStatsInstanceId = null;
  let activeLiveStatsIntervalId = null;

  // Start live stats polling for a specific instance (only call for the active/visible instance)
  function startLiveStatsForInstance(instanceId) {
    if (!isWindowVisible()) return;

    // Already polling this instance
    if (sameId(activeLiveStatsInstanceId, instanceId) && activeLiveStatsIntervalId) {
      return;
    }

    // Clear any existing live stats polling
    stopLiveStats();

    const instance = getInstance(instanceId);
    if (statsMode(instance) !== 'live') return;

    activeLiveStatsInstanceId = instanceId;
    activeLiveStatsIntervalId = createLiveStatsInterval(instanceId);
  }

  // Whether the live stats polling follows this instance
  function isLiveStatsInstance(instanceId) {
    return sameId(activeLiveStatsInstanceId, instanceId);
  }

  // Stop live stats polling (when switching instances or entering grid mode)
  function stopLiveStats() {
    if (activeLiveStatsIntervalId) {
      clearInterval(activeLiveStatsIntervalId);
      activeLiveStatsIntervalId = null;
    }
    activeLiveStatsInstanceId = null;
  }

  // Start tracker announce polling for an instance (created for ALL running instances)
  // Live stats polling is managed separately — only for the active instance
  function startPollingForInstance(instanceId, intervalSeconds = 5) {
    let updateIntervalId = null;

    // Desktop and server schedulers advance fakers in Rust. Only WASM still
    // needs a per-instance tracker interval from the frontend.
    if (getRunMode() === 'wasm') {
      const intervalMs = intervalSeconds * 1000;
      updateIntervalId = createTrackerAnnounceInterval(instanceId, intervalMs);

      // Store interval ID in instance for cleanup
      instanceActions.updateInstance(instanceId, {
        updateInterval: updateIntervalId,
      });
    }

    // Start live stats only if this is the currently active instance
    const currentActiveId = get(activeInstanceId);
    if (sameId(instanceId, currentActiveId) && get(viewMode) !== 'grid') {
      startLiveStatsForInstance(instanceId);
    }

    return { updateIntervalId };
  }

  return {
    getInstance,
    clearInstanceIntervals,
    handleAutoStop,
    handlePostStopDelete,
    handlePollingError,
    shouldAutoStop,
    shouldRetryTracker,
    refreshTrackerRetryStatuses,
    startTrackerRetryPolling,
    stopTrackerRetryPolling,
    createTrackerAnnounceInterval,
    createLiveStatsInterval,
    startLiveStatsForInstance,
    isLiveStatsInstance,
    stopLiveStats,
    startPollingForInstance,
  };
}
