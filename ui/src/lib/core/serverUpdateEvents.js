// Tells the update alert of the server that its mode changed (settings or first-launch
// question), so it applies at once.
const EVENT = 'rustatio-server-update-changed';

export function announceServerUpdateStatus(status) {
  window.dispatchEvent(new CustomEvent(EVENT, { detail: status }));
}

/** @returns {() => void} stops listening */
export function onServerUpdateStatus(handler) {
  const listener = event => handler(event.detail);
  window.addEventListener(EVENT, listener);
  return () => window.removeEventListener(EVENT, listener);
}
