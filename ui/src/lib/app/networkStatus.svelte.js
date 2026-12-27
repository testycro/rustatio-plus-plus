import { t } from '$lib/i18n/index.js';
import { api } from '$lib/api.js';

export function getForwardedPort(status) {
  return status?.forwarded_port ?? status?.forwardedPort ?? null;
}

export function isNetworkConfigured(status) {
  return status?.configured !== false;
}

export function getVpnPortSyncEnabled(status) {
  return isNetworkConfigured(status) && (status?.vpn_port_sync_enabled ?? true);
}

// Network status (public IP, VPN, forwarded port) shown in the header, refreshed every 15 s
export function createNetworkStatus() {
  let networkStatusIntervalId = null;
  let networkStatus = $state(null);
  let networkStatusLoading = $state(false);
  let networkStatusError = $state(null);

  async function refreshNetworkStatus() {
    networkStatusLoading = true;
    networkStatusError = null;

    try {
      const result = await api.getNetworkStatus();
      if (result) {
        networkStatus = result;
        if (isNetworkConfigured(result) === false && !result.proxy_enabled) {
          stopNetworkStatusPolling();
        }
      } else {
        networkStatus = null;
        networkStatusError = 'unavailable';
      }
    } catch (error) {
      networkStatusError = error.message || t('Failed to fetch');
    } finally {
      networkStatusLoading = false;
    }
  }

  function startNetworkStatusPolling() {
    if (networkStatusIntervalId) return;
    networkStatusIntervalId = setInterval(refreshNetworkStatus, 15000);
    refreshNetworkStatus();
  }

  function stopNetworkStatusPolling() {
    if (!networkStatusIntervalId) return;
    clearInterval(networkStatusIntervalId);
    networkStatusIntervalId = null;
  }

  return {
    get networkStatus() {
      return networkStatus;
    },
    get networkStatusLoading() {
      return networkStatusLoading;
    },
    get networkStatusError() {
      return networkStatusError;
    },
    refreshNetworkStatus,
    startNetworkStatusPolling,
    stopNetworkStatusPolling,
  };
}
