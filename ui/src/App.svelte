<script>
  import { t } from '$lib/i18n/index.js';
  import { onMount, onDestroy } from 'svelte';
  import { get } from 'svelte/store';
  import { FolderOpen } from '@lucide/svelte';
  import {
    initWasm,
    api,
    listenToLogs,
    listenToInstanceEvents,
    getRunMode,
    checkAuthStatus,
    verifyAuthToken,
    getAuthToken,
    getRemoteServer,
    remoteConnected,
  } from './lib/api.js';

  // Import instance stores
  import {
    instances,
    activeInstance,
    activeInstanceId,
    instanceActions,
    saveSession,
    computeEffectiveRatio,
  } from './lib/core/instanceStore.js';
  import { getBackendInstanceStateFlags, sameId } from './lib/core/utils.js';
  import { createVisibilityCheck, statsMode } from './lib/core/viewMode.js';

  // Import components
  import Header from './components/layout/Header.svelte';
  import Sidebar from './components/layout/Sidebar.svelte';
  import DetailHeader from './components/layout/DetailHeader.svelte';
  import TransferRail from './components/layout/TransferRail.svelte';
  import SettingsDialog from './components/layout/SettingsDialog.svelte';
  import ServersDialog from './components/layout/ServersDialog.svelte';
  import ServerUnavailable from './components/layout/ServerUnavailable.svelte';
  import TorrentSelector from './components/common/TorrentSelector.svelte';
  import ConfigurationForm from './components/config/ConfigurationForm.svelte';
  import StopConditions from './components/config/StopConditions.svelte';
  import ProgressBars from './components/stats/ProgressBars.svelte';
  import SessionStats from './components/stats/SessionStats.svelte';
  import TotalStats from './components/stats/TotalStats.svelte';
  import RateGraph from './components/stats/RateGraph.svelte';
  import Logs from './components/common/Logs.svelte';
  import ProxySettings from './components/common/ProxySettings.svelte';
  import UpdateNotices from './components/updates/UpdateNotices.svelte';
  import AuthPage from './components/common/AuthPage.svelte';
  import BaseModal from './components/common/BaseModal.svelte';
  import Button from './lib/components/ui/button.svelte';
  import ConfirmDialog from './components/common/ConfirmDialog.svelte';
  import ClientChangeNotice from './components/common/ClientChangeNotice.svelte';
  import { countClientChanges } from '$lib/clients/clientChange.js';
  import { getInstanceState } from '$lib/core/status.js';
  import GridView from './components/grid/GridView.svelte';
  import TrackerEditDialog from './components/grid/TrackerEditDialog.svelte';
  import InstanceEditDialog from './components/grid/InstanceEditDialog.svelte';
  import WatchView from './components/watch/WatchView.svelte';
  import DaemonView from './components/daemon/DaemonView.svelte';
  import StatsView from './components/stats/StatsView.svelte';
  import { createConfigSync } from './lib/core/configSync.js';
  import { buildFakerConfig, pickConfig } from './lib/core/fakerConfig.js';
  import { presetUpdates } from './lib/presets/customPreset.js';
  import {
    defaultClientDefinition,
    preferredVersion,
    setClientCatalog,
  } from './lib/clients/clientCatalog.js';

  // Import grid store
  import { viewMode, gridActions, gridInstances } from './lib/grid/gridStore.js';
  import { focusWatchQuery } from './lib/watch/watchViewState.js';
  import { createBatcher } from './lib/core/batcher.js';
  import { createSessionSaver } from './lib/core/sessionSaver.js';
  import { aggregateInstances, aggregateSummaries } from './lib/core/aggregate.js';

  // Import theme store
  import { initializeTheme, handleClickOutside } from './lib/themes/themeStore.svelte.js';

  // Parts of the app kept in modules
  import { devLog } from './lib/core/devLog.js';
  import { createZoomShortcuts } from './lib/core/zoomShortcuts.js';
  import {
    createNetworkStatus,
    getForwardedPort,
    getVpnPortSyncEnabled,
    isNetworkConfigured,
  } from './lib/app/networkStatus.svelte.js';
  import { createLogFeed } from './lib/app/logFeed.svelte.js';
  import { createInstancePolling } from './lib/app/instancePolling.js';
  import { createFakerActions } from './lib/app/fakerActions.js';

  // Check if running in Tauri (the desktop app, also when it controls a remote server)
  const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
  let isServerMode = $derived(getRunMode() === 'server');

  // Global transfer totals for the bottom rail (grid summaries in grid mode, stores elsewhere)
  let railTotals = $derived(
    $viewMode === 'grid' ? aggregateSummaries($gridInstances) : aggregateInstances($instances)
  );

  // Loading state to prevent UI flash during initialization
  let isInitialized = $state(false);

  // Authentication state
  let showAuthDialog = $state(false);
  let closePromptVisible = $state(false);
  let rememberCloseChoice = $state(false);
  let errorDialogOpen = $state(false);
  let errorDialogTitle = $state('Error');
  let errorDialogMessage = $state('');

  // Flag to prevent store subscriptions from firing during initialization
  let isInitializing = true;

  // Client information (populated from API during initialization)
  let clientInfos = $state([]);

  // Derived lookup objects for client data
  let clientVersions = $derived(Object.fromEntries(clientInfos.map(c => [c.id, c.versions])));
  let clientDefaultPorts = $derived(
    Object.fromEntries(clientInfos.map(c => [c.id, c.default_port]))
  );
  let clients = $derived(clientInfos.map(c => ({ id: c.id, name: c.name })));

  // Logs
  const logFeed = createLogFeed();
  let showLogs = $state(false);

  // Sidebar state
  let sidebarOpen = $state(false);
  let sidebarCollapsed = $state(false);

  // Settings dialog
  let showSettings = $state(false);

  // Servers of the desktop app, and the screen shown when its remote server does not answer
  let showServers = $state(false);
  let serverUnavailable = $state(false);
  let unsubRemoteConnected = null;

  // Store cleanup functions
  let unsubActiveInstance = null;
  let unsubSessionSave = null;
  let unsubViewMode = null;
  let unsubActiveInstanceId = null;
  let instanceEventsCleanup = null;
  let logsCleanup = null;
  let closeRequestedCleanup = null;
  let periodicSaveId = null;
  let windowVisible = $state(true);
  let checkVisibility = null;
  let desktopReconcileIntervalId = null;
  const network = createNetworkStatus();
  // Instances whose last settings were refused
  const configSyncErrors = new Set();
  const sessionSaver = createSessionSaver(() => {
    const insts = get(instances);
    const active = get(activeInstance);
    if (insts.length > 0 && active) saveSession(insts, active.id);
  });

  // Beforeunload handler reference for cleanup
  let beforeUnloadHandler = null;

  // Global error handler
  if (typeof window !== 'undefined') {
    window.addEventListener('error', event => {
      console.error('Global error caught:', event.error);
      console.error('Error message:', event.message);
      console.error('Error stack:', event.error?.stack);
    });

    window.addEventListener('unhandledrejection', event => {
      console.error('Unhandled promise rejection:', event.reason);
    });
  }

  // Reload the client list after clients were added, edited or deleted in the settings
  async function refreshClientInfos() {
    try {
      clientInfos = (await api.getClientInfos()) || [];
    } catch (error) {
      console.error('Failed to refresh client infos:', error);
    }
    await refreshClientCatalog();
    const inst = get(activeInstance);
    if (inst) fixClient(inst);
  }

  // Saved client definitions, used to resolve the client of presets (latest version, default
  // client when the one of the preset no longer exists)
  async function refreshClientCatalog() {
    try {
      setClientCatalog((await api.listClientDefinitions()) || []);
    } catch (error) {
      console.error('Failed to load client definitions:', error);
    }
  }

  function showErrorDialog(title, message) {
    errorDialogTitle = title;
    errorDialogMessage = message;
    errorDialogOpen = true;
  }

  const { handleZoomKeydown, handleZoomWheel } = createZoomShortcuts();

  // Load configuration on mount
  onMount(async () => {
    // The window must stay closable even when a remote server is unreachable
    if (isTauri) await listenForCloseRequests();

    try {
      // Initialize WASM/detect server mode
      await initWasm();

      // Check if authentication is required (server mode only). Fails only when the remote
      // server of the desktop app does not answer.
      const status = await checkAuthStatus().catch(error => {
        console.error('Remote server is unreachable:', error);
      });
      if (!status) {
        showServerUnavailable();
        return;
      }
      const { authEnabled } = status;

      if (authEnabled) {
        // Check if we have a valid token stored
        const storedToken = getAuthToken();
        if (storedToken) {
          const { valid, rejected } = await verifyAuthToken();
          if (!valid && !rejected && getRemoteServer()) {
            showServerUnavailable();
            return;
          }
          if (!valid) {
            // Token is invalid, show auth dialog
            showAuthDialog = true;
            isInitialized = true;
            return; // Don't continue initialization until authenticated
          }
        } else {
          // No token stored, show auth dialog
          showAuthDialog = true;
          isInitialized = true;
          return; // Don't continue initialization until authenticated
        }
      } else {
        // Auth not enabled
      }

      // Continue with normal initialization
      await continueInitialization();
    } catch (error) {
      console.error('Failed to initialize app:', error);
      devLog('error', 'Failed to initialize:', error);
      if (getRemoteServer()) {
        showServerUnavailable();
        return;
      }
      // Still show UI even if there's an error
      isInitialized = true;
    }

    await finishInitialization();
  });

  function showServerUnavailable() {
    serverUnavailable = true;
    isInitialized = true;
  }

  async function listenForCloseRequests() {
    try {
      const { listen } = await import('@tauri-apps/api/event');
      closeRequestedCleanup = await listen('app-close-requested', () => {
        const behavior = localStorage.getItem('rustatio-close-behavior');
        if (behavior === 'tray') {
          handleCloseToTray();
        } else if (behavior === 'quit') {
          handleQuitFromPrompt();
        } else {
          closePromptVisible = true;
        }
      });
    } catch (error) {
      console.error('Failed to subscribe to close prompt events:', error);
    }
  }

  // The client shown is the one that announces: a version of the client, and the default client
  // when the one of the instance was deleted
  const unknownClients = new Set();
  function fixClient(inst) {
    const client = inst.selectedClient;
    const versions = clientVersions[client];
    if (client && !versions && clientInfos.length > 0 && !inst.isRunning) {
      if (!unknownClients.has(client)) {
        // Maybe added in another tab since the list was read
        unknownClients.add(client);
        refreshClientInfos();
        return;
      }
      const definition = defaultClientDefinition();
      if (!definition || !clientVersions[definition.id]) return;
      instanceActions.updateInstance(inst.id, {
        selectedClient: definition.id,
        selectedClientVersion: preferredVersion(definition.id, clientVersions[definition.id]),
      });
      return;
    }
    unknownClients.delete(client);
    if (versions && !versions.includes(inst.selectedClientVersion)) {
      instanceActions.updateInstance(inst.id, {
        selectedClientVersion: preferredVersion(client, versions),
      });
    }
  }

  // What follows the loading of the instances, also after a login: subscriptions and shortcuts
  async function finishInitialization() {
    initializeTheme();

    // Close dropdown when clicking outside
    document.addEventListener('click', handleClickOutside);

    // Interface zoom shortcuts
    window.addEventListener('keydown', handleZoomKeydown, true);
    window.addEventListener('wheel', handleZoomWheel, { passive: false, capture: true });

    // Set up reactive subscriptions using store.subscribe instead of $effect
    // This avoids the orphan effect error in Svelte 5
    unsubActiveInstance = activeInstance.subscribe(inst => {
      if (!inst || isInitializing) return;

      fixClient(inst);
    });

    // Config save is handled by saveSession below, so we don't need a separate subscription

    // Auto-save session when instances change, except while one is running: its stats change all
    // the time
    unsubSessionSave = instances.subscribe(insts => {
      if (isInitializing || insts.some(inst => inst.isRunning)) return;
      sessionSaver.schedule();
    });

    // Re-sync standard store when switching away from grid mode
    unsubViewMode = viewMode.subscribe(mode => {
      if (isInitializing) return;

      if (mode === 'grid') {
        // Entering grid mode: stop live stats (grid has its own polling)
        stopLiveStats();
        return;
      }

      if (mode === 'watch' || mode === 'daemon' || mode === 'stats') {
        // Nothing else updates and announces the torrents of the browser-only build, such as the
        // ones started from the grid
        if (getRunMode() === 'wasm') startMissingPolling();
        stopLiveStats();
        return;
      }

      // Leaving grid mode: reconcile instances and restart polling
      instanceActions.reconcileWithBackend().then(() => {
        startMissingPolling();
        // Start live stats for the active instance
        const currentActiveId = get(activeInstanceId);
        if (currentActiveId) {
          startLiveStatsForInstance(currentActiveId);
          refreshActiveSnapshot();
        }
      });
    });

    // Transfer live stats polling when the active instance changes
    unsubActiveInstanceId = activeInstanceId.subscribe(newActiveId => {
      if (isInitializing || !newActiveId) return;
      // Also while an instance is running: selecting one is rare
      sessionSaver.schedule();
      // Only manage live stats in standard view
      if (get(viewMode) !== 'standard') return;

      const instance = get(instances).find(i => sameId(i.id, newActiveId));
      if (instance && instance.isRunning && !instance.isPaused) {
        startLiveStatsForInstance(newActiveId);
      } else {
        stopLiveStats();
        refreshActiveSnapshot();
      }
    });

    // Set up beforeunload warning for WASM mode only
    // In WASM mode, refreshing the page stops all running torrents
    // Server mode persists state, so no warning needed there
    const runMode = getRunMode();
    if (runMode === 'wasm') {
      const flush = () => {
        const insts = get(instances);
        const active = get(activeInstance);
        if (insts.length > 0 && active) saveSession(insts, active.id);
      };

      periodicSaveId = setInterval(() => {
        if (get(instances).some(i => i.isRunning)) flush();
      }, 10_000);

      window.addEventListener('pagehide', flush);
      document.addEventListener('visibilitychange', () => {
        if (document.hidden) flush();
      });

      beforeUnloadHandler = event => {
        const currentInstances = get(instances);
        const hasRunning = currentInstances.some(inst => inst.isRunning);

        if (hasRunning) {
          // Standard way to show beforeunload dialog
          event.preventDefault();
          // Chrome requires returnValue to be set
          event.returnValue = '';
          return '';
        }
      };
      window.addEventListener('beforeunload', beforeUnloadHandler);
    }

    // Changes made while the connection to the remote server was lost were never pushed
    let wasConnected = true;
    unsubRemoteConnected = remoteConnected.subscribe(connected => {
      if (connected && !wasConnected) resyncAfterReconnect();
      wasConnected = connected;
    });

    // The window of the desktop app, also when it controls a remote server
    if (isTauri) {
      import('@tauri-apps/api/window')
        .then(({ getCurrentWindow }) => {
          checkVisibility = createVisibilityCheck(getCurrentWindow(), setWindowVisible);
          refreshVisibility();
        })
        .catch(error => console.error('Failed to access desktop window:', error));
      window.addEventListener('focus', refreshVisibility);
      window.addEventListener('blur', refreshVisibility);

      desktopReconcileIntervalId = setInterval(() => {
        // The tray can hide an already unfocused window without a blur event.
        if (get(viewMode) === 'standard') refreshVisibility();
        // A remote server pushes its changes instead
        if (runMode === 'desktop') instanceActions.reconcileWithBackend();
      }, 3000);
    }

    // Wait for stores to settle before allowing saves
    // This prevents initial subscription fires from triggering saves during app load
    await new Promise(resolve => setTimeout(resolve, 100));

    // Mark initialization as complete
    isInitializing = false;
    if (get(activeInstance)) fixClient(get(activeInstance));
  }

  function refreshVisibility() {
    checkVisibility?.().catch(error => console.warn('Failed to check window visibility:', error));
  }

  function setWindowVisible(visible) {
    windowVisible = visible;
    if (!visible) {
      stopLiveStats();
    } else if (get(viewMode) === 'standard') {
      startLiveStatsForInstance(get(activeInstanceId));
      refreshActiveSnapshot();
    }
  }

  // The instance shown is stopped or paused: the browser-only module may not know it any more
  function refreshActiveSnapshot() {
    if (getRunMode() === 'wasm' || get(viewMode) !== 'standard') return;
    const instance = getInstance(get(activeInstanceId));
    if (instance?.torrent && statsMode(instance) === 'snapshot') refreshSnapshot(instance);
  }

  // Summaries omit chart history and elapsed time. Paused and stopped sessions
  // won't get another live tick to fill those in after restore.
  async function refreshSnapshot(instance) {
    const stats = await api.getStats(instance.id).catch(error => {
      console.warn('Failed to refresh restored stats:', error);
    });
    if (!stats || !windowVisible || get(viewMode) !== 'standard') return;
    if (!sameId(get(activeInstanceId), instance.id)) return;
    const current = getInstance(instance.id);
    if (current?.stats !== instance.stats || current.manualStop) return;
    instanceActions.updateInstance(instance.id, { stats });
  }

  // Continue initialization after authentication (called after auth is verified)
  async function continueInitialization() {
    // Fetch client information from backend
    try {
      clientInfos = await api.getClientInfos();
    } catch (error) {
      console.error('Failed to load client infos:', error);
      // Fallback to empty - UI will be limited but won't crash
      clientInfos = [];
    }
    await refreshClientCatalog();

    // Load config from localStorage
    const storedShowLogs = localStorage.getItem('rustatio-show-logs');
    showLogs = storedShowLogs ? JSON.parse(storedShowLogs) : false;

    // Sync initial log level to backend (gates IPC emission on the Rust side)
    const initialLogLevel = localStorage.getItem('rustatio-log-level') || 'info';
    api.setLogLevel(initialLogLevel);

    // Set up log listener with RAF batching
    logsCleanup = await listenToLogs(logFeed.push);

    // Initialize instance store (will restore session from localStorage)
    // The grid is read at the same time as the instances: both are long with many torrents
    if (getRunMode() === 'server' && get(viewMode) === 'grid') gridActions.fetchSummaries();
    await instanceActions.initialize();
    network.startNetworkStatusPolling();
    window.addEventListener('rustatio:refresh-network-status', network.refreshNetworkStatus);
    window.addEventListener('rustatio:clients-changed', refreshClientInfos);
    // WASM has no backend scheduler, so the frontend drives tracker retries.
    // Desktop and server handle retries in their backend schedulers.
    if (getRunMode() === 'wasm') {
      startTrackerRetryPolling();
    }

    // Start polling for any instances that were restored in a running state (server mode)
    // This ensures UI updates after page refresh when instances are still running on server
    const restoredInstances = get(instances);
    for (const inst of restoredInstances) {
      if (inst.isRunning && !inst.isPaused) {
        devLog('log', `Starting polling for restored running instance ${inst.id}`);
        startPollingForInstance(inst.id, inst.updateIntervalSeconds ?? 5);
      }
    }

    // Set up instance events for real-time sync. Desktop receives scheduler
    // summaries directly; server receives SSE summaries. Watch-folder changes
    // without events are still caught by the desktop reconcile loop.
    const runMode = getRunMode();
    if (runMode === 'server' || runMode === 'desktop') {
      instanceEventsCleanup = listenToInstanceEvents(async event => {
        devLog('log', 'Received instance event:', event);

        if (event.type === 'created') {
          if (runMode !== 'server') return;

          createdInstances.add(event.id);
        } else if (event.type === 'reconnected') {
          // The connection to a remote server is followed by `remoteConnected`
          if (!getRemoteServer()) resyncAfterReconnect();
        } else if (event.type === 'updated') {
          // Settings changed by another client of the server, or by the daemon
          applyRemoteConfigs(event.instances);
        } else if (event.type === 'deleted') {
          // Remove instance from frontend store
          instanceActions.removeInstanceFromStore(event.id);
        } else if (event.type === 'summaries') {
          // Push update: merge all summaries, then run stop-condition handling
          // only for instances that actually changed.
          const changed = instanceActions.applySummaries(event.instances);
          for (const summary of changed) {
            const instance = getInstance(summary.id);
            if (!instance) continue;
            if (await handlePostStopDelete(instance.id, instance.stats)) continue;
            if (shouldAutoStop(instance.stats)) {
              await handleAutoStop(instance.id, instance.stats);
            }
          }
          if (changed.some(({ id }) => sameId(id, get(activeInstanceId)))) refreshActiveSnapshot();
        }
      });
    }

    // Wait a tick for stores to update before showing UI
    await new Promise(resolve => setTimeout(resolve, 0));

    // Mark as initialized to show UI
    isInitialized = true;
  }

  function startMissingPolling() {
    for (const inst of get(instances)) {
      if (inst.isRunning && !inst.updateInterval) {
        startPollingForInstance(inst.id, inst.updateIntervalSeconds ?? 5);
      }
    }
  }

  // Created, deleted or changed while the connection was lost: no event told it
  function resyncAfterReconnect() {
    instanceActions.reconcileWithBackend({ pruneMissingLoaded: true });
    api
      .listInstances()
      .then(list => {
        applyRemoteConfigs(list);
        // What was typed meanwhile, unless the torrent was started elsewhere
        const states = new Map(list.map(({ id, stats }) => [String(id), stats.state]));
        configSync.retry(
          id => states.has(id) && !getBackendInstanceStateFlags(states.get(id)).isRunning
        );
      })
      .catch(error => console.warn('Failed to refresh instance settings:', error));
    if (get(viewMode) === 'grid') gridActions.fetchSummaries();
  }

  // Created instances are fetched together: a bulk import sends one event per torrent, and each
  // fetch returns the whole list
  const createdInstances = createBatcher(async ids => {
    try {
      const serverInstances = await api.listInstances();
      const byId = new Map(serverInstances.map(inst => [String(inst.id), inst]));

      for (const id of ids) {
        const newInstance = byId.get(String(id));
        if (!newInstance) continue;

        const wasAdded = instanceActions.mergeServerInstance(newInstance);
        if (
          wasAdded &&
          (newInstance.stats.state === 'Running' || newInstance.stats.state === 'Starting')
        ) {
          // Start polling for the new running instance
          startPollingForInstance(id, newInstance.config.update_interval_seconds || 5);
        }
      }
    } catch (error) {
      console.error('Failed to fetch new instances:', error);
    }
  }, 200);

  // Handle successful authentication
  async function handleAuthenticated() {
    showAuthDialog = false;

    try {
      await continueInitialization();
    } catch (error) {
      console.error('Failed to initialize app:', error);
      if (getRemoteServer()) {
        showServerUnavailable();
        return;
      }
    }
    await finishInitialization();
  }

  // Config is saved via saveSession in instanceStore.js

  // Cleanup on unmount
  onDestroy(() => {
    // Clean up tracker announce interval for active instance
    if ($activeInstance) {
      if ($activeInstance.updateInterval) {
        clearInterval($activeInstance.updateInterval);
      }
    }

    // Clean up active live stats interval
    stopLiveStats();

    // Clean up store subscriptions
    if (unsubActiveInstance) {
      unsubActiveInstance();
    }
    if (unsubSessionSave) {
      unsubSessionSave();
    }
    sessionSaver.stop();
    if (unsubViewMode) {
      unsubViewMode();
    }
    if (unsubActiveInstanceId) {
      unsubActiveInstanceId();
    }
    if (unsubRemoteConnected) {
      unsubRemoteConnected();
    }

    // Clean up instance events subscription
    if (instanceEventsCleanup) {
      instanceEventsCleanup();
      instanceEventsCleanup = null;
    }

    // Clean up log subscription
    if (logsCleanup) {
      logsCleanup();
      logsCleanup = null;
    }

    if (closeRequestedCleanup) {
      closeRequestedCleanup();
      closeRequestedCleanup = null;
    }

    if (periodicSaveId) {
      clearInterval(periodicSaveId);
      periodicSaveId = null;
    }

    if (desktopReconcileIntervalId) {
      clearInterval(desktopReconcileIntervalId);
      desktopReconcileIntervalId = null;
    }

    // Clean up event listeners
    window.removeEventListener('focus', refreshVisibility);
    window.removeEventListener('blur', refreshVisibility);
    document.removeEventListener('click', handleClickOutside);
    window.removeEventListener('keydown', handleZoomKeydown, true);
    window.removeEventListener('wheel', handleZoomWheel, true);
    window.removeEventListener('rustatio:refresh-network-status', network.refreshNetworkStatus);
    window.removeEventListener('rustatio:clients-changed', refreshClientInfos);

    // Clean up beforeunload handler
    if (beforeUnloadHandler) {
      window.removeEventListener('beforeunload', beforeUnloadHandler);
    }

    createdInstances.stop();
    network.stopNetworkStatusPolling();
    stopTrackerRetryPolling();

    configSync.stop();

    // Clean up log RAF batching
    logFeed.cancel();
  });

  let trackerDialogOpen = $state(false);
  let editDialogOpen = $state(false);

  const polling = createInstancePolling({ isWindowVisible: () => windowVisible });
  const {
    getInstance,
    handleAutoStop,
    handlePostStopDelete,
    shouldAutoStop,
    startTrackerRetryPolling,
    stopTrackerRetryPolling,
    startLiveStatsForInstance,
    stopLiveStats,
    startPollingForInstance,
  } = polling;

  // Function to save the "remember my choice" application setting
  function saveCloseBehaviorSetting(behavior) {
    if (rememberCloseChoice) {
      localStorage.setItem('rustatio-close-behavior', behavior);
    }
  }

  const {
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
  } = createFakerActions({
    polling,
    getClientVersions: () => clientVersions,
    isServerMode: () => isServerMode,
    syncConfig: syncConfigToServer,
    showErrorDialog,
  });

  // Format bytes
  function formatBytes(bytes) {
    if (bytes === 0) return '0 B';
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + ' ' + sizes[i];
  }

  // Format duration
  function formatDuration(seconds) {
    const h = Math.floor(seconds / 3600);
    const m = Math.floor((seconds % 3600) / 60);
    const s = Math.floor(seconds % 60);
    return `${h}h ${m}m ${s}s`;
  }

  // Settings changed by another client of the server. An edit of ours it does not have yet wins.
  function applyRemoteConfigs(updates) {
    if (!Array.isArray(updates)) return;
    instanceActions.applyConfigs(
      updates.map(({ id, config }) => ({ id, config: configSync.withUnsaved(id, config) }))
    );
  }

  const configSync = createConfigSync({
    send: async (instanceId, settings) => {
      await api.updateInstanceConfig(instanceId, settings);
      devLog('log', `Synced config for instance ${instanceId} to server`);
    },
    onSaved: instanceId => {
      if (configSyncErrors.delete(instanceId)) {
        instanceActions.updateInstance(instanceId, {
          statusMessage: t('Ready to start faking'),
          statusType: 'idle',
        });
      }
    },
    onError: (instanceId, error) => {
      console.warn('Failed to sync config to server:', error);
      // The browser-only build keeps the settings in the page
      if (getRunMode() === 'wasm') return;
      // Refused: none of the settings typed since are saved
      configSyncErrors.add(instanceId);
      instanceActions.updateInstance(instanceId, {
        statusMessage: t('Update failed: ') + (error?.message ?? error),
        statusType: 'error',
      });
    },
  });

  // Sync instance config to server (debounced)
  // This ensures form changes persist across page refreshes in server mode
  // `updates`: the settings that changed; without them, all are sent
  function syncConfigToServer(instanceId, updates = null) {
    const instance = $instances.find(i => sameId(i.id, instanceId));
    if (!instance) return;

    // Only sync if instance has a torrent loaded (exists on backend) and is not running
    if (!instance.torrent || instance.isRunning) return;

    // Build FakerConfig from instance state
    const config = buildFakerConfig(instance, clientVersions, { isServerMode });
    // The browser-only module takes a whole config, the page is its only client
    const partial = updates && getRunMode() !== 'wasm';
    configSync.edited(instanceId, partial ? pickConfig(config, Object.keys(updates)) : config);
  }

  // Preset waiting for an agreement: it gives another client to a torrent its tracker knows
  let presetToConfirm = $state(null);

  // Preset applied from the settings, also to a running instance (like its edit dialog)
  async function applyPreset(preset) {
    const instance = get(activeInstance);
    if (!instance) return;

    const clientOf = item => ({ client: item.selectedClient, version: item.selectedClientVersion });
    const clientChanges = countClientChanges([
      {
        state: instance.torrent ? getInstanceState(instance) : 'stopped',
        from: clientOf(instance),
        to: clientOf({ ...instance, ...presetUpdates(instance, preset.settings) }),
      },
    ]);
    if (clientChanges.running + clientChanges.paused > 0) {
      presetToConfirm = { preset, instanceId: instance.id, clientChanges };
      return;
    }
    await applyPresetTo(instance.id, preset);
  }

  async function applyPresetTo(instanceId, preset) {
    const instance = get(instances).find(item => sameId(item.id, instanceId));
    if (!instance) return;

    const updates = presetUpdates(instance, preset.settings);
    if (!instance.torrent || !instance.isRunning) {
      instanceActions.updateInstance(instance.id, updates);
      syncConfigToServer(instance.id, updates);
      return;
    }

    const config = buildFakerConfig({ ...instance, ...updates }, clientVersions, { isServerMode });
    // The running torrent keeps its own progress
    delete config.completion_percent;
    try {
      const result = await api.bulkUpdateConfigs([{ id: instance.id, config }]);
      if (result?.failed?.length > 0) throw new Error(result.failed[0]?.error);
      instanceActions.updateInstance(instance.id, updates);
    } catch (error) {
      showErrorDialog(preset.name, t('Update failed: ') + (error?.message ?? error));
    }
  }

  async function handleCloseToTray() {
    closePromptVisible = false;
    saveCloseBehaviorSetting('tray');
    try {
      await api.closeToTray();
      refreshVisibility();
    } catch (error) {
      console.error('Failed to close to tray:', error);
    }
  }

  async function handleQuitFromPrompt() {
    closePromptVisible = false;
    saveCloseBehaviorSetting('quit');
    try {
      await api.quitApp();
    } catch (error) {
      console.error('Failed to quit app:', error);
    }
  }

  async function handleCancelClosePrompt() {
    closePromptVisible = false;
    rememberCloseChoice = false;
    try {
      await api.cancelClosePrompt();
    } catch (error) {
      console.error('Failed to cancel close prompt:', error);
    }
  }
