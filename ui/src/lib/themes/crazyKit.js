/**
 * What the elemental Crazy themes have in common: pointer, tilting panels, lit buttons, live figures,
 * frame loop and cleaning. Each theme only brings its own drawings.
 */
import { uncoverBars } from './crazyBars.js';
import { placeRow } from './crazyRows.js';

/** Text of a transfer rate cell, in KB/s. */
function readRate(text) {
  const m = text.trim().match(/^([\d.]+) ([KM])B\/s/);
  return m ? +m[1] * (m[2] === 'M' ? 1024 : 1) : 0;
}

/**
 * @param {object} theme
 * @param {string} theme.id prefix of the element ids
 * @param {() => number} [theme.lean] strength of the tilt, 0 to turn it off
 * @param {(button: HTMLElement) => HTMLElement} [theme.inside] what to put in the hovered button
 * @param {(x: number, y: number, target: Element) => void} [theme.onPress]
 * @param {(x: number, y: number) => void} [theme.onMove]
 * @param {(box: DOMRect) => void} [theme.onType]
 * @param {(box: DOMRect) => void} [theme.onWhole] a ratio passed a whole number
 * @param {(box: DOMRect, rate: number) => void} [theme.onUpload] called often for each upload
 * @param {() => void} [theme.onLogo] double click on the logo
 * @param {(view: number) => void} [theme.onView] another view is shown (0 is the first menu entry)
 * @param {() => void} [theme.onResize]
 * @param {number} [theme.scale] resolution of the picture behind
 * @param {(kit: object, dt: number, t: number) => void} theme.draw called at every frame
 */
