// Entry point of the API layer: picks the desktop (Tauri), server or WASM
// implementation at run time. The parts live in ./api/.
import { isTauri, runtime } from './api/runtime.js';
import { serverApi } from './api/serverApi.js';
import { tauriApi } from './api/tauriApi.js';
import { wasmApi } from './api/wasmApi.js';

export { getRunMode, getRemoteServer, remoteConnected } from './api/runtime.js';
export { getServerVersion, request, testServer } from './api/remote.js';
export {
  getAuthToken,
  setAuthToken,
  clearAuthToken,
  checkAuthStatus,
  getCurrentServerVersion,
  verifyAuthToken,
} from './api/auth.js';
export { initRunMode, initWasm, getProxyUrl, setProxyUrl } from './api/init.js';
export { getServerUpdate, installServerUpdate, setServerUpdateMode } from './api/serverUpdates.js';
export { listenToLogs, listenToInstanceEvents, emitLog } from './api/events.js';

// Dynamic API getter that returns the appropriate implementation
// based on the detected runtime environment
function getApi() {
  // Also the desktop app controlling a remote server
  if (runtime.isServerMode) {
    return serverApi;
  }
  if (isTauri) {
    return tauriApi;
  }
  return wasmApi;
}

// The window belongs to this app, whichever backend it controls
const SHELL_METHODS = new Set(['closeToTray', 'quitApp', 'cancelClosePrompt']);

// Export a proxy that always uses the correct API
export const api = new Proxy(
  {},
  {
    get(_, prop) {
      const currentApi = isTauri && SHELL_METHODS.has(prop) ? tauriApi : getApi();
      return currentApi[prop];
    },
  }
);
