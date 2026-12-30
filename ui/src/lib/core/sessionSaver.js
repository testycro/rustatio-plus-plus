/**
 * Saves the session once, `delayMs` after the last change. `save` reads the state itself, so the
 * saved session is the one at that time, not the one of the change.
 */
export function createSessionSaver(save, delayMs = 500) {
  let timer = null;

  return {
    schedule() {
      clearTimeout(timer);
      timer = setTimeout(() => {
        timer = null;
        save();
      }, delayMs);
    },
    stop() {
      clearTimeout(timer);
      timer = null;
    },
  };
}
