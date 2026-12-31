/**
 * What the themes of the elements (water, fire, wind, ice, electricity, nature) add to crazyKit.js:
 * a picture painted by a shader behind the interface, a canvas in the hovered button, shock waves.
 * The styles they share are in crazyElements.css.
 */
import { glProgram, hsl, startKit } from './crazyKit.js';
import { createScene } from './crazyScene.js';

export const between = (a, b) => a + Math.random() * (b - a);
export const clamp = (v, a = 0, b = 1) => Math.max(a, Math.min(b, v));

const SCREEN = `
attribute vec2 a;
void main() { gl_Position = vec4(a, 0., 1.); }`;

// Available to every picture. `s` is the pixel from the upper left corner, moved by the shock
// waves; `p` is the same in screen heights.
const COMMON = `
precision highp float;
uniform vec2 res, ptr;
uniform float t, px, view, awake, light;
uniform vec3 c1, c2;
uniform vec4 waves[5]; // x, y, age, power
float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
vec2 hash2(vec2 p) { return vec2(hash(p), hash(p + 17.7)); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f);
  return mix(mix(hash(i), hash(i + vec2(1., 0.)), f.x), mix(hash(i + vec2(0., 1.)), hash(i + 1.), f.x), f.y);
}
float fbm(vec2 p) {
  float v = 0., a = .5;
  for (int i = 0; i < 4; i++) { v += a * noise(p); p = p * 2.03 + 7.1; a *= .5; }
  return v;
}
vec3 picture(vec2 s, vec2 p, float shock, float near);
void main() {
  vec2 s = vec2(gl_FragCoord.x, res.y - gl_FragCoord.y);
  float shock = 0.;
  vec2 q = s;
  for (int i = 0; i < 5; i++) {
    vec2 d = s - waves[i].xy;
    float l = length(d) + .01, g = (l - waves[i].z * 620. * px) / (70. * px);
    float w = exp(-g * g) * max(0., 1. - waves[i].z / 1.8) * waves[i].w;
    q -= d / l * w * 30. * px * sin(g * 2.);
    shock += w;
  }
  vec2 toPointer = (s - ptr) / px;
  float near = exp(-dot(toPointer, toPointer) / 45000.);
  gl_FragColor = vec4(max(vec3(0.), picture(q, q / res.y, shock, near)), 1.);
}
`;

