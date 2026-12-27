// When update checks run: once at launch, then every 12 hours. Elapsed time is measured with the
// clock rather than a 12-hour timer, which a computer asleep would stretch.

export const UPDATE_CHECK_INTERVAL_MS = 12 * 60 * 60 * 1000;
const TICK_MS = 60 * 1000;

/**
 * Run `check` now, then again each time `interval` has passed since the last run.
 * @param {() => unknown} check
 * @returns {() => void} stops the schedule
 */
export function startUpdateSchedule(
  check,
  {
    interval = UPDATE_CHECK_INTERVAL_MS,
    tick = TICK_MS,
    now = () => Date.now(),
    setTimer = (fn, ms) => setInterval(fn, ms),
    clearTimer = id => clearInterval(id),
  } = {}
) {
  let last = now();
  const run = () => {
    try {
      // A failed check must not stop the next ones
      Promise.resolve(check()).catch(error => console.error('Update check failed:', error));
    } catch (error) {
      console.error('Update check failed:', error);
    }
  };

  run();
  const timer = setTimer(() => {
    if (now() - last < interval) return;
    last = now();
    run();
  }, tick);
  return () => clearTimer(timer);
}
