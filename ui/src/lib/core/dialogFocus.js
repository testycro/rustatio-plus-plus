// Keyboard focus of a modal dialog: it moves into the dialog when it opens, Tab and Shift+Tab
// stay inside it, and it goes back where it was when the dialog closes.

const FOCUSABLE = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled]):not([type="hidden"])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[tabindex]:not([tabindex="-1"])',
  '[contenteditable="true"]',
].join(',');

/**
 * Where Tab goes from the element at `index` among `count` focusable ones: back to the other end
 * from the last (or first, with Shift), to an end from outside them, otherwise nowhere special
 * (null: the browser moves on as usual).
 */
export function wrapTarget(count, index, backwards) {
  if (count === 0) return null;
  if (index < 0) return backwards ? count - 1 : 0;
  if (backwards && index === 0) return count - 1;
  if (!backwards && index === count - 1) return 0;
  return null;
}

function focusables(node) {
  return [...node.querySelectorAll(FOCUSABLE)].filter(
    element => element.getClientRects().length > 0 && !element.closest('[inert]')
  );
}

// Panels of the open dialogs, the last one on top
const panels = [];

/** Svelte action for the panel of a modal dialog (give it tabindex="-1"). */
export function dialogFocus(node) {
  const previous = document.activeElement;

  const frame = requestAnimationFrame(() => {
    if (node.contains(document.activeElement)) return;
    const first = node.querySelector('[autofocus]') ?? focusables(node)[0] ?? node;
    first.focus({ preventScroll: true });
  });

  function keydown(event) {
    if (event.key !== 'Tab' || event.defaultPrevented) return;
    const elements = focusables(node);
    const target = wrapTarget(
      elements.length,
      elements.indexOf(document.activeElement),
      event.shiftKey
    );
    event.preventDefault();
    if (target === null) {
      // Inside the dialog: the next one, as the browser would
      const index = elements.indexOf(document.activeElement);
      elements[index + (event.shiftKey ? -1 : 1)]?.focus();
    } else if (elements.length > 0) {
      elements[target].focus();
    } else {
      node.focus();
    }
  }

  // The element that had the focus was removed (form replaced by its result...): the page has it,
  // and the dialog no longer gets the keys
  function lostKeydown(event) {
    if (event.target !== document.body || panels.at(-1) !== node) return;
    if (event.key !== 'Tab' && event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    const { key, shiftKey } = event;
    node.dispatchEvent(
      new KeyboardEvent('keydown', { key, shiftKey, bubbles: true, cancelable: true })
    );
  }

  panels.push(node);
  document.addEventListener('keydown', lostKeydown, true);
  node.addEventListener('keydown', keydown);
  return {
    destroy() {
      panels.splice(panels.indexOf(node), 1);
      document.removeEventListener('keydown', lostKeydown, true);
      cancelAnimationFrame(frame);
      node.removeEventListener('keydown', keydown);
      if (previous instanceof HTMLElement && previous.isConnected) {
        previous.focus({ preventScroll: true });
      }
    },
  };
}
