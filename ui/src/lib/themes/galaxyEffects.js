/**
 * Effects of the Crazy Galaxy theme: a WebGL galaxy behind the interface, and particles above it.
 * The styles are in galaxy.css. Loaded by themeStore only while the theme is selected.
 */
import { uncoverBars } from './crazyBars.js';
import { placeRow } from './crazyRows.js';

const VERTEX = `
attribute vec4 a;   // radius, angle, height, seed
attribute float k;  // 0 arm star, 1 wandering star, 2 accretion ring, 3 cloud
uniform vec2 res, mid, look, ptr;
uniform float t, turn, on, incl, roll, R, hole, plus, lens, warp, dpr, birth;
uniform vec4 waves[5]; // x, y, age, power
uniform vec3 c1, c2;
varying vec4 col;
varying float shape;
void main() {
  float r = a.x, ang = a.y - turn * (k == 1. ? .25 + .3 / (r + .3) : k == 2. ? 6. : 1.);
  r *= mix(.02, 1., birth);
  vec3 p = vec3(cos(ang) * r, a.z, sin(ang) * r);
  float ci = cos(incl + look.y), si = sin(incl + look.y);
  p = vec3(p.x, p.y * ci - p.z * si, p.y * si + p.z * ci);
  float cy = cos(look.x), sy = sin(look.x);
  p = vec3(p.x * cy + p.z * sy, p.y, p.z * cy - p.x * sy);
  float cr = cos(roll), sr = sin(roll);
  p.xy = vec2(p.x * cr - p.y * sr, p.x * sr + p.y * cr);
  float depth = 2.2 / (2.2 + p.z);
  vec2 s = mid + p.xy * R * depth;
  vec2 out_ = s - mid;
  float fromMid = length(out_);
  float hidden = (k != 3. && p.z > 0. && fromMid < hole * .98) ? 0. : 1.;
  s += out_ * warp * (.5 + a.w * 2.);
  float lit = 0.;
  for (int i = 0; i < 5; i++) {
    vec2 d = s - waves[i].xy;
    float l = length(d) + .01;
    float g = (l - waves[i].z * 760. * dpr) / (85. * dpr);
    float w = exp(-g * g) * max(0., 1. - waves[i].z / 1.7) * waves[i].w;
    s += d / l * w * 75. * dpr;
    lit += w;
  }
  vec2 d = s - ptr;
  float l = length(d) + .01;
  float w = lens * exp(-l * l / (2. * 105. * 105. * dpr * dpr));
  s += d / l * w * 58. * dpr;
  lit += w * .5;
  float twinkle = .72 + .28 * sin(t * (1. + a.w * 3.) + a.w * 60.);
  vec3 hot = vec3(1., .93, .86);
  vec3 tint = mix(c1, c2, smoothstep(.25, .95, a.x + (a.w - .5) * .5));
  tint = mix(tint, vec3(1.), a.w > .8 ? .7 : .05);
  if (k < 2.) tint = mix(hot, tint, smoothstep(.06, .22, a.x));
  if (k == 2.) tint = mix(hot, c1, a.w * .55);
  tint = mix(vec3(dot(tint, vec3(.33))), tint, .1 + .9 * smoothstep(0., .6, on));
  float bright = (.35 + .65 * smoothstep(0., .75, on)) * twinkle + lit;
  if (k == 3.) {
    gl_PointSize = (150. + a.w * 260.) * dpr * depth * (R / (520. * dpr));
    col = vec4(mix(c1, c2, a.w), 0.1 * on * birth + lit * .02);
    shape = 2.;
  } else {
    float big = fract(a.w * 91.7);
    gl_PointSize = (1.5 + 5.5 * pow(big, 6.)) * dpr * depth * 1.8 * (1. + lit * .7) * hidden;
    shape = fract(a.w * 37.3) < plus && k < 2. ? 1. : 0.;
    if (shape == 1.) gl_PointSize = max(gl_PointSize, 5. * dpr * depth) * 1.1 * hidden;
    col = vec4(tint, min(1., bright) * hidden);
  }
  gl_Position = vec4(s.x / res.x * 2. - 1., 1. - s.y / res.y * 2., 0., 1.);
}`;

