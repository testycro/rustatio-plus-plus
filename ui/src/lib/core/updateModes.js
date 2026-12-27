// Update modes of the app (desktop app and standalone server):
// auto installs a new release at once, ask offers it, notify only tells, off never checks.

export const UPDATE_MODES = ['auto', 'ask', 'notify', 'off'];
export const DESKTOP_UPDATE_MODE_KEY = 'rustatio-app-update-mode';
const RELEASES = 'https://github.com/testycro/rustatio-plus-plus/releases';

/** The mode, or null when `value` is not one. */
export function normalizeMode(value) {
  return UPDATE_MODES.includes(value) ? value : null;
}

/** Modes of the desktop app: the portable edition cannot replace itself. */
export function desktopModes(portable) {
  return portable ? ['notify', 'off'] : [...UPDATE_MODES];
}

/** Mode in effect: the saved one when possible, otherwise ask (or notify). */
export function effectiveMode(saved, modes) {
  if (saved && modes.includes(saved)) return saved;
  return modes.includes('ask') ? 'ask' : 'notify';
}

/** True when the user still has to choose between installing or not. */
export function needsModeChoice(saved, modes) {
  return !saved && modes.includes('auto');
}

/** Page of a release: its notes and downloads. */
export function releaseNotesUrl(version) {
  return `${RELEASES}/tag/v${encodeURIComponent(String(version).replace(/^v/, ''))}`;
}
