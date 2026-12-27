// Development logging helper - only logs in development mode
export function devLog(level, ...args) {
  if (import.meta.env.DEV) {
    console[level](...args);
  }
}