const FRAGMENT = `
precision mediump float;
varying vec4 col;
varying float shape;
void main() {
  vec2 p = gl_PointCoord - .5;
  float d = length(p), v;
  if (shape == 1.) v = step(min(abs(p.x), abs(p.y)), .11) * step(max(abs(p.x), abs(p.y)), .46);
  else if (shape == 2.) { v = max(0., 1. - d * 2.); v *= v; }
  else { v = max(0., 1. - d * 2.); v = v * v * 1.6 + step(d, .17) * .6; }
  gl_FragColor = vec4(col.rgb * col.a * v, 0.);
}`;

// Stars of the background. Each is a line, a dot at rest and a streak in hyperspace.
const FIELD_VERTEX = `
attribute vec4 a; // x, y, depth, end of the line
uniform vec2 res, mid;
uniform float go, warp, on, dpr;
uniform vec3 c1;
varying vec4 col;
varying float shape;
void main() {
  float z = fract(a.z - go) + .04;
  float far = z + a.w * warp * .22;
  vec2 s = mid + a.xy * res.x * .3 / far;
  gl_Position = vec4(s.x / res.x * 2. - 1., 1. - s.y / res.y * 2., 0., 1.);
  gl_PointSize = (1.2 + .16 / z) * dpr;
  shape = 0.;
  float v = min(1., (1.04 - z) * 1.6) * (.4 + .5 * on + warp) * (1. - a.w * .9);
  col = vec4(mix(vec3(1.), c1, .35 * on), v);
}`;
const LINE_FRAGMENT = `
precision mediump float;
varying vec4 col;
void main() { gl_FragColor = vec4(col.rgb * col.a, 0.); }`;

// The black hole: a dark disc with a thin ring of light, and the glow of the core around it
const HOLE_VERTEX = `
uniform vec2 res, mid;
uniform float radius;
void main() {
  gl_Position = vec4(mid.x / res.x * 2. - 1., 1. - mid.y / res.y * 2., 0., 1.);
  gl_PointSize = radius * 9.;
}`;
const HOLE_FRAGMENT = `
precision mediump float;
uniform vec3 c1;
uniform float on, disc;
void main() {
  float d = length(gl_PointCoord - .5) * 9.;
  float glow = pow(max(0., 1. - d / 4.5), 3.) * (.3 + .9 * on);
  float ring = exp(-pow((d - 1.08) / .07, 2.)) * disc;
  float dark = smoothstep(1.06, .98, d) * disc;
  vec3 light = mix(vec3(1., .9, .8), c1, min(1., d / 3.2));
  gl_FragColor = vec4(light * glow * (1. - dark) + vec3(1., .95, .9) * ring * (.35 + .5 * on), dark);
}`;

const MAX_STARS = 16000;
const CLOUDS = 46;
const RING = 900;
const FIELD = 700;

const hsl = (h, s, l) => {
  const f = n => {
    const k = (n + h / 30) % 12;
    return l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
  };
  return [f(0), f(8), f(4)];
};
const random = Math.random;
const gauss = () => (random() + random() + random() - 1.5) / 1.5;

