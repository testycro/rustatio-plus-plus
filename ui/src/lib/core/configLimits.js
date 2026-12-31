// Values a torrent can have, as in `validation.rs` of rustatio-core.
export const RATE_MAX = 1_000_000;
export const PORT_MIN = 1024;
export const PORT_MAX = 65535;

/** `value` within its limits; `fallback` when it is no number (emptied field). */
export function clampNumber(value, min, max, fallback) {
  const number = parseFloat(value);
  return Number.isNaN(number) ? fallback : Math.min(max, Math.max(min, number));
}

const LIMITS = {
  port: [PORT_MIN, PORT_MAX],
  upload_rate: [0, RATE_MAX],
  download_rate: [0, RATE_MAX],
  completion_percent: [0, 100],
};

/**
 * Refuses the settings the server refuses, with the same message: the browser-only module takes
 * any value.
 */
export function checkConfig(config) {
  for (const [key, [min, max]] of Object.entries(LIMITS)) {
    const value = config[key];
    if (value != null && !(value >= min && value <= max)) {
      throw new Error(`${key} must be between ${min} and ${max}, got: ${value}`);
    }
  }
}