function createPicture(canvas, fragment) {
  const gl = canvas.getContext('webgl', { alpha: false, antialias: false, depth: false });
  if (!gl) return null;
  const program = glProgram(gl, SCREEN, COMMON + fragment);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const place = program.attribute('a');
  gl.enableVertexAttribArray(place);
  gl.vertexAttribPointer(place, 2, gl.FLOAT, false, 0, 0);
  program.use();
  return {
    draw(values) {
      gl.viewport(0, 0, canvas.width, canvas.height);
      for (const [name, value] of Object.entries(values))
        if (value.length === 20) program.set(`${name}[0]`, value);
        else program.set(name, ...[value].flat());
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    free: () => gl.getExtension('WEBGL_lose_context')?.loseContext(),
  };
}

/**
 * @param {object} settings read at every frame. Every element has: hue, hue2, panel, light, grow, lean
 * @param {(kit: object) => object} make returns the handlers of crazyKit.js, plus:
 *   fragment, the shader of the picture, and uniforms(), its own values
 *   scenery, only for a painted landscape, see crazyScene.js
 *   button(g, w, h, t, age), draws in the hovered button
 *   paint(g, dt, t), draws above the interface
 *   styles(), values for the stylesheet
 *   actions, the methods of the settings panel
 */
export function startElement(settings, make) {
  const lights = new Map(),
    waves = [],
    timers = new Set();
  let picture = null,
    inside = null;

  const theme = {
    id: 'cx',
    lean: () => settings.lean,
    /** Painted landscapes are sharp, but not beyond what a graphics card fills with ease. */
    get scale() {
      if (!element.scenery) return element.scale ?? 1;
      return Math.min(1, Math.sqrt(2.8e6 / (kit.w * kit.h * kit.dpr ** 2)));
    },
    inside(button) {
      const canvas = document.createElement('canvas');
      const w = button.offsetWidth,
        h = button.offsetHeight;
      canvas.className = 'cx-inside';
      canvas.width = w * 2;
      canvas.height = h * 2;
      const g = canvas.getContext('2d');
      g.scale(2, 2);
      inside = { button, g, w, h, age: 0 };
      return canvas;
    },
    draw(k, dt, t) {
      k.styles({
        hue: settings.hue,
        hue2: settings.hue2,
        panel: `${settings.panel}%`,
        grow: settings.grow,
        ...element.styles?.(),
      });
      const still = k.still();
      k.floor = document.querySelector('#app footer')?.getBoundingClientRect().top ?? k.h;
      if (!(k.floor > k.h * 0.6)) k.floor = k.h - 30;
      k.dim = k.dialog() ? 0.3 : 1;
      k.boost = Math.max(0, k.boost - dt * 0.7);
      const wanted = Math.min(1, (k.lit ? 0.6 : 0) + k.rate * 0.4 + k.boost);
      k.awake += (wanted - k.awake) * Math.min(1, dt * 6);
      const goal = Math.min(3, k.view) / 3;
      k.level = still ? goal : k.level + (goal - k.level) * Math.min(1, dt * 2.6);

      const px = k.back.width / k.w;
      const list = new Float32Array(20);
      for (let i = 0; i < 5; i++) list.set([0, 0, 9, 0], i * 4);
      waves.forEach((v, i) => {
        v.age += dt;
        list.set([v.x * px, v.y * px, v.age, v.power], i * 4);
      });
      while (waves[0]?.age > 1.8) waves.shift();
      const at = k.pointer ?? { x: -9999, y: -9999 };
      const values = {
        res: [k.back.width, k.back.height],
        ptr: [at.x * px, at.y * px],
        t: still ? 20 : t % 3600,
        px,
        view: k.level,
        awake: k.awake,
        light: settings.light,
        c1: hsl(settings.hue, 0.85, 0.55),
        c2: hsl(settings.hue2, 0.85, 0.6),
        waves: list,
        ...element.uniforms?.(),
      };
      picture?.draw(values, dt);
      if (still) return;
      if (inside && inside.button === k.lit) {
        inside.age += dt;
        inside.g.clearRect(0, 0, inside.w, inside.h);
        inside.g.globalAlpha = 1;
        element.button(inside.g, inside.w, inside.h, t, inside.age);
      }
      k.g.globalAlpha = 1;
      k.g.globalCompositeOperation = 'source-over';
      k.g.lineCap = k.g.lineJoin = 'round';
      element.paint(k.g, dt, t);
    },
  };
  const kit = startKit(theme);
  Object.assign(kit, {
    level: 0,
    awake: 0,
    boost: 0,
    floor: innerHeight,
    dim: 1,
    /** A soft light. One picture is kept per hue: much faster than a blur. */
    glow(g, x, y, r, hue, alpha) {
      const key = Math.round((((hue % 360) + 360) % 360) / 6);
      let light = lights.get(key);
      if (!light) {
        light = document.createElement('canvas');
        light.width = light.height = 64;
        const l = light.getContext('2d');
        const fill = l.createRadialGradient(32, 32, 0, 32, 32, 32);
        fill.addColorStop(0, `hsl(${key * 6} 100% 94%)`);
        fill.addColorStop(0.12, `hsl(${key * 6} 100% 78% / 0.9)`);
        fill.addColorStop(0.4, `hsl(${key * 6} 95% 60% / 0.24)`);
        fill.addColorStop(1, `hsl(${key * 6} 95% 55% / 0)`);
        l.fillStyle = fill;
        l.fillRect(0, 0, 64, 64);
        lights.set(key, light);
      }
      g.globalCompositeOperation = 'lighter';
      g.globalAlpha = clamp(alpha) * kit.dim;
      g.drawImage(light, x - r, y - r, r * 2, r * 2);
      g.globalAlpha = kit.dim;
      g.globalCompositeOperation = 'source-over';
    },
    /** A shock wave through the picture behind the interface. */
    wave(x, y, power = 1) {
      waves.push({ x, y, age: 0, power: Math.min(2.4, power) });
      if (waves.length > 5) waves.shift();
      kit.boost = Math.min(1, kit.boost + 0.4 * power);
    },
    /** Like setTimeout, forgotten when the theme stops. */
    after(ms, action) {
      const timer = setTimeout(() => {
        timers.delete(timer);
        action();
      }, ms);
      timers.add(timer);
    },
    /** Moves every part of the interface: frames(index) returns the keyframes of one of them. */
    scatter(frames, duration, spread = 0) {
      const pieces = document.querySelectorAll(
        '#app header, #app footer, #app .app-rail nav button, #app .app-rail > *:not(nav), #app tbody tr.group, #app thead, #app main .bg-card'
      );
      pieces.forEach((piece, i) =>
        piece.animate(frames(i), { duration, delay: between(0, spread), fill: 'backwards' })
      );
    },
  });
  const element = make(kit);
  // The handlers of the kit; what is above keeps the priority
  for (const [name, value] of Object.entries(element)) theme[name] ??= value;

  try {
    picture = element.scenery
      ? createScene(kit.back, { vertex: SCREEN, common: COMMON, ...element })
      : createPicture(kit.back, element.fragment);
  } catch (error) {
    console.warn('Crazy theme: the background could not start:', error);
  }
  kit.start();

  const stop = () => {
    kit.stop();
    timers.forEach(clearTimeout);
    element.stop?.();
    picture?.free();
  };
  return Object.assign(stop, element.actions);
}
