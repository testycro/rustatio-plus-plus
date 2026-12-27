/**
 * Where a row really is on the screen. The panel around it may be tilted: its bounding box is then
 * too large, and its edges are no longer horizontal.
 */

const fromRoot = element => {
  let x = 0,
    y = 0;
  for (let e = element; e; e = e.offsetParent) {
    x += e.offsetLeft;
    y += e.offsetTop;
  }
  return { x, y };
};

/**
 * @param {HTMLElement} row
 * @param {string} tilted class of the tilted panels
 * @returns {{ x: number, y: number, w: number, h: number, matrix: number[],
 *   at: (x: number, y: number) => number[] } | null} the visible part of the row as if nothing were
 *   tilted, with what brings it to the screen: a matrix for a canvas or a stylesheet, and a function
 *   for a single point. Null when the row is scrolled out of view.
 */
export function placeRow(row, tilted) {
  const panel = row.closest(`.${tilted}`);
  let flat = element => element.getBoundingClientRect(),
    at = (x, y) => [x, y];

  if (panel) {
    const parent = panel.parentElement.getBoundingClientRect(),
      own = fromRoot(panel),
      around = fromRoot(panel.parentElement);
    const left = parent.left + own.x - around.x,
      top = parent.top + own.y - around.y;
    flat = element => {
      const from = fromRoot(element);
      let x = left + from.x - own.x,
        y = top + from.y - own.y;
      for (let e = element; e !== panel;) {
        e = e.parentElement;
        x -= e.scrollLeft;
        y -= e.scrollTop;
      }
      const w = element.offsetWidth,
        h = element.offsetHeight;
      return { left: x, top: y, right: x + w, bottom: y + h, width: w, height: h };
    };
    const tilt = new DOMMatrixReadOnly(getComputedStyle(panel).transform);
    const midX = left + panel.offsetWidth / 2,
      midY = top + panel.offsetHeight / 2;
    at = (x, y) => {
      const p = tilt.transformPoint({ x: x - midX, y: y - midY });
      return [midX + p.x / p.w, midY + p.y / p.w];
    };
  }

  const box = flat(row),
    scroller = row.closest('.overflow-auto, .overflow-y-auto'),
    view = scroller ? flat(scroller) : box,
    head = row.closest('table')?.tHead;
  const top = view.top + (head?.classList.contains('sticky') ? head.offsetHeight : 0);
  const x = Math.max(box.left, view.left),
    y = Math.max(box.top, top),
    w = Math.min(box.right, view.right) - x,
    h = Math.min(box.bottom, view.bottom) - y;
  // A strip cut by the edge of the list is not worth an effect
  if (w <= 0 || h < box.height - 4) return null;

  // So thin that three corners are enough: the perspective inside it does not show
  const [x0, y0] = at(x, y),
    [x1, y1] = at(x + w, y),
    [x2, y2] = at(x, y + h);
  const a = (x1 - x0) / w,
    b = (y1 - y0) / w,
    c = (x2 - x0) / h,
    d = (y2 - y0) / h;
  return { x, y, w, h, at, matrix: [a, b, c, d, x0 - a * x - c * y, y0 - b * x - d * y] };
}
