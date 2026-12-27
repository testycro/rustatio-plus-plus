// Update mode of the desktop app, saved in this webview (kept in the data folder of the
// portable edition).
import { DESKTOP_UPDATE_MODE_KEY, desktopModes, normalizeMode } from './updateModes.js';

export const isDesktop = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
export const isPortable = isDesktop && Boolean(window.__RUSTATIO_PORTABLE__);
export const desktopUpdateModes = desktopModes(isPortable);

function read() {
  try {
    return normalizeMode(localStorage.getItem(DESKTOP_UPDATE_MODE_KEY));
  } catch {
    return null;
  }
}

/** `mode` is null until the user chose one. */
export const desktopUpdates = $state({ mode: isDesktop ? read() : null });

export function setDesktopUpdateMode(mode) {
  const value = normalizeMode(mode);
  if (!value) return;
  try {
    localStorage.setItem(DESKTOP_UPDATE_MODE_KEY, value);
  } catch {
    // Kept for this session only
  }
  desktopUpdates.mode = value;
}
