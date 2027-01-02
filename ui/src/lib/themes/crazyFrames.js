/**
 * The decoration around the windows and the panels of the Crazy themes: it grows along their edge,
 * then stays. The drawings are in crazyFramePainters.js.
 * Loaded by themeStore only while a Crazy theme is selected.
 */
import { uncoverBars } from './crazyBars.js';
import { PAINTERS, clamp, fract } from './crazyFramePainters.js';

const CARDS =
  '#app .bg-card.border:not(.bg-card .bg-card, [role="dialog"] *, .app-rail, .fixed, .absolute, header, footer, button, th, td, tr)';
const PANELS = `#app .app-rail, #app header, #app [data-scroll-x], ${CARDS}`;
const WINDOWS = '#app [role="dialog"] > .bg-card';
/** What opens above the panels: their decoration goes behind it. */
const COVERS = '.bg-popover, #app .dm-wf-full, #app .fixed.bg-card:not(.app-rail)';
// A card below this size, such as a tile with a figure or a closed section, stays plain: no room for both
const NARROW = 260;
const LOW = 130;
const MARGIN = 46; // Room around a window for its picture
const INSET = 5; // A panel along the edge of the screen keeps its decoration in sight
const LONG = 1.6; // Seconds to go all the way around
const MOST = 12e6; // Pixels in the picture of one window

/** Sends the decoration back to its start: everything grows again. */
export const growAgain = () => dispatchEvent(new Event('crazy-grow'));

/** Size of the edge, from its lower left corner up and all the way around. */
function resize(f, w, h) {
  if (f.w === w && f.h === h) return;
  Object.assign(f, { w, h, x: 0, y: 0, around: 2 * (w + h), key: '' });
  f.place = d => {
    if (d < h) return [0, h - d, 1, 0];
    if (d < h + w) return [d - h, 0, 0, 1];
    if (d < 2 * h + w) return [w, d - h - w, -1, 0];
    return [Math.max(0, w - (d - 2 * h - w)), h, 0, -1];
  };
  f.at = (d, shift) => {
    const [x, y, nx, ny] = f.place(d);
    return [x + nx * shift, y + ny * shift];
  };
  f.corners = [
    [0, 0, h, -Math.PI / 4, 0],
    [1, 0, 0, Math.PI / 4, h],
    [2, w, 0, (Math.PI * 3) / 4, h + w],
    [3, w, h, (-Math.PI * 3) / 4, 2 * h + w],
  ];
  f.sides = [
    [0, h],
    [h, w],
    [h + w, h],
    [2 * h + w, w],
  ];
}

/** Brings the canvas to the upper left corner of a panel, tilted like it. */
function follow(g, style, [midX, midY], x, y, w, h) {
  if (style === 'none') return g.translate(x, y);
  const tilt = new DOMMatrixReadOnly(style);
  const to = (a, b) => {
    const p = tilt.transformPoint({ x: a - midX, y: b - midY });
    return [midX + p.x / p.w, midY + p.y / p.w];
  };
  // So thin that three corners are enough, as in crazyRows.js
  const [ax, ay] = to(x, y),
    [bx, by] = to(x + w, y),
    [cx, cy] = to(x, y + h);
  g.transform((bx - ax) / w, (by - ay) / w, (cx - ax) / h, (cy - ay) / h, ax, ay);
}

const opening = panel =>
  panel
    .getAnimations()
    .some(a => a.playState === 'running' && a.effect?.getTiming().iterations !== Infinity);

/**
 * @param {string} theme
 * @param {object} settings see crazySettings/frames.js, read at every frame
 * @returns {() => void} removes everything that was added
 */
