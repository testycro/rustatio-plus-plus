// Open a web page outside the app: in the browser of the system for the desktop app (its
// window does not open links), in a new tab otherwise.
export async function openExternal(url) {
  if (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window) {
    const { open } = await import('@tauri-apps/plugin-shell');
    await open(url);
    return;
  }
  window.open(url, '_blank', 'noopener,noreferrer');
}
