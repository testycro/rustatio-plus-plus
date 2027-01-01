/**
 * Svelte action: moves an element to the end of the app root. Use it for a full-screen element that
 * can be rendered inside a panel: once transformed (the Crazy themes tilt the one under the
 * pointer), a panel holds the fixed elements inside it, which then open off the screen.
 *
 * It stays in #app: the themes style and animate only what is in there.
 */
export function portal(node) {
  (document.getElementById('app') ?? document.body).append(node);
  return {
    // Svelte only removes the parent it was rendered in, which no longer holds it
    destroy: () => node.remove(),
  };
}