function createSky(canvas) {
  const gl = canvas.getContext('webgl', { alpha: false, antialias: true, depth: false });
  if (!gl) return null;

  const program = (vertex, fragment) => {
    const p = gl.createProgram();
    for (const [type, source] of [
      [gl.VERTEX_SHADER, vertex],
      [gl.FRAGMENT_SHADER, fragment],
    ]) {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS))
        throw new Error(gl.getShaderInfoLog(shader));
      gl.attachShader(p, shader);
    }
    gl.linkProgram(p);
    const places = {};
    return {
      use: () => gl.useProgram(p),
      attribute: name => gl.getAttribLocation(p, name),
      set: (name, ...v) => {
        places[name] ??= gl.getUniformLocation(p, name);
        if (v[0].length) gl.uniform4fv(places[name], v[0]);
        else gl[`uniform${v.length}f`](places[name], ...v);
      },
    };
  };
  const stars = program(VERTEX, FRAGMENT);
  const field = program(FIELD_VERTEX, FRAGMENT);
  const lines = program(FIELD_VERTEX, LINE_FRAGMENT);
  const hole = program(HOLE_VERTEX, HOLE_FRAGMENT);

  const starBuffer = gl.createBuffer();
  const fieldBuffer = gl.createBuffer();
  const points = new Float32Array(FIELD * 8);
  for (let i = 0; i < FIELD; i++) {
    const star = [(random() - 0.5) * 5, (random() - 0.5) * 3.4, random()];
    points.set([...star, 0, ...star, 1], i * 8);
  }
  gl.bindBuffer(gl.ARRAY_BUFFER, fieldBuffer);
  gl.bufferData(gl.ARRAY_BUFFER, points, gl.STATIC_DRAW);

  let built = '';
  const build = (arms, twist) => {
    const key = `${arms}/${twist}`;
    if (key === built) return;
    built = key;
    const data = new Float32Array((CLOUDS + RING + MAX_STARS) * 5);
    const onArm = (r, spread) =>
      (Math.floor(random() * arms) / arms) * 6.283 + Math.log(r + 0.12) * twist + spread;
    for (let i = 0; i < CLOUDS + RING + MAX_STARS; i++) {
      const seed = random();
      let star;
      if (i < CLOUDS) {
        const r = 0.12 + random() * 0.75;
        star = [r, onArm(r, gauss() * 0.3), gauss() * 0.02, seed, 3];
      } else if (i < CLOUDS + RING) {
        star = [0.075 + 0.055 * random() ** 1.6, random() * 6.283, gauss() * 0.003, seed, 2];
      } else if (random() < 0.24) {
        star = [0.1 + random() ** 0.7 * 1.15, random() * 6.283, gauss() * 0.12, seed, 1];
      } else {
        const r = 0.09 + random() ** 1.25 * 0.98;
        star = [r, onArm(r, gauss() * (0.55 - r * 0.2)), gauss() * 0.07 * (1.25 - r), seed, 0];
      }
      data.set(star, i * 5);
    }
    gl.bindBuffer(gl.ARRAY_BUFFER, starBuffer);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
  };

  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);

  return {
    draw(s) {
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.clearColor(...s.ground, 1);
      gl.clear(gl.COLOR_BUFFER_BIT);
      const size = [canvas.width, canvas.height];

      gl.bindBuffer(gl.ARRAY_BUFFER, fieldBuffer);
      for (const pass of s.warp > 0.01 ? [lines, field] : [field]) {
        pass.use();
        pass.set('res', ...size);
        pass.set('mid', ...s.mid);
        pass.set('go', s.go);
        pass.set('warp', s.warp);
        pass.set('on', s.on);
        if (pass === field) pass.set('dpr', s.dpr);
        pass.set('c1', ...s.c1);
        const at = pass.attribute('a');
        gl.enableVertexAttribArray(at);
        gl.vertexAttribPointer(at, 4, gl.FLOAT, false, 0, 0);
        gl.drawArrays(pass === lines ? gl.LINES : gl.POINTS, 0, FIELD * 2);
      }

      const holeRadius = s.R * 0.06 * s.hole * s.birth;
      hole.use();
      hole.set('res', ...size);
      hole.set('mid', ...s.mid);
      hole.set('radius', Math.max(s.R * 0.035, holeRadius));
      hole.set('disc', s.hole > 0.05 ? 1 : 0);
      hole.set('on', s.on);
      hole.set('c1', ...s.c1);
      gl.drawArrays(gl.POINTS, 0, 1);

      build(s.arms, s.twist);
      gl.bindBuffer(gl.ARRAY_BUFFER, starBuffer);
      stars.use();
      stars.set('res', ...size);
      stars.set('hole', holeRadius);
      for (const name of ['mid', 'look', 'ptr', 'c1', 'c2']) stars.set(name, ...s[name]);
      for (const name of 't turn on incl roll R plus lens warp dpr birth'.split(' '))
        stars.set(name, s[name]);
      stars.set('waves[0]', s.waves);
      const a = stars.attribute('a'),
        k = stars.attribute('k');
      gl.enableVertexAttribArray(a);
      gl.enableVertexAttribArray(k);
      gl.vertexAttribPointer(a, 4, gl.FLOAT, false, 20, 0);
      gl.vertexAttribPointer(k, 1, gl.FLOAT, false, 20, 16);
      gl.drawArrays(gl.POINTS, 0, CLOUDS + (s.hole > 0.05 ? RING : 0) + s.stars);
      if (k > 0) gl.disableVertexAttribArray(k);
    },
    free: () => gl.getExtension('WEBGL_lose_context')?.loseContext(),
  };
}

/**
 * @returns {() => void} removes everything that was added
 */
