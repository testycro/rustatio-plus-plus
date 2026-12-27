// Entry point of the API layer: picks the desktop (Tauri), server or WASM
// implementation at run time. The parts live in ./api/.
import { isTauri, runtime } from './api/runtime.js';
import { serverApi } from './api/serverApi.js';
import { tauriApi } from './api/tauriApi.js';
import { wasmApi } from './api/wasmApi.js';

export { getRunMode } from './api/runtime.js';
export {
  getAuthToken,
  setAuthToken,
  clearAuthToken,
  checkAuthStatus,
  verifyAuthToken,
} from './api/auth.js';
export { initRunMode, initWasm, getProxyUrl, setProxyUrl } from './api/init.js';
export { listenToLogs, listenToInstanceEvents, emitLog } from './api/events.js';

// Dynamic API getter that returns the appropriate implementation
// based on the detected runtime environment
function getApi() {
  if (isTauri) {
    return tauriApi;
  }
  if (runtime.isServerMode) {
    return serverApi;
  }
  return wasmApi;
}

// Export a proxy that always uses the correct API
export const api = new Proxy(
  {},
  {
    get(_, prop) {
      const currentApi = getApi();
      return currentApi[prop];
    },
  }
);
