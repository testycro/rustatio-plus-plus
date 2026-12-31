import { coalesceSummaries } from '../core/summaryCoalescer.js';
import { createEventStream } from '../serverStream.js';
import { getAuthToken } from './auth.js';
import { createFetchEventSource } from '../fetchEventSource.js';
import { remoteFetch } from './remote.js';
import { isTauri, remoteConnected, runtime } from './runtime.js';

// Logs and instance events, from the Tauri backend, the server (SSE) or the WASM build

// Log event listener registry for web version
let logListeners = [];

// One shared SSE connection for server mode. Browsers only allow a handful of
// concurrent HTTP/1.1 connections per origin, so logs and instance events must
// share a stream instead of each opening their own.
let eventStream = null;

// EventSource cannot send an Authorization header. Rather than putting the API token in the
// URL (where proxies, history and devtools keep it), trade it for a single-use ticket first.
async function streamUrl() {
  const base = `${runtime.serverBaseUrl}/api/stream`;
  const token = getAuthToken();
  if (!token) return base;

  const response = await fetch(`${runtime.serverBaseUrl}/api/auth/stream-ticket`, {
    method: 'POST',
    headers: { Authorization: `Bearer ${token}` },
  });
  const data = await response.json().catch(() => ({}));
  if (!response.ok || !data.data?.ticket) {
    throw new Error(data.error || `Failed to get a stream ticket (HTTP ${response.status})`);
  }
  return `${base}?ticket=${encodeURIComponent(data.data.ticket)}`;
}

// The token of the remote server was changed or removed on the server: reloading shows the login
// page, which asks for the new one. At most once a minute, so that a server refusing the stream
// for another reason cannot make the app reload in a loop.
const STREAM_REJECTED_KEY = 'rustatio-stream-rejected-at';

function reloadForNewToken() {
  const last = Number(sessionStorage.getItem(STREAM_REJECTED_KEY) || 0);
  if (Date.now() - last < 60000) return false;
  sessionStorage.setItem(STREAM_REJECTED_KEY, String(Date.now()));
  window.location.reload();
  return true;
}

function getEventStream() {
  if (!eventStream && runtime.remoteServer) {
    // The desktop app reads the stream of its remote server through Rust, which can send the
    // token as a header: no ticket needed.
    const token = getAuthToken();
    const Source = createFetchEventSource(remoteFetch, {
      headers: token ? { Authorization: `Bearer ${token}` } : {},
      onStatus: connected => remoteConnected.set(connected),
      onRejected: reloadForNewToken,
    });
    eventStream = createEventStream(`${runtime.serverBaseUrl}/api/stream`, Source);
  }
  if (!eventStream) {
    eventStream = createEventStream(streamUrl);
  }

  return eventStream;
}

// Logging infrastructure
export async function listenToLogs(callback) {
  if (isTauri && !runtime.isServerMode) {
    // For Tauri, use event listener
    try {
      const { listen } = await import('@tauri-apps/api/event');
      await listen('log-event', event => {
        callback(event.payload);
      });
    } catch (error) {
      console.error('Failed to set up log listener:', error);
    }
  } else if (runtime.isServerMode) {
    // For server mode, use both:
    // 1. SSE for backend logs from rustatio-core
    // 2. logListeners for frontend-generated logs
    logListeners.push(callback);

    const unsubscribe = getEventStream().subscribeLogs(callback);

    // Return cleanup function
    return () => {
      logListeners = logListeners.filter(listener => listener !== callback);
      unsubscribe();
    };
  } else {
    // For WASM, register callback to receive web console logs
    logListeners.push(callback);
  }
}

// Instance events subscription (for real-time sync)
// Server mode: SSE for watch folder events and pushed summaries
// Tauri mode (instances of this computer): listens for restored instances plus scheduler
// summaries/deletions. The desktop app controlling a remote server uses its SSE stream.
// Bursts of summaries are grouped (see coalesceSummaries).
export function listenToInstanceEvents(callback) {
  const live = coalesceSummaries(callback);
  const unsubscribe = subscribeInstanceEvents(live.push);
  return () => {
    unsubscribe();
    live.stop();
  };
}

function subscribeInstanceEvents(callback) {
  if (isTauri && !runtime.isServerMode) {
    let disposed = false;
    const unlisteners = [];

    import('@tauri-apps/api/event')
      .then(({ listen }) => {
        if (disposed) return;

        const register = (name, handler) => {
          listen(name, event => {
            if (!disposed) handler(event);
          })
            .then(unlisten => {
              if (disposed) {
                unlisten();
              } else {
                unlisteners.push(unlisten);
              }
            })
            .catch(error => {
              console.error(`Failed to listen for ${name}:`, error);
            });
        };

        register('instance-restored', event => {
          callback({ type: 'created', id: event.payload });
        });
        register('instance-summaries', event => {
          callback({ type: 'summaries', instances: event.payload });
        });
        register('instance-configs', event => {
          callback({ type: 'updated', instances: event.payload });
        });
        register('instance-deleted', event => {
          callback({ type: 'deleted', id: event.payload });
        });
      })
      .catch(error => {
        console.error('Failed to set up Tauri instance event listener:', error);
      });

    return () => {
      disposed = true;
      for (const unlisten of unlisteners) unlisten();
      unlisteners.length = 0;
    };
  }

  if (!runtime.isServerMode) {
    return () => {};
  }

  return getEventStream().subscribeInstances(callback);
}

// Web-version logging wrapper (called when WASM logs to console)
export function emitLog(level, message) {
  if (!isTauri || runtime.isServerMode) {
    const logEvent = {
      timestamp: Date.now(),
      level,
      message,
    };

    // Notify all registered listeners
    logListeners.forEach(listener => listener(logEvent));
  }
}
