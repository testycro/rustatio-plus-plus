import {
  browserStorage,
  loadStoredClientDefinitions,
  saveStoredClientDefinitions,
} from '../clients/clientStorage.js';
import { getActiveServer } from '../core/servers.js';
import { emitLog } from './events.js';
import { isTauri, runtime } from './runtime.js';

// =============================================================================
// Server Detection
// =============================================================================

// Detect server mode by checking the public /api/auth/status endpoint
async function detectServerMode() {
  try {
    const response = await fetch(`${runtime.serverBaseUrl}/api/auth/status`, { method: 'GET' });
    if (response.ok) {
      // Verify it's actually JSON (not Vite's HTML fallback)
      const contentType = response.headers.get('content-type');
      if (contentType && contentType.includes('application/json')) {
        runtime.isServerMode = true;
        return true;
      }
    }
  } catch {
    // Server not available, will use WASM
  }
  return false;
}

// Resolve the run mode before the app mounts so every component sees the
// correct getRunMode() value from its first render. Returns true in server mode.
export async function initRunMode() {
  if (runtime.runModeDetected) return runtime.isServerMode;
  runtime.runModeDetected = true;

  if (isTauri) {
    // The desktop app controls a saved remote server, or runs its own instances
    runtime.remoteServer = getActiveServer();
    if (runtime.remoteServer) {
      runtime.serverBaseUrl = runtime.remoteServer.url;
      runtime.isServerMode = true;
    }
    return runtime.isServerMode;
  }

  await detectServerMode();
  return runtime.isServerMode;
}

// Only import WASM if not in Tauri
if (!isTauri) {
  try {
    const wasmModule = await import('$lib/wasm/rustatio_wasm.js');
    runtime.wasm = wasmModule;
  } catch {
    // WASM not available, will use server mode
  }
}

// Emulated clients added/edited in the browser build are kept in localStorage (there is no
// backend state file): put them back into the WASM registry once it is ready.
function restoreClientDefinitions() {
  const stored = loadStoredClientDefinitions(browserStorage());
  if (!stored) return;

  try {
    runtime.wasm.set_client_definitions(stored);
  } catch (error) {
    console.error('Failed to restore client definitions:', error);
  }
}

export function persistClientDefinitions() {
  saveStoredClientDefinitions(browserStorage(), runtime.wasm.get_client_definitions());
}

export async function initWasm() {
  if (isTauri) {
    // In Tauri, no WASM initialization needed. The saved remote server, if any, is chosen
    // before the app mounts; done here too in case it was not.
    if (!runtime.runModeDetected) await initRunMode();
    runtime.initialized = true;
    return;
  }

  // The run mode is normally detected before the app mounts; detect it here
  // as a fallback so a component can never see a stale 'wasm' mode.
  if (!runtime.runModeDetected) {
    await initRunMode();
  }

  if (runtime.isServerMode) {
    runtime.initialized = true;
    return;
  }

  // Fall back to WASM
  if (!runtime.initialized && runtime.wasm) {
    const { default: init } = runtime.wasm;
    await init();
    runtime.wasm.init();
    restoreClientDefinitions();

    // Set up log callback for WASM
    runtime.wasm.set_log_callback((level, message) => {
      emitLog(level, message);
    });

    runtime.initialized = true;
  }
}

// Proxy configuration helpers
export function getProxyUrl() {
  return localStorage.getItem('rustatio-proxy-url') || '';
}

export function setProxyUrl(url) {
  if (url && url.trim()) {
    localStorage.setItem('rustatio-proxy-url', url.trim());
  } else {
    localStorage.removeItem('rustatio-proxy-url');
  }
}
