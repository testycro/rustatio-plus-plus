// State of the API layer shared by its modules: how the UI runs (desktop, server or
// WASM build) and where the server is.
import { writable } from 'svelte/store';

// Check if running in Tauri
export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const runtime = {
  // Running in server mode (served by rustatio-server): detected by checking that
  // /api/auth/status answers with JSON. Also true when the desktop app controls a remote
  // server.
  isServerMode: false,
  runModeDetected: false,
  // Relative, so the UI also works under a reverse proxy sub-path
  serverBaseUrl: '.',
  // Saved server the desktop app is controlling, or null when it runs its own instances
  remoteServer: null,
  initialized: false,
  wasm: null,
};

// False while the desktop app has lost the live connection to its remote server
export const remoteConnected = writable(true);

/** The saved server the desktop app is controlling, or null. */
export function getRemoteServer() {
  return runtime.remoteServer;
}

// Export mode detection for UI. The desktop app controlling a remote server works like the
// web UI of that server: 'server'.
export function getRunMode() {
  if (runtime.isServerMode) return 'server';
  if (isTauri) return 'desktop';
  return 'wasm';
}
