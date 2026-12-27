// Logs shown in the Logs panel: filtered by the configured level and added once per frame
export function createLogFeed() {
  let logs = $state([]);

  // RAF batching for log events — accumulate in plain array, flush once per frame
  let logBuffer = [];
  let logRafId = null;

  // Log level priority for filtering
  const LOG_LEVELS = { error: 0, warn: 1, info: 2, debug: 3, trace: 4 };

  function push(logEvent) {
    // Filter logs based on configured log level
    const configuredLevel = localStorage.getItem('rustatio-log-level') || 'info';
    const eventPriority = LOG_LEVELS[logEvent.level] ?? 2;
    const configuredPriority = LOG_LEVELS[configuredLevel] ?? 2;

    if (eventPriority > configuredPriority) {
      return;
    }

    logBuffer.push(logEvent);

    // Schedule a single RAF flush if not already pending
    if (logRafId === null) {
      logRafId = requestAnimationFrame(() => {
        logRafId = null;
        if (logBuffer.length === 0) return;

        const newLogs = logs.concat(logBuffer);
        logBuffer = [];
        logs = newLogs.length > 500 ? newLogs.slice(-500) : newLogs;
      });
    }
  }

  // Drops the pending flush (when the app is destroyed)
  function cancel() {
    if (logRafId !== null) {
      cancelAnimationFrame(logRafId);
    }
  }

  return {
    get logs() {
      return logs;
    },
    set logs(value) {
      logs = value;
    },
    push,
    cancel,
  };
}
