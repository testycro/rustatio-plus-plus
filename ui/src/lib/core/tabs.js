// Keyboard of a tab bar (WAI-ARIA tabs pattern): the arrows go to the previous or next tab, Home
// and End to the first or last one, and the tab reached is selected. Only the selected tab is
// in the Tab order (tabindex 0, the others -1).

/** The tab the key leads to, or null when the key does not move. */
export function nextTab(keys, current, key) {
  const index = keys.indexOf(current);
  if (keys.length === 0) return null;
  switch (key) {
    case 'ArrowRight':
    case 'ArrowDown':
      return keys[(index + 1) % keys.length];
    case 'ArrowLeft':
    case 'ArrowUp':
      return keys[(index - 1 + keys.length) % keys.length];
    case 'Home':
      return keys[0];
    case 'End':
      return keys[keys.length - 1];
    default:
      return null;
  }
}

/** For the keydown of a tab: each tab carries its key in `data-tab`. */
export function onTabKeydown(event, keys, current, select) {
  const next = nextTab(keys, current, event.key);
  if (next == null) return;
  event.preventDefault();
  select(next);
  const list = event.currentTarget?.closest?.('[role="tablist"]');
  list?.querySelector(`[data-tab="${next}"]`)?.focus();
}
