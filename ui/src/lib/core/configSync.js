import { sameValue } from './fakerConfig.js';

/**
 * Sends the settings typed in the forms, `delayMs` after the last change, and only them: another
 * client of the server (a second tab, the daemon) may have changed the others meanwhile.
 * A setting is kept until the server has it: the settings read after a lost connection must not
 * replace what was typed during it.
 *
 * send: async (id, settings); onSaved(id), onError(id, error).
 */
export function createConfigSync({ send, onSaved, onError, delayMs = 500 }) {
  const unsaved = new Map(); // id -> settings
  const timers = new Map();

  async function flush(id) {
    timers.delete(id);
    const sent = { ...unsaved.get(id) };
    try {
      await send(id, sent);
    } catch (error) {
      onError(id, error);
      return;
    }
    const left = Object.entries(unsaved.get(id) ?? {}).filter(
      // Typed again while it was sent
      ([key, value]) => !(key in sent) || !sameValue(value, sent[key])
    );
    if (left.length > 0) unsaved.set(id, Object.fromEntries(left));
    else unsaved.delete(id);
    onSaved(id);
  }

  return {
    edited(id, settings) {
      const key = String(id);
      unsaved.set(key, { ...unsaved.get(key), ...settings });
      clearTimeout(timers.get(key));
      timers.set(
        key,
        setTimeout(() => flush(key), delayMs)
      );
    },

    /** The settings of the server with the ones it does not have yet. */
    withUnsaved(id, config) {
      const settings = unsaved.get(String(id));
      return settings ? { ...config, ...settings } : config;
    },

    /** Sends what could not be sent, to the instances `accepts` returns true for. */
    retry(accepts) {
      for (const id of [...unsaved.keys()]) {
        if (timers.has(id)) continue;
        if (accepts(id)) flush(id);
        else unsaved.delete(id);
      }
    },

    stop() {
      for (const timer of timers.values()) clearTimeout(timer);
      timers.clear();
      unsaved.clear();
    },
  };
}
