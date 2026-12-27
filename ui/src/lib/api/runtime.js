// State of the API layer shared by its modules: how the UI runs (desktop, server or
// WASM build) and where the server is.

// Check if running in Tauri
export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const runtime = {
  // Running in server mode (served by rustatio-server): detected by checking that
  // /api/auth/status answers with JSON
  isServerMode: false,
  runModeDetected: false,
  // Relative, so the UI also works under a reverse proxy sub-path
  serverBaseUrl: '.',
  initialized: false,
  wasm: null,
};

// Export mode detection for UI
export function getRunMode() {
  if (isTauri) return 'desktop';
  if (runtime.isServerMode) return 'server';
  return 'wasm';
}