</script>

{#if !isInitialized}
  <div class="flex flex-col items-center justify-center min-h-screen gap-6 bg-background">
    <div class="w-15 h-15 border-4 border-muted border-t-primary rounded-full animate-spin"></div>
    <p class="text-xl text-muted-foreground">{t('Loading Rustatio++...')}</p>
  </div>
{:else if serverUnavailable}
  <ServerUnavailable onOpenServers={() => (showServers = true)} />
{:else if showAuthDialog}
  <!-- Authentication Page (shown when auth is required but not authenticated) -->
  <AuthPage onAuthenticated={handleAuthenticated} onOpenServers={() => (showServers = true)} />
{:else}
  <div class="flex h-screen bg-background text-foreground">
    <!-- Sidebar -->
    <Sidebar
      bind:isOpen={sidebarOpen}
      bind:isCollapsed={sidebarCollapsed}
      onStartAll={startAllInstances}
      onStopAll={stopAllInstances}
      onPauseAll={pauseAllInstances}
      onResumeAll={resumeAllInstances}
      onOpenSettings={() => (showSettings = true)}
    />

    <!-- Main Content -->
    <div class="flex min-w-0 flex-1 flex-col overflow-hidden">
      <!-- Top bar -->
      <Header
        onToggleSidebar={() => (sidebarOpen = !sidebarOpen)}
        onOpenServers={() => (showServers = true)}
        onOpenSettings={() => (showSettings = true)}
      />

      <!-- View content -->
      {#if $viewMode === 'grid'}
        <div class="flex min-h-0 flex-1 flex-col overflow-hidden">
          <GridView />
        </div>
      {:else if $viewMode === 'watch'}
        <div class="min-h-0 flex-1 overflow-y-auto p-3">
          <WatchView />
        </div>
      {:else if $viewMode === 'daemon'}
        <div class="min-h-0 flex-1 overflow-y-auto p-3">
          <DaemonView />
        </div>
      {:else if $viewMode === 'stats'}
        <div class="min-h-0 flex-1 overflow-y-auto p-3">
          <StatsView />
        </div>
      {:else}
        <DetailHeader
          instance={$activeInstance}
          {startFaking}
          {stopFaking}
          {pauseFaking}
          {resumeFaking}
          {manualUpdate}
          editTrackers={() => (trackerDialogOpen = true)}
          editInstance={() => (editDialogOpen = true)}
        />
        <InstanceEditDialog bind:isOpen={editDialogOpen} instance={$activeInstance} />
        <TrackerEditDialog
          bind:isOpen={trackerDialogOpen}
          ids={$activeInstance ? [$activeInstance.id] : []}
        />
        <div class="min-h-0 flex-1 overflow-y-auto p-3">
          <div class="max-w-7xl mx-auto">
            <!-- CORS Proxy Settings -->
            <ProxySettings />

            {#if $activeInstance?.source === 'watch_folder'}
              <div class="mb-2 flex flex-wrap items-center gap-2">
                <span
                  class="inline-flex items-center gap-1 border border-primary/40 bg-primary/10 px-1.5 py-0.5 text-[0.625rem] text-primary"
                  title={t('This instance is managed by watch folder')}
                >
                  <FolderOpen size={11} />
                  {t('Watch folder instance')}
                </span>
                <button
                  class="inline-flex cursor-pointer items-center gap-1 border border-primary/40 bg-primary/10 px-1.5 py-0.5 text-[0.625rem] text-primary transition-colors hover:bg-primary/20"
                  onclick={() => {
                    const name =
                      $activeInstance?.torrent?.name || $activeInstance?.torrentPath || '';
                    focusWatchQuery(name);
                    viewMode.set('watch');
                  }}
                  title={t('Open this torrent in watch explorer')}
                >
                  <FolderOpen size={11} />
                  {t('Open in Watch')}
                </button>
              </div>
            {/if}
            <!-- Torrent Selection & Configuration -->
            <div class="mb-2 grid grid-cols-1 gap-2 md:grid-cols-2">
              <TorrentSelector
                torrent={$activeInstance?.torrent}
                extraTrackers={statsMode($activeInstance) === 'live'
                  ? $activeInstance.stats?.extra_trackers
                  : null}
                {selectTorrent}
                {formatBytes}
              />

              {#if $activeInstance}
                <ConfigurationForm
                  {clients}
                  {clientVersions}
                  selectedClient={$activeInstance.selectedClient}
                  selectedClientVersion={$activeInstance.selectedClientVersion}
                  port={$activeInstance.port}
                  currentForwardedPort={getForwardedPort(network.networkStatus)}
                  vpnPortSyncVisible={isServerMode}
                  networkStatusConfigured={isServerMode
                    ? isNetworkConfigured(network.networkStatus)
                    : true}
                  vpnPortSyncEnabled={isServerMode
                    ? getVpnPortSyncEnabled(network.networkStatus)
                    : false}
                  networkStatusError={network.networkStatusError}
                  vpnPortSync={$activeInstance.vpnPortSync}
                  uploadRate={$activeInstance.uploadRate}
                  downloadRate={$activeInstance.downloadRate}
                  completionPercent={$activeInstance.completionPercent}
                  initialUploaded={$activeInstance.initialUploaded}
                  updateIntervalSeconds={$activeInstance.updateIntervalSeconds}
                  scrapeInterval={$activeInstance.scrapeInterval}
                  randomizeRates={$activeInstance.randomizeRates}
                  randomRangePercent={$activeInstance.randomRangePercent}
                  progressiveRatesEnabled={$activeInstance.progressiveRatesEnabled}
                  targetUploadRate={$activeInstance.targetUploadRate}
                  targetDownloadRate={$activeInstance.targetDownloadRate}
                  progressiveDurationHours={$activeInstance.progressiveDurationHours}
                  isRunning={$activeInstance.isRunning || false}
                  onUpdate={updates => {
                    // Reset cumulative stats if user changes initial values
                    if (
                      updates.initialUploaded !== undefined ||
                      updates.completionPercent !== undefined
                    ) {
                      updates.cumulativeUploaded = 0;
                      updates.cumulativeDownloaded = 0;
                      updates.cumulativeUploadedBytes = 0;
                      updates.cumulativeDownloadedBytes = 0;
                    }
                    // Another client chosen here: its own port, unless the VPN gives it
                    const client = updates.selectedClient;
                    if (
                      client &&
                      client !== $activeInstance.selectedClient &&
                      clientDefaultPorts[client] &&
                      !$activeInstance.isRunning &&
                      !$activeInstance.vpnPortSync
                    ) {
                      updates.port = clientDefaultPorts[client];
                    }
                    instanceActions.updateInstance($activeInstance.id, updates);
                    // Sync config to server (debounced) so it persists across page refreshes
                    syncConfigToServer($activeInstance.id, updates);
                  }}
                />
              {/if}
            </div>

            <!-- Stop Conditions & Progress Bars -->
            {#if $activeInstance}
              {@const hasActiveStopCondition =
                $activeInstance.stopAtRatioEnabled ||
                $activeInstance.stopAtUploadedEnabled ||
                $activeInstance.stopAtDownloadedEnabled ||
                $activeInstance.stopAtSeedTimeEnabled}
              {@const isLeeching = ($activeInstance.completionPercent ?? 100) < 100}
              {@const showProgressBars =
                (hasActiveStopCondition || isLeeching) && $activeInstance?.stats}

              <div class="grid grid-cols-1 {showProgressBars ? 'md:grid-cols-2' : ''} gap-2 mb-2">
                <StopConditions
                  stopAtRatioEnabled={$activeInstance.stopAtRatioEnabled}
                  stopAtRatio={$activeInstance.stopAtRatio}
                  randomizeRatio={$activeInstance.randomizeRatio}
                  randomRatioRangePercent={$activeInstance.randomRatioRangePercent}
                  effectiveStopAtRatio={$activeInstance.effectiveStopAtRatio}
                  stopAtUploadedEnabled={$activeInstance.stopAtUploadedEnabled}
                  stopAtUploadedGB={$activeInstance.stopAtUploadedGB}
                  stopAtDownloadedEnabled={$activeInstance.stopAtDownloadedEnabled}
                  stopAtDownloadedGB={$activeInstance.stopAtDownloadedGB}
                  stopAtSeedTimeEnabled={$activeInstance.stopAtSeedTimeEnabled}
                  stopAtSeedTimeHours={$activeInstance.stopAtSeedTimeHours}
                  idleWhenNoLeechers={$activeInstance.idleWhenNoLeechers}
                  idleWhenNoSeeders={$activeInstance.idleWhenNoSeeders}
                  postStopAction={$activeInstance.postStopAction}
                  archiveOnDelete={$activeInstance.archiveOnDelete}
                  archiveDir={$activeInstance.archiveDir}
                  deleteTorrentFile={$activeInstance.deleteTorrentFile}
                  trackerErrorAction={$activeInstance.trackerErrorAction}
                  completionPercent={$activeInstance.completionPercent}
                  isRunning={$activeInstance.isRunning || false}
                  onUpdate={updates => {
                    // Recompute effective ratio preview when ratio-related settings change
                    // Only recompute on frontend if the instance is NOT running
                    // (when running, the backend's effective ratio is authoritative)
                    if (
                      !($activeInstance.isRunning || false) &&
                      ('stopAtRatio' in updates ||
                        'randomizeRatio' in updates ||
                        'randomRatioRangePercent' in updates ||
                        'stopAtRatioEnabled' in updates)
                    ) {
                      const inst = $activeInstance;
                      const merged = { ...inst, ...updates };
                      updates.effectiveStopAtRatio = merged.stopAtRatioEnabled
                        ? computeEffectiveRatio(
                            merged.stopAtRatio,
                            merged.randomizeRatio,
                            merged.randomRatioRangePercent
                          )
                        : null;
                    }
                    instanceActions.updateInstance($activeInstance.id, updates);
                    // Sync config to server (debounced) so it persists across page refreshes
                    syncConfigToServer($activeInstance.id, updates);
                  }}
                />

                {#if showProgressBars}
                  <ProgressBars
                    stats={$activeInstance.stats}
                    completionPercent={$activeInstance.completionPercent ?? 100}
                    torrentSize={$activeInstance.torrent?.total_size ?? 0}
                    stopAtRatioEnabled={$activeInstance.stopAtRatioEnabled}
                    stopAtRatio={$activeInstance.effectiveStopAtRatio ??
                      $activeInstance.stopAtRatio}
                    stopAtUploadedEnabled={$activeInstance.stopAtUploadedEnabled}
                    stopAtUploadedGB={$activeInstance.stopAtUploadedGB}
                    stopAtDownloadedEnabled={$activeInstance.stopAtDownloadedEnabled}
                    stopAtDownloadedGB={$activeInstance.stopAtDownloadedGB}
                    stopAtSeedTimeEnabled={$activeInstance.stopAtSeedTimeEnabled}
                    stopAtSeedTimeHours={$activeInstance.stopAtSeedTimeHours}
                    {formatBytes}
                    {formatDuration}
                  />
                {/if}
              </div>
            {/if}

            <!-- Stats -->
            {#if $activeInstance?.stats}
              <!-- Session & Total Stats -->
              <div class="mb-2 grid grid-cols-1 gap-2 md:grid-cols-2">
                <SessionStats stats={$activeInstance.stats} {formatBytes} {formatDuration} />
                <TotalStats stats={$activeInstance.stats} {formatBytes} {formatDuration} />
              </div>

              <!-- Performance & Peer Analytics (merged) -->
              <div class="mb-2">
                <RateGraph stats={$activeInstance.stats} {formatDuration} visible={windowVisible} />
              </div>
            {/if}

            <!-- Logs Section -->
            <Logs
              bind:logs={logFeed.logs}
              bind:showLogs
              onUpdate={async updates => {
                if (updates.showLogs !== undefined) {
                  showLogs = updates.showLogs;
                  localStorage.setItem('rustatio-show-logs', JSON.stringify(updates.showLogs));
                }
              }}
            />
          </div>
        </div>
      {/if}

      <TransferRail
        totals={railTotals}
        networkStatus={network.networkStatus}
        networkStatusLoading={network.networkStatusLoading}
        networkStatusError={network.networkStatusError}
        onRefreshNetworkStatus={network.refreshNetworkStatus}
      />
    </div>
  </div>
{/if}

<SettingsDialog bind:isOpen={showSettings} onApplyPreset={applyPreset} />

{#if isTauri}
  <ServersDialog bind:isOpen={showServers} />
{/if}

<BaseModal
  open={errorDialogOpen}
  onClose={() => {
    errorDialogOpen = false;
  }}
  titleId="app-error-dialog-title"
  maxWidthClass="max-w-md"
  panelClass="overflow-hidden"
>
  <div class="border-b border-border p-4">
    <h2 id="app-error-dialog-title" class="text-sm font-semibold text-foreground">
      {errorDialogTitle}
    </h2>
  </div>
  <div class="space-y-4 p-4">
    <p class="whitespace-pre-line text-xs leading-5 text-muted-foreground">
      {errorDialogMessage}
    </p>
    <div class="flex justify-end">
      <Button
        onclick={() => {
          errorDialogOpen = false;
        }}
        size="sm"
      >
        {#snippet children()}
          OK
        {/snippet}
      </Button>
    </div>
  </div>
</BaseModal>

<ConfirmDialog
  open={presetToConfirm !== null}
  title={presetToConfirm?.preset.name}
  confirmLabel={t('Apply')}
  kind="warning"
  titleId="preset-client-dialog-title"
  onCancel={() => (presetToConfirm = null)}
  onConfirm={() => {
    const { instanceId, preset } = presetToConfirm;
    presetToConfirm = null;
    applyPresetTo(instanceId, preset);
  }}
>
  <ClientChangeNotice {...presetToConfirm?.clientChanges} />
</ConfirmDialog>

<ConfirmDialog
  bind:open={closePromptVisible}
  title={t('Close Rustatio++?')}
  message={t('Do you want to quit Rustatio++ or close it to the tray?')}
  cancelLabel={t('Cancel')}
  secondaryLabel={t('Close to Tray')}
  confirmLabel={t('Quit')}
  kind="danger"
  titleId="app-close-prompt-title"
  showRememberChoice={true}
  bind:rememberChoiceChecked={rememberCloseChoice}
  onCancel={handleCancelClosePrompt}
  onSecondary={handleCloseToTray}
  onConfirm={handleQuitFromPrompt}
/>

<!-- Update alerts: the desktop app, the server and the client catalog -->
<UpdateNotices
  ready={isInitialized && !serverUnavailable && !showAuthDialog}
  serverMode={isInitialized && getRunMode() === 'server'}
  onClientsUpdated={refreshClientInfos}
/>
