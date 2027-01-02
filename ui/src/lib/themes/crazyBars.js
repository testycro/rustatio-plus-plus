/**
 * The Crazy themes draw above the interface, often standing on the footer: right over the bar that
 * scrolls the instances sideways in a small window. Here the ground of the drawings is raised above
 * that bar, and what still passes over it is erased. Its colors are in crazyBars.css.
 */
const FLOATING = 12; // Some systems lay the bar over the content: it takes no room there

/** The bar on the screen, or null when everything fits in the window. */
function findBar() {
  const list = document.querySelector('#app [data-scroll-x]');
  if (!list || list.scrollWidth <= list.clientWidth) return null;
  const { left, right, bottom } = list.getBoundingClientRect();
  return { left, right, bottom, high: list.offsetHeight - list.clientHeight || FLOATING };
}

/** Where the drawings stand: on the footer, or on the bar. Undefined without a footer. */
export function groundLevel() {
  const top = document.querySelector('#app footer')?.getBoundingClientRect().top;
  return top && top - (findBar()?.high ?? 0);
}

/**
 * To call once everything is drawn.
 * @param {CanvasRenderingContext2D} g whose unit is the pixel of the page
 * @param {number} [ground] level given by groundLevel(), for a theme that uses it
 */
export function uncoverBars(g, ground) {
  const bar = findBar();
  if (!bar) return;
  g.save();
  g.globalAlpha = 1;
  g.globalCompositeOperation = 'source-over';
  if (ground) {
    // Beside the bar, the foot of the drawings goes down to the footer
    const k = g.canvas.width / innerWidth,
      high = bar.high - 1;
    for (const [from, to] of [
      [0, bar.left],
      [bar.right, innerWidth],
    ])
      if (to - from > 1) {
        g.clearRect(from, ground + 1, to - from, high);
        g.drawImage(
          g.canvas,
          from * k,
          Math.floor((ground - 1) * k),
          (to - from) * k,
          1,
          from,
          ground,
          to - from,
          high + 1
        );
      }
  }
  // Under a window the bar cannot be used
  if (!document.querySelector('[role="dialog"]'))
    g.clearRect(bar.left, bar.bottom - bar.high, bar.right - bar.left, bar.high + 2);
  g.restore();
}