export function startGalaxyEffects(settings) {
  const root = document.documentElement;
  const app = document.getElementById('app');
  const controller = new AbortController();
  const { signal } = controller;
  const back = document.createElement('canvas'),
    front = document.createElement('canvas'),
    rowFrame = document.createElement('div');
  back.id = 'cg-back';
  front.id = 'cg-front';
  rowFrame.id = 'cg-frame';
  document.body.prepend(back);
  document.body.append(rowFrame, front);

  let sky = null;
  try {
    sky = createSky(back);
  } catch (error) {
    console.warn('Crazy Galaxy: the background could not start:', error);
  }
  const f = front.getContext('2d');

  let w, h, dpr;
  const resize = () => {
    dpr = Math.min(devicePixelRatio || 1, 1.5);
    w = innerWidth;
    h = innerHeight;
    for (const canvas of [back, front]) {
      canvas.width = w * dpr;
      canvas.height = h * dpr;
    }
    f.setTransform(dpr, 0, 0, dpr, 0, 0);
  };
  resize();
  addEventListener('resize', resize, { signal });

  // Visitors who asked their system for less movement get a still sky
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  const still = () => calm.matches;

  let hue = settings.hue,
    applied = '';
  const applyStyles = () => {
    const values = {
      '--cg-hue': hue.toFixed(1),
      '--cg-hue2': ((settings.hue2 + hue - settings.hue) % 360).toFixed(1),
      '--cg-spark': `${settings.spark}s`,
      '--cg-spark-w': `${settings.sparkWidth}px`,
      '--cg-grow': settings.grow,
      '--cg-glow': settings.glow,
      '--cg-panel': `${settings.panel}%`,
      '--cg-sheen': settings.sheen,
    };
    const key = JSON.stringify(values) + still();
    if (key === applied) return;
    applied = key;
    for (const [name, value] of Object.entries(values)) root.style.setProperty(name, value);
    root.classList.toggle('cg-still', still());
  };
  applyStyles();

  // ----- State of the sky -----
  let energy = 0,
    boost = 0,
    warp = 1,
    birth = 0,
    turn = 0,
    go = 0,
    mouseX = 0,
    mouseY = 0,
    lookX = 0,
    lookY = 0,
    pointer = null,
    lit = null,
    rate = 0;
  const waves = [];
  const wave = (x, y, power) => {
    waves.push({ x, y, age: 0, power });
    if (waves.length > 5) waves.shift();
  };
  const middle = () => [w * settings.x, h * settings.y];
  const dialogOpen = () => document.querySelector('[role="dialog"]');

  // ----- Particles above the interface -----
  const parts = [];
  const add = p => {
    if (parts.length < 520) parts.push(p);
  };
  const tint = (l = 78) => `hsl(${random() < 0.6 ? hue : settings.hue2} 97% ${l + random() * 14}%)`;
  // Bursts out, then everything is drawn back into the point it came from
  const nova = (x, y, power = 1) => {
    power *= settings.nova;
    if (!power || still()) return;
    const n = Math.round(34 * Math.min(2.2, power));
    for (let i = 0; i < n; i++) {
      const angle = random() * 6.283,
        speed = (90 + random() * 300) * Math.sqrt(power);
      add({
        kind: 'nova',
        x,
        y,
        ox: x,
        oy: y,
        vx: Math.cos(angle) * speed,
        vy: Math.sin(angle) * speed,
        life: 1,
        decay: 0.75 + random() * 0.35,
        s: 1 + random() * 2.4,
        c: tint(),
        plus: i % 4 === 0,
      });
    }
    add({ kind: 'ring', x, y, life: 1, decay: 1.5, s: 105 * Math.sqrt(power), a: random() * 3 });
    add({ kind: 'core', x, y, life: 1, decay: 2.4, s: 34 * Math.sqrt(power) });
    wave(x, y, Math.min(1.6, power));
    boost = Math.min(1, boost + 0.4 * power);
  };

  const engage = () => {
    if (!still()) warp = Math.max(warp, settings.warp);
  };
  const bigBang = () => {
    birth = 0;
    warp = 1;
    nova(...middle(), 3);
  };
  let collapseTimer = 0;
  const collapse = (x = w * settings.x, y = h * settings.y) => {
    if (still() || app.classList.contains('cg-collapse')) return;
    app.style.setProperty('--cg-x', `${x}px`);
    app.style.setProperty('--cg-y', `${y}px`);
    app.classList.add('cg-collapse');
    unlight();
    collapseTimer = setTimeout(() => {
      nova(x, y, 3);
      warp = 1.2;
      collapseTimer = setTimeout(() => app.classList.remove('cg-collapse'), 1050);
    }, 1580);
  };

  // ----- The galaxy inside the button under the pointer -----
  const unlight = () => {
    lit?.querySelector(':scope > .cg-galaxy')?.remove();
    lit?.classList.remove('cg-lit');
    lit = null;
  };
  const light = button => {
    if (button === lit) return;
    unlight();
    if (!button || button.disabled || button.matches('[role="switch"], .absolute, .fixed, .sticky'))
      return;
    lit = button;
    button.classList.add('cg-lit');
    const inside = document.createElement('span');
    inside.className = 'cg-galaxy';
    inside.setAttribute('aria-hidden', 'true');
    const reach = Math.max(button.offsetWidth, 40) * 0.62;
    const ring = document.createElement('span');
    for (let i = 0; i < settings.buttonStars * Math.min(1, 0.3 + button.offsetWidth / 130); i++) {
      const star = document.createElement('i');
      star.style.cssText = `--r:${(0.12 + random() * 0.88) * reach};--t:${3 + random() * 9};--d:${random()};--o:${0.45 + random() * 0.55};--s:${1 + random() * Math.min(4, reach / 26)}`;
      ring.append(star);
    }
    inside.append(ring);
    button.append(inside);
  };

  // ----- Panels leaning towards the pointer -----
  let panel = null,
    row = null;
  const flatten = () => {
    panel?.classList.remove('cg-tilt');
    if (panel) panel.style.transform = '';
    panel?.querySelectorAll('.bg-popover.fixed').forEach(menu => (menu.style.translate = ''));
    panel = null;
  };

  addEventListener(
    'pointermove',
    event => {
      mouseX = event.clientX / w - 0.5;
      mouseY = event.clientY / h - 0.5;
      root.style.setProperty('--mx', event.clientX + 'px');
      root.style.setProperty('--my', event.clientY + 'px');
      if (event.pointerType === 'touch') return;
      pointer = { x: event.clientX, y: event.clientY };

      const under = selector => event.target.closest?.(selector) ?? null;
      light(under('#app button:not([data-list-row])'));
      row = under('#app tbody tr.group, #app [data-list-row]');
      const next =
        settings.lean && !still()
          ? (under('#app [role="dialog"] > div') ??
            under('#app .dm-wf-full') ??
            under('#app .app-rail') ??
            under('#app [data-tilt]') ??
            under('#app .bg-card:not(th, td, tr, button, header)'))
          : null;
      if (next !== panel) {
        flatten();
        panel = next;
        panel?.classList.add('cg-tilt');
      }
      if (panel) {
        const box = panel.getBoundingClientRect();
        const x = (event.clientX - box.left) / box.width - 0.5;
        const y = (event.clientY - box.top) / box.height - 0.5;
        // The larger the panel, the smaller the angle
        const angle = Math.min(9, 2600 / Math.max(box.width, box.height)) * settings.lean;
        panel.style.transform = `perspective(1100px) rotateX(${-y * angle}deg) rotateY(${x * angle}deg)`;
      }
    },
    { signal }
  );
  root.addEventListener(
    'pointerleave',
    () => {
      pointer = row = null;
      flatten();
      unlight();
    },
    { signal }
  );
  addEventListener(
    'pointerdown',
    event => {
      if (event.target.closest?.('[data-crazy-settings]')) return;
      nova(event.clientX, event.clientY, event.target.closest?.('button') ? 1 : 0.6);
    },
    { capture: true, signal }
  );
  addEventListener(
    'click',
    event => {
      if (event.target.closest?.('#app .app-rail nav button')) engage();
    },
    { capture: true, signal }
  );
  // Hidden: a double click on the logo opens the black hole
  addEventListener(
    'dblclick',
    event => {
      if (event.target.closest?.('#app header > div:has(> img)')) collapse();
    },
    { signal }
  );
  addEventListener(
    'input',
    event => {
      if (still() || event.target.closest?.('[data-crazy-settings]')) return;
      // Every change shakes the field
      const field = event.target;
      field.classList.remove('crazy-jolt');
      void field.offsetWidth;
      field.classList.add('crazy-jolt');
      if (!settings.nova) return;
      const box = field.getBoundingClientRect();
      for (let i = 0; i < 6; i++)
        add({
          kind: 'dust',
          x: box.left + random() * box.width,
          y: box.top + box.height / 2,
          vx: (random() - 0.5) * 160,
          vy: -60 - random() * 130,
          life: 1,
          decay: 1.5,
          s: 1 + random() * 2,
          c: tint(),
          plus: i % 3 === 0,
        });
    },
    { capture: true, signal }
  );

  // Then it goes back to its usual movement
  addEventListener(
    'animationend',
    event => {
      if (event.animationName.endsWith('-jolt')) event.target.classList.remove('crazy-jolt');
    },
    { signal }
  );

  // A changing figure flashes. A ratio passing a whole number is a supernova.
  const whole = new Map();
  const observer = new MutationObserver(list => {
    for (const { target } of list) {
      const cell = target.parentElement?.closest('td');
      if (!cell) continue;
      if (!cell.classList.contains('cg-flash')) {
        cell.classList.add('cg-flash');
        cell.addEventListener('animationend', () => cell.classList.remove('cg-flash'), {
          once: true,
        });
      }
      if (!/^\d+\.\d\d$/.test(cell.textContent.trim())) continue;
      const now = Math.floor(parseFloat(cell.textContent)),
        name = cell.parentElement.cells[1]?.textContent.trim();
      if (now > whole.get(name)) {
        const box = cell.getBoundingClientRect();
        nova(box.x + box.width / 2, box.y + box.height / 2, 2);
      }
      whole.set(name, now);
    }
  });
  observer.observe(app, { subtree: true, characterData: true });

  // Uploaded data leaves the table as stars that feed the galaxy
  const feeding = setInterval(() => {
    if (document.hidden || still()) return;
    applyStyles();
    let total = 0;
    const dialog = dialogOpen();
    for (const cell of document.querySelectorAll('#app tbody td.text-stat-upload')) {
      const m = cell.textContent.trim().match(/^([\d.]+) ([KM])B\/s/);
      if (!m) continue;
      const kb = +m[1] * (m[2] === 'M' ? 1024 : 1);
      total += kb;
      if (dialog || kb <= 0 || random() > settings.traffic * Math.min(0.16, 0.02 + kb / 9000))
        continue;
      const box = cell.getBoundingClientRect();
      if (box.right > w || box.top < 0 || box.top > h) continue;
      add({
        kind: 'feed',
        x: box.x + random() * box.width,
        y: box.y + box.height / 2,
        vx: 30 + random() * 120,
        vy: -120 - random() * 160,
        life: 1,
        decay: 0.42,
        s: 1.6 + random() * 1.4,
        c: tint(74),
      });
    }
    rate += (Math.min(1, total / 6000) - rate) * 0.3;
  }, 180);

  const sprite = (x, y, s) => {
    f.fillRect(x - s * 1.5, y - s * 0.3, s * 3, s * 0.6);
    f.fillRect(x - s * 0.3, y - s * 1.5, s * 0.6, s * 3);
  };
  const dot = (x, y, r) => {
    f.beginPath();
    f.arc(x, y, Math.max(0.1, r), 0, 6.283);
    f.fill();
  };

  const drawParts = dt => {
    const [mx, my] = middle();
    for (let i = parts.length - 1; i >= 0; i--) {
      const p = parts[i];
      p.life -= p.decay * dt;
      if (p.life <= 0) {
        parts.splice(i, 1);
        continue;
      }
      f.globalAlpha = Math.min(1, p.life * 1.6);
      if (p.kind === 'ring') {
        const k = 1 - p.life;
        for (const [flat, lean] of [
          [0.36, p.a],
          [0.8, p.a + 1.2],
        ]) {
          f.strokeStyle = `hsl(${hue} 97% 80%)`;
          f.lineWidth = 2.5 * p.life;
          f.beginPath();
          f.ellipse(p.x, p.y, k ** 0.5 * p.s, k ** 0.5 * p.s * flat, lean, 0, 6.283);
          f.stroke();
        }
        continue;
      }
      if (p.kind === 'core') {
        const glow = f.createRadialGradient(p.x, p.y, 0, p.x, p.y, p.s);
        glow.addColorStop(0, '#fff');
        glow.addColorStop(0.3, `hsl(${hue} 97% 78% / 0.6)`);
        glow.addColorStop(1, 'transparent');
        f.fillStyle = glow;
        dot(p.x, p.y, p.s);
        continue;
      }
      const x = p.x,
        y = p.y;
      if (p.kind === 'nova') {
        // Slows down, then falls back in a spiral
        const pull = Math.max(0, 0.72 - p.life) * 34;
        const dx = p.ox - p.x,
          dy = p.oy - p.y;
        p.vx += (dx * pull - dy * pull * 0.55 - p.vx * 3.4) * dt;
        p.vy += (dy * pull + dx * pull * 0.55 - p.vy * 3.4) * dt;
      } else if (p.kind === 'feed') {
        const dx = mx - p.x,
          dy = my - p.y,
          far = Math.hypot(dx, dy) || 1;
        p.vx += ((dx / far) * 620 - (dy / far) * 260 - p.vx * 1.1) * dt;
        p.vy += ((dy / far) * 620 + (dx / far) * 260 - p.vy * 1.1) * dt;
        if (far < 26) {
          boost = Math.min(1, boost + 0.03);
          p.life = 0;
        }
      } else if (p.kind === 'dust') p.vy += 220 * dt;
      p.x += p.vx * dt;
      p.y += p.vy * dt;
      if (p.kind === 'feed' || p.kind === 'comet') {
        const tail = p.kind === 'comet' ? 0.24 : 0.09;
        const line = f.createLinearGradient(x, y, x - p.vx * tail, y - p.vy * tail);
        line.addColorStop(0, p.c);
        line.addColorStop(1, 'transparent');
        f.strokeStyle = line;
        f.lineWidth = p.s;
        f.beginPath();
        f.moveTo(p.x, p.y);
        f.lineTo(x - p.vx * tail, y - p.vy * tail);
        f.stroke();
        f.fillStyle = '#fff';
        dot(p.x, p.y, p.s * 0.8);
        continue;
      }
      f.fillStyle = p.c;
      if (p.plus) sprite(p.x, p.y, p.s);
      else dot(p.x, p.y, p.s * Math.min(1, p.life + 0.3));
    }
    f.globalAlpha = 1;
  };

  // Moons around the pointer, on tilted orbits, with their trail
  let spot = null;
  const drawMoons = (t, dt) => {
    if (!pointer || !settings.moons) {
      spot = null;
      return;
    }
    spot ??= { ...pointer };
    spot.x += (pointer.x - spot.x) * Math.min(1, dt * 16);
    spot.y += (pointer.y - spot.y) * Math.min(1, dt * 16);
    for (let i = 0; i < settings.moons; i++) {
      const lean = (i * 3.1416) / settings.moons + 0.4,
        radius = 21 + i * 4,
        speed = 3.6 - i * 0.35;
      const at = time => {
        const a = time * speed + i * 2.1,
          u = Math.cos(a) * radius,
          v = Math.sin(a) * radius * 0.34;
        return [
          spot.x + u * Math.cos(lean) - v * Math.sin(lean),
          spot.y + u * Math.sin(lean) + v * Math.cos(lean),
          Math.sin(a),
        ];
      };
      for (let j = 9; j >= 0; j--) {
        const [x, y, z] = at(t - j * 0.028);
        f.globalAlpha = (1 - j / 10) * (0.62 + z * 0.38);
        f.fillStyle = j ? `hsl(${i % 2 ? settings.hue2 : hue} 97% 78%)` : '#fff';
        dot(x, y, (j ? 1.5 - j * 0.1 : 2.3) * (1 + z * 0.25));
      }
    }
    f.globalAlpha = 1;
  };

  const box = { x: 0, y: 0, w: 0, h: 0 };
  const placeFrame = dt => {
    const goal =
      row?.isConnected && !dialogOpen() && !app.classList.contains('cg-collapse')
        ? placeRow(row, 'cg-tilt')
        : null;
    if (goal) {
      const k = rowFrame.classList.contains('on') ? Math.min(1, dt * 22) : 1;
      for (const key in box) box[key] += (goal[key] - box[key]) * k;
      rowFrame.style.transform = `matrix(${goal.matrix}) translate(${box.x}px, ${box.y}px)`;
      // Place of the pointer along the row, for the light of the stylesheet
      if (pointer) root.style.setProperty('--cg-row-x', `${pointer.x - goal.x}px`);
      rowFrame.style.width = `${box.w}px`;
      rowFrame.style.height = `${box.h}px`;
    }
    rowFrame.classList.toggle('on', Boolean(goal));
  };

  let last = 0,
    raf = 0,
    cometIn = 3;
  const frame = now => {
    raf = requestAnimationFrame(frame);
    if (document.hidden) return;
    const dt = Math.min((now - last) / 1000 || 0, 0.05);
    last = now;
    const quiet = still(),
      t = quiet ? 0 : now / 1000;
    if (lit && !lit.isConnected) unlight();

    hue = settings.drift && !quiet ? (hue + settings.drift * dt) % 360 : settings.hue;
    const wanted = Math.min(
      1.15,
      settings.rest + (lit ? 1 - settings.rest : 0) + rate * 0.3 + boost
    );
    energy += (wanted - energy) * Math.min(1, dt * 7);
    boost = Math.max(0, boost - dt * 0.8);
    warp = Math.max(0, warp - dt * (0.35 + warp * 1.5));
    birth = quiet ? 1 : birth + (1 - birth) * Math.min(1, dt * 1.7);
    if (quiet) warp = 0;
    else {
      turn += dt * 0.07 * settings.spin * (0.5 + energy + warp * 9);
      go = (go + dt * (0.006 + warp * 0.55)) % 1;
    }
    const ease = Math.min(1, dt * 3.5);
    lookX += (mouseX * 0.5 * settings.parallax - lookX) * ease;
    lookY += (mouseY * 0.42 * settings.parallax - lookY) * ease;

    const list = new Float32Array(20);
    for (let i = 0; i < 5; i++) list.set([0, 0, 9, 0], i * 4);
    waves.forEach((v, i) => {
      v.age += dt;
      list.set([v.x * dpr, v.y * dpr, v.age, v.power], i * 4);
    });
    while (waves[0]?.age > 1.7) waves.shift();

    const [mx, my] = middle();
    const on = Math.min(1, energy);
    sky?.draw({
      mid: [(mx - lookX * 60) * dpr, (my - lookY * 60) * dpr],
      look: [lookX, lookY],
      ptr: pointer ? [pointer.x * dpr, pointer.y * dpr] : [-9999, -9999],
      t,
      turn,
      go,
      on,
      warp: Math.min(1.4, warp),
      birth,
      dpr,
      incl: ((90 - settings.tilt) * Math.PI) / 180,
      roll: (settings.roll * Math.PI) / 180,
      R: Math.max(w * 0.56, h * 0.75) * settings.size * dpr,
      hole: settings.hole,
      plus: settings.plus,
      lens: quiet ? 0 : settings.lens,
      stars: Math.min(MAX_STARS, settings.stars),
      arms: settings.arms,
      twist: settings.twist,
      waves: list,
      c1: hsl(hue, 0.97, 0.7),
      c2: hsl((settings.hue2 + hue - settings.hue + 360) % 360, 0.95, 0.68),
      // Same rule as the page around the button: no color asleep, all of it awake
      ground: hsl(hue, on * 0.9, 0.035 + on * 0.018),
    });

    f.clearRect(0, 0, w, h);
    placeFrame(dt);
    // A tilted window becomes the origin of the fixed menus inside it: put them back where
    // their inline position says they should be
    for (const menu of panel?.querySelectorAll('.bg-popover.fixed') ?? []) {
      const { left, top, bottom } = menu.style;
      const seen = menu.getBoundingClientRect();
      const [x, y] = menu.style.translate.split(' ').map(v => parseFloat(v) || 0);
      const goal = top ? parseFloat(top) : innerHeight - parseFloat(bottom) - seen.height;
      menu.style.translate = `${x + parseFloat(left) - seen.left}px ${(y || 0) + goal - seen.top}px`;
    }
    if (quiet) return;
    cometIn -= dt * settings.comets;
    if (settings.comets && cometIn < 0) {
      cometIn = 2 + random() * 6;
      const side = random() < 0.5 ? 1 : -1;
      if (!dialogOpen())
        add({
          kind: 'comet',
          x: side > 0 ? -60 : w + 60,
          y: random() * h * 0.7,
          vx: side * (520 + random() * 420),
          vy: 90 + random() * 220,
          life: 1,
          decay: 0.45,
          s: 2.2,
          c: tint(80),
        });
    }
    drawParts(dt);
    drawMoons(t, dt);
    uncoverBars(f);
  };
  raf = requestAnimationFrame(frame);

  const stop = () => {
    controller.abort();
    observer.disconnect();
    clearInterval(feeding);
    clearTimeout(collapseTimer);
    cancelAnimationFrame(raf);
    flatten();
    unlight();
    sky?.free();
    back.remove();
    front.remove();
    rowFrame.remove();
    app.classList.remove('cg-collapse');
    root.classList.remove('cg-still');
    for (const name of [...root.style])
      if (name.startsWith('--cg-') || name === '--mx' || name === '--my')
        root.style.removeProperty(name);
  };
  // The buttons of the settings panel
  return Object.assign(stop, { bigBang, engage, collapse: () => collapse() });
}