export function startCrazyFrames(theme, settings) {
  const painter = PAINTERS[theme.replace('crazy-', '')];
  const root = document.documentElement;
  const controller = new AbortController();
  const { signal } = controller;
  const canvas = document.createElement('canvas');
  canvas.id = 'crazy-frames';
  canvas.setAttribute('aria-hidden', 'true');
  document.body.append(canvas);
  const g = canvas.getContext('2d');
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  const frames = new Map();
  let dpr = 1,
    last = 0,
    clock = 0,
    frameId = 0;

  const fit = () => {
    dpr = Math.min(devicePixelRatio || 1, 2);
    canvas.width = innerWidth * dpr;
    canvas.height = innerHeight * dpr;
  };
  fit();
  addEventListener('resize', fit, { signal });
  addEventListener('crazy-grow', () => frames.forEach(f => (f.age = 0)), { signal });

  /** The hues may change by themselves: the effects of the theme write them for the stylesheet. */
  const colors = () => {
    const live = name =>
      parseFloat(
        root.style.getPropertyValue(`--cx-${name}`) || root.style.getPropertyValue(`--cg-${name}`)
      );
    const { hue, hue2, clay, moss, gem } = settings;
    return { hue: live('hue') || hue, hue2: live('hue2') || hue2, clay, moss, gem };
  };

  const draw = (panel, dt, alpha, tints) => {
    const box = panel.getBoundingClientRect();
    if (
      box.width < 110 ||
      box.height < 30 ||
      box.bottom < -MARGIN ||
      box.top > innerHeight + MARGIN ||
      box.right < 1 ||
      box.left > innerWidth
    )
      return;
    let f = frames.get(panel);
    if (!f) {
      const seed = Math.random();
      f = {
        seed,
        age: 0,
        rnd: i => fract(Math.sin(i * 127.1 + seed * 311.7 + 1) * 43758.5453),
      };
      frames.set(panel, f);
    }
    // While a window opens, its decoration waits for it to be in place
    if (!f.age && opening(panel)) return;

    const style = getComputedStyle(panel).transform,
      moved = style === 'none' ? null : new DOMMatrixReadOnly(style).transformPoint(),
      mid = [
        (box.left + box.right) / 2 - (moved ? moved.x / moved.w : 0),
        (box.top + box.bottom) / 2 - (moved ? moved.y / moved.w : 0),
      ];
    let x = mid[0] - panel.offsetWidth / 2,
      y = mid[1] - panel.offsetHeight / 2,
      w = panel.offsetWidth,
      h = panel.offsetHeight;
    // A card is scrolled: what goes out of the screen must go with it
    const card = !panel.matches('.app-rail, header, [data-scroll-x]');
    if (!card) {
      const right = Math.min(innerWidth - INSET, x + w),
        // The list of the instances: above its scroll bar
        bar = panel.matches('[data-scroll-x]') ? h - panel.clientHeight + 6 : 0,
        bottom = Math.min(innerHeight - INSET, y + h - bar);
      x = Math.max(INSET, x);
      y = Math.max(INSET, y);
      w = right - x;
      h = bottom - y;
    } else if (w < NARROW || h < LOW) return;
    w = Math.round(w);
    h = Math.round(h);
    if (w < 60 || h < 20) return;
    resize(f, w, h);

    f.age += dt * settings.frameSpeed;
    const grown = calm.matches ? 1 : 1 - (1 - clamp(f.age / LONG)) ** 2;
    const o = {
      ...tints,
      t: clock,
      size: settings.frameSize,
      amount: settings.frameAmount,
      alpha,
      tip: Math.min(f.around, grown * (f.around + 90)),
      // For what opens behind the tip
      reach: grown * (f.around + 200),
    };
    g.save();
    const list = card && panel.closest('.overflow-y-auto, .overflow-auto');
    if (list) {
      const view = list.getBoundingClientRect();
      g.beginPath();
      g.rect(view.left, view.top, view.width, view.height);
      g.clip();
    }
    follow(g, style, mid, x, y, w, h);
    g.globalAlpha = alpha;
    g.lineCap = g.lineJoin = 'round';
    if (painter.still) {
      const key = [grown, o.size, o.amount, dpr, ...Object.values(tints)].join();
      const wide = w + MARGIN * 2,
        high = h + MARGIN * 2;
      if (key !== f.key) {
        f.key = key;
        f.picture ??= document.createElement('canvas');
        const k = Math.min(dpr, Math.sqrt(MOST / (wide * high)), 16000 / Math.max(wide, high));
        f.picture.width = wide * k;
        f.picture.height = high * k;
        const p = f.picture.getContext('2d');
        p.scale(k, k);
        p.translate(MARGIN, MARGIN);
        p.lineCap = p.lineJoin = 'round';
        painter.still(p, f, { ...o, alpha: 1 });
      }
      g.drawImage(f.picture, -MARGIN, -MARGIN, wide, high);
    }
    painter.live?.(g, f, o);
    g.restore();
  };

  const erase = ({ left, top, width, height }) => g.clearRect(left, top, width, height);

  const frame = now => {
    frameId = requestAnimationFrame(frame);
    if (document.hidden) return;
    const dt = Math.min((now - last) / 1000 || 0, 0.05);
    last = now;
    if (!calm.matches) clock += dt * settings.frameSpeed;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, innerWidth, innerHeight);
    for (const panel of frames.keys()) if (!panel.isConnected) frames.delete(panel);
    if (!settings.frameAlpha) return;

    const tints = colors(),
      windows = document.querySelectorAll(WINDOWS),
      behind = settings.frameAlpha * settings.framePanels * (windows.length ? 0.3 : 1);
    if (behind) {
      // On a small screen, the side column opens above the page
      const above = [];
      for (const panel of document.querySelectorAll(PANELS))
        if (panel.matches('.app-rail') && getComputedStyle(panel).position === 'fixed')
          above.push(panel);
        else draw(panel, dt, behind, tints);
      uncoverBars(g);
      for (const panel of above) {
        erase(panel.getBoundingClientRect());
        draw(panel, dt, behind, tints);
      }
    }
    for (const panel of windows) {
      erase(panel.getBoundingClientRect());
      draw(panel, dt, settings.frameAlpha, tints);
    }
    for (const menu of document.querySelectorAll(COVERS)) erase(menu.getBoundingClientRect());
  };
  frameId = requestAnimationFrame(frame);

  return () => {
    controller.abort();
    cancelAnimationFrame(frameId);
    canvas.remove();
  };
}