export function startKit(theme) {
  const root = document.documentElement;
  const app = document.getElementById('app');
  const controller = new AbortController();
  const { signal } = controller;
  const listen = (type, handler, options) =>
    addEventListener(type, handler, { signal, ...options });
  // The settings panel does not set off the effects
  const touches = event =>
    event.target.closest?.('#app') && !event.target.closest('[data-crazy-settings]');
  const canvases = ['back', 'front'].map(name => {
    const canvas = document.createElement('canvas');
    canvas.id = `${theme.id}-${name}`;
    return canvas;
  });
  const [back, front] = canvases;
  document.body.prepend(back);
  document.body.append(front);

  // Visitors who asked their system for less movement get a still picture
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  const kit = {
    app,
    back,
    front,
    g: front.getContext('2d'),
    w: 0,
    h: 0,
    dpr: 1,
    pointer: null,
    row: null,
    lit: null,
    rate: 0,
    view: 0,
    /** Where the drawings stand, when the theme has some: see groundLevel(). */
    floor: 0,
    still: () => calm.matches,
    dialog: () => document.querySelector('[role="dialog"]'),
    /** The hovered row of the grid or of a side list, see placeRow(), or null. */
    rowBox: () => (kit.row && !kit.dialog() ? placeRow(kit.row, 'crazy-lean') : null),
  };

  const resize = () => {
    kit.dpr = Math.min(devicePixelRatio || 1, 1.5);
    kit.w = innerWidth;
    kit.h = innerHeight;
    for (const canvas of canvases) {
      // The picture behind may be soft: some themes draw it smaller
      const scale = canvas === back ? (theme.scale ?? 1) : 1;
      canvas.width = Math.round(kit.w * kit.dpr * scale);
      canvas.height = Math.round(kit.h * kit.dpr * scale);
    }
    kit.g.setTransform(kit.dpr, 0, 0, kit.dpr, 0, 0);
    theme.onResize?.();
  };

  // ----- The button under the pointer -----
  let inside = null;
  const unlight = () => {
    inside?.remove();
    kit.lit?.classList.remove('crazy-lit');
    kit.lit = inside = null;
  };
  const light = button => {
    if (button === kit.lit) return;
    unlight();
    if (!button || button.disabled || button.matches('[role="switch"], .absolute, .fixed, .sticky'))
      return;
    kit.lit = button;
    button.classList.add('crazy-lit');
    inside = theme.inside?.(button) ?? null;
    if (!inside) return;
    inside.setAttribute('aria-hidden', 'true');
    button.append(inside);
  };

  // ----- The panel under the pointer -----
  let panel = null;
  const flatten = () => {
    panel?.classList.remove('crazy-lean');
    if (panel) panel.style.transform = '';
    panel?.querySelectorAll('.bg-popover.fixed').forEach(menu => (menu.style.translate = ''));
    panel = null;
  };
  const lean = (event, under) => {
    const strength = kit.still() ? 0 : (theme.lean?.() ?? 0);
    const next = strength
      ? (under('#app [role="dialog"] > div') ??
        under('#app .dm-wf-full') ??
        under('#app .app-rail') ??
        under('#app [data-tilt]') ??
        under('#app .bg-card:not(th, td, tr, button, header, footer)'))
      : null;
    if (next !== panel) {
      flatten();
      panel = next;
      panel?.classList.add('crazy-lean');
    }
    if (!panel) return;
    const box = panel.getBoundingClientRect();
    const x = (event.clientX - box.left) / box.width - 0.5;
    const y = (event.clientY - box.top) / box.height - 0.5;
    // The larger the panel, the smaller the angle
    const angle = Math.min(9, 2600 / Math.max(box.width, box.height)) * strength;
    panel.style.transform = `perspective(1100px) rotateX(${-y * angle}deg) rotateY(${x * angle}deg)`;
  };
  // A tilted window becomes the origin of the fixed menus inside it: put them back where their
  // inline position says they should be
  const placeMenus = () => {
    for (const menu of panel?.querySelectorAll('.bg-popover.fixed') ?? []) {
      const { left, top, bottom } = menu.style;
      const seen = menu.getBoundingClientRect();
      const [x, y] = menu.style.translate.split(' ').map(v => parseFloat(v) || 0);
      const goal = top ? parseFloat(top) : innerHeight - parseFloat(bottom) - seen.height;
      menu.style.translate = `${x + parseFloat(left) - seen.left}px ${(y || 0) + goal - seen.top}px`;
    }
  };

  listen('resize', resize);
  listen('pointermove', event => {
    if (event.pointerType === 'touch') return;
    kit.pointer = { x: event.clientX, y: event.clientY };
    const under = selector => event.target.closest?.(selector) ?? null;
    light(under('#app button:not([data-list-row])'));
    kit.row = under('#app tbody tr.group, #app [data-list-row]');
    lean(event, under);
    if (!kit.still()) theme.onMove?.(event.clientX, event.clientY);
  });
  root.addEventListener(
    'pointerleave',
    () => {
      kit.pointer = kit.row = null;
      flatten();
      unlight();
    },
    { signal }
  );
  listen(
    'pointerdown',
    event => {
      if (!kit.still() && touches(event))
        theme.onPress?.(event.clientX, event.clientY, event.target);
    },
    { capture: true }
  );
  listen('dblclick', event => {
    if (!kit.still() && event.target.closest?.('#app header > div:has(> img)')) theme.onLogo?.();
  });
  listen(
    'input',
    event => {
      if (kit.still() || !touches(event)) return;
      // Every change shakes the field
      const field = event.target;
      field.classList.remove('crazy-jolt');
      void field.offsetWidth;
      field.classList.add('crazy-jolt');
      theme.onType?.(field.getBoundingClientRect());
    },
    { capture: true }
  );

  // Then it goes back to its usual movement
  listen('animationend', event => {
    if (event.animationName.endsWith('-jolt')) event.target.classList.remove('crazy-jolt');
  });

  // A changing figure flashes, a ratio passing a whole number is a party
  const whole = new Map();
  const observer = new MutationObserver(list => {
    for (const { target } of list) {
      const cell = target.parentElement?.closest('td');
      if (!cell) continue;
      if (!cell.classList.contains('crazy-blink')) {
        cell.classList.add('crazy-blink');
        cell.addEventListener('animationend', () => cell.classList.remove('crazy-blink'), {
          once: true,
        });
      }
      const text = cell.textContent.trim();
      if (!/^\d+\.\d\d$/.test(text)) continue;
      const now = Math.floor(parseFloat(text)),
        name = cell.parentElement.cells[1]?.textContent.trim();
      if (now > whole.get(name) && !kit.still()) theme.onWhole?.(cell.getBoundingClientRect());
      whole.set(name, now);
    }
  });
  observer.observe(app, { subtree: true, characterData: true });

  const watchView = () => {
    const entries = [...document.querySelectorAll('#app .app-rail nav button')];
    const view = Math.max(
      0,
      entries.findIndex(entry => entry.classList.contains('bg-muted'))
    );
    if (!entries.length || view === kit.view) return;
    kit.view = view;
    theme.onView?.(view);
  };
  const watching = setInterval(() => {
    if (document.hidden) return;
    watchView();
    let total = 0;
    const quiet = kit.still() || kit.dialog();
    for (const cell of document.querySelectorAll('#app tbody td.text-stat-upload')) {
      const rate = readRate(cell.textContent);
      if (!rate) continue;
      total += rate;
      if (quiet) continue;
      const box = cell.getBoundingClientRect();
      if (box.right < kit.w && box.top > 0 && box.bottom < kit.h) theme.onUpload?.(box, rate);
    }
    kit.rate += (Math.min(1, total / 6000) - kit.rate) * 0.3;
  }, 180);

  let last = 0,
    frameId = 0;
  const frame = now => {
    frameId = requestAnimationFrame(frame);
    if (document.hidden) return;
    const dt = Math.min((now - last) / 1000 || 0, 0.05);
    last = now;
    if (kit.lit && !kit.lit.isConnected) unlight();
    if (kit.row && !kit.row.isConnected) kit.row = null;
    placeMenus();
    kit.g.clearRect(0, 0, kit.w, kit.h);
    theme.draw(kit, dt, kit.still() ? 0 : now / 1000);
    uncoverBars(kit.g, kit.floor);
  };

  kit.start = () => {
    resize();
    watchView();
    frameId = requestAnimationFrame(frame);
  };
  kit.stop = () => {
    controller.abort();
    observer.disconnect();
    clearInterval(watching);
    cancelAnimationFrame(frameId);
    flatten();
    unlight();
    canvases.forEach(canvas => canvas.remove());
    root.classList.remove('crazy-still');
    for (const name of [...root.style])
      if (name.startsWith(`--${theme.id}-`)) root.style.removeProperty(name);
  };
  /** Writes the settings used by the stylesheet, only when they change. */
  let applied = '';
  kit.styles = values => {
    const key = JSON.stringify(values) + kit.still();
    if (key === applied) return;
    applied = key;
    for (const [name, value] of Object.entries(values))
      root.style.setProperty(`--${theme.id}-${name}`, value);
    root.classList.toggle('crazy-still', kit.still());
  };
  return kit;
}

/** Compiles a WebGL program. `set` takes one to four numbers, or an array of vec4. */
export function glProgram(gl, vertex, fragment) {
  const program = gl.createProgram();
  for (const [type, source] of [
    [gl.VERTEX_SHADER, vertex],
    [gl.FRAGMENT_SHADER, fragment],
  ]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS))
      throw new Error(gl.getShaderInfoLog(shader));
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  const places = {};
  return {
    use: () => gl.useProgram(program),
    attribute: name => gl.getAttribLocation(program, name),
    set(name, ...v) {
      places[name] ??= gl.getUniformLocation(program, name);
      if (v[0].length) gl.uniform4fv(places[name], v[0]);
      else gl[`uniform${v.length}f`](places[name], ...v);
    },
    sampler(name, unit) {
      places[name] ??= gl.getUniformLocation(program, name);
      gl.uniform1i(places[name], unit);
    },
  };
}

/** Hue, saturation and lightness (0 to 1) to red, green and blue. */
export function hsl(h, s, l) {
  const f = n => {
    const k = (n + (((h % 360) + 360) % 360) / 30) % 12;
    return l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
  };
  return [f(0), f(8), f(4)];
}
