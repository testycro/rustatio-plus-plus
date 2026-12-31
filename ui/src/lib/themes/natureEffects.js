/**
 * Effects of the Crazy Nature theme: an enchanted clearing, the quiet one of the family. The moon
 * rises from one view to the next, a meadow sways at the bottom, fireflies gather around a pointer at
 * rest. Nothing shakes here: everything opens, drifts and fades.
 * The styles are in nature.css. Loaded by themeStore only while the theme is selected.
 */
import { between, clamp, startElement } from './crazyElement.js';

const CLEARING = `
uniform float mist, rays, moon, drift, breeze;
// Height of a row of fir trees
float firs(float x, float w, float seed) {
  float v = 0.;
  for (int i = 0; i < 2; i++) {
    float u = x / w + float(i) * .5, q = abs(fract(u) - .5);
    float k = 1. - q * 3.1;
    k -= .09 * fract(k * 8.);
    v = max(v, k * (.45 + .55 * hash(vec2(floor(u), seed + float(i) * 9.))));
  }
  return max(0., v);
}
vec3 picture(vec2 s, vec2 p, float shock, float near) {
  float wide = res.x / res.y;
  vec3 high = c1 * .05 + vec3(.035, .04, .13);
  vec3 low = c1 * .24 + vec3(.05, .1, .19) + c2 * .2 * (1. - view * .75);
  float shore = .8;
  // Below the shore, the pond mirrors what is above
  float depth = max(0., p.y - shore);
  vec2 q = p;
  if (depth > 0.) {
    q.y = shore - depth * 1.5;
    q.x += (noise(vec2(p.x * 5., p.y * 80. - t * .7)) - .5) * (.012 + depth * .12);
  }
  vec3 c = mix(high, low, smoothstep(-.05, .75, q.y));

  vec2 g = q * 30., cell = floor(g), f = fract(g) - .2 - .6 * hash2(cell);
  c += step(.84, hash(cell)) * exp(-dot(f, f) * 300.) * smoothstep(.55, .1, q.y)
    * (.45 + .4 * sin(t * .9 + hash(cell) * 50.));

  vec2 m = q - vec2(wide * .76 - drift * .01, .36 - view * .16);
  float far = length(m), r = .07 * moon;
  vec3 pale = mix(vec3(1., .97, .88), c2, .18);
  c += pale * (exp(-far * 3.2) * .24 + exp(-far * 11.) * .3) * min(1., moon);
  float disc = smoothstep(r + .002, r - .002, far) * step(.01, moon);
  c = mix(c, pale * (1.5 - .75 * smoothstep(.4, .68, fbm(m * 30. / max(.3, moon) + 3.))), disc);

  // Hills covered with firs, the mist lies between them
  for (int i = 0; i < 4; i++) {
    float n = float(i), k = n / 3.;
    float x = q.x + drift * (.01 + .03 * k) + n * 3.7;
    float ridge = .56 + k * .2 - (noise(vec2(x * (1.3 + k), n)) - .3) * .16;
    float top = ridge - firs(x, .06 + .055 * k, n) * (.07 + .13 * k);
    float in_ = smoothstep(top - .0015, top + .003, q.y);
    vec3 tone = mix(low * .72, c1 * .05 + vec3(.004, .014, .018), .25 + k * .75);
    c = mix(c, tone, in_);
    float veil = fbm(vec2(q.x * 2.2 - t * .018 * (1. + breeze) * (1. + k) + n * 5., q.y * 7. + n));
    float lies = exp(-pow((q.y - ridge - .05) * 11., 2.));
    c = mix(c, low * 1.15 + pale * .07, clamp(veil * 1.5 - .25, 0., 1.) * lies * mist * (1. - k * .35));
  }

  // Moonbeams through the branches
  float angle = atan(m.x, m.y + .12);
  float beam = smoothstep(.42, .8, fbm(vec2(angle * 7., t * .03)));
  c += pale * beam * exp(-far * 1.5) * smoothstep(-.1, .25, m.y) * rays * .42;

  if (depth > 0.) {
    c = c * .62 + c1 * .02;
    // The moon breaks into flakes on the water, and each click makes it ripple
    float path = exp(-pow((p.x - wide * .76) * (7. - depth * 12.), 2.));
    c += pale * path * smoothstep(.62, .9, noise(vec2(p.x * 26., p.y * 130. - t * 1.1))) * .5 * min(1., moon);
    c += low * exp(-depth * 60.) * .12;
  }
  c += pale * abs(shock) * .07;

  // Leaves of the great trees, in the upper corners
  vec2 side = vec2(min(p.x, wide - p.x) + sin(t * .5 + p.y * 7.) * .004 * breeze, p.y);
  float leaves = fbm(side * 9. + 4.) * .5 + noise(side * vec2(70., 48.)) * .2 + noise(side.yx * 95.) * .1;
  float shade = smoothstep(.0, .05, leaves - .14 - side.x * 1.5 - side.y * .55);
  c = mix(c, c1 * .045 + vec3(.005, .014, .018), shade * .92);

  c += (c2 * .6 + c1 * .4) * near * (.06 + .1 * awake);
  c *= .25 + light * .95 + awake * .12;
  return c / (1. + max(vec3(0.), c - .7));
}`;

const TAU = Math.PI * 2;
/** Slows down towards the end. */
const ease = v => 1 - (1 - clamp(v)) ** 3;

/** @param {object} settings see crazySettings/nature.js, read at every frame */
export function startNatureEffects(settings) {
  return startElement(settings, kit => {
    const flies = [],
      petals = [],
      blooms = [],
      dust = [],
      butterflies = [],
      wreaths = [];
    let gust = 0,
      gustAt = 0,
      drift = 0,
      rested = 0;

    // ----- Lights: one picture per hue, much faster than a blur -----
    const lights = new Map();
    const glow = (g, x, y, r, hue, alpha) => {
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
    };

    /** Gold, pink, lilac and sky blue with the default hue. */
    const TINTS = [0, 278, 218, 152];
    const tint = () => TINTS[(Math.random() * TINTS.length) | 0];

    /** Push of the breeze at a point, around -1 to 1 for the default strength. */
    const breeze = (x, t) => {
      const passing = Math.exp(-(((x - gustAt) / 260) ** 2)) * gust * 2.6;
      return (
        settings.breeze *
          (0.6 * Math.sin(x * 0.005 - t * 0.75) + 0.35 * Math.sin(x * 0.013 - t * 1.2)) +
        passing
      );
    };

    /** A flower seen from the front; `open` goes from 0 (bud) to 1. */
    const flower = (g, x, y, r, hue, open, turn = 0, count = 5) => {
      if (open <= 0) return;
      g.save();
      g.translate(x, y);
      g.rotate(turn);
      const long = r * (0.45 + 0.55 * open),
        wide = r * 0.42 * open + r * 0.08;
      for (let i = 0; i < count; i++) {
        g.rotate(TAU / count);
        g.fillStyle = `hsl(${hue} 80% ${i % 2 ? 78 : 83}%)`;
        g.beginPath();
        g.moveTo(0, 0);
        g.bezierCurveTo(wide, -long * 0.3, wide, -long, 0, -long);
        g.bezierCurveTo(-wide, -long, -wide, -long * 0.3, 0, 0);
        g.fill();
      }
      g.fillStyle = `hsl(${settings.hue2} 95% 68%)`;
      g.beginPath();
      g.arc(0, 0, r * 0.2, 0, TAU);
      g.fill();
      g.restore();
    };
    const leaf = (g, x, y, a, long, color) => {
      const cx = Math.cos(a) * long,
        cy = Math.sin(a) * long;
      g.fillStyle = color;
      g.beginPath();
      g.moveTo(x, y);
      g.quadraticCurveTo(x + cx * 0.5 - cy * 0.42, y + cy * 0.5 + cx * 0.42, x + cx, y + cy);
      g.quadraticCurveTo(x + cx * 0.5 + cy * 0.42, y + cy * 0.5 - cx * 0.42, x, y);
      g.fill();
    };

    // ----- The meadow -----
    let blades = [],
      plants = [],
      sown = '';
    const sow = () => {
      const key = `${kit.w} ${settings.flowers} ${settings.meadow > 0}`;
      if (key === sown) return;
      sown = key;
      blades = [];
      plants = [];
      if (!settings.meadow) return;
      for (let x = -6; x < kit.w + 6; x += between(4, 8))
        blades.push({
          x,
          h: between(0.35, 1) ** 1.3,
          lean: between(-0.35, 0.35),
          tone: blades.length % 3,
        });
      const count = Math.round((kit.w / 58) * settings.flowers);
      for (let i = 0; i < count; i++) {
        const pick = Math.random();
        plants.push({
          x: ((i + Math.random()) / count) * kit.w,
          h: between(0.55, 1.15),
          kind: pick < 0.4 ? 'flower' : pick < 0.62 ? 'bells' : pick < 0.82 ? 'mushroom' : 'fern',
          tint: tint(),
          open: 0.5,
          seed: Math.random() * 9,
        });
      }
    };
    /** The pointer gently parts the grass. */
    const parting = (x, y) => {
      if (!kit.pointer) return 0;
      const dx = x - kit.pointer.x,
        dy = y - kit.pointer.y;
      return Math.exp(-(dx * dx) / 3200 - (dy * dy) / 9000) * Math.sign(dx || 1) * 1.6;
    };
    const drawBlades = (g, t, tone) => {
      const high = settings.meadow,
        floor = kit.floor + 2;
      g.fillStyle = `hsl(${settings.hue - 22 + tone * 9} ${46 + tone * 4}% ${13 + tone * 7}%)`;
      g.beginPath();
      for (const b of blades) {
        if (b.tone !== tone) continue;
        const h = b.h * high * (1 - tone * 0.16),
          push = (breeze(b.x, t) * 0.24 + b.lean + parting(b.x, floor - h * 0.6)) * h;
        g.moveTo(b.x - 1.7, floor);
        g.quadraticCurveTo(b.x - 0.6, floor - h * 0.6, b.x + push, floor - h);
        g.quadraticCurveTo(b.x + 1.4, floor - h * 0.5, b.x + 1.7, floor);
      }
      g.fill();
    };
    const drawPlant = (g, p, dt, t) => {
      const floor = kit.floor + 2,
        h = p.h * settings.meadow * (p.kind === 'mushroom' ? 0.62 : 1.12),
        push = (breeze(p.x + 20, t) * 0.2 + parting(p.x, floor - h) * 0.5) * h,
        x = p.x + (p.kind === 'mushroom' ? push * 0.08 : push),
        y = floor - h,
        size = clamp(settings.meadow / 46, 0.35, 1.7);
      // Flowers open when the pointer comes close
      const close = kit.pointer
        ? Math.exp(-(((kit.pointer.x - x) / 150) ** 2) - ((kit.pointer.y - y) / 170) ** 2)
        : 0;
      p.open += (0.5 + 0.5 * close - p.open) * Math.min(1, dt * 2);
      const hue = settings.hue2 + p.tint;
      if (p.kind === 'mushroom') {
        const r = 8 * size * p.h,
          shine = 0.28 + 0.12 * Math.sin(t * 0.9 + p.seed) + p.open * 0.35;
        glow(g, x, y + r * 0.3, r * 4, hue, shine);
        g.fillStyle = `hsl(${hue} 30% 82%)`;
        g.beginPath();
        g.moveTo(x - r * 0.2, y);
        g.quadraticCurveTo(p.x - r * 0.1, floor - h * 0.4, p.x - r * 0.34, floor);
        g.lineTo(p.x + r * 0.34, floor);
        g.quadraticCurveTo(p.x + r * 0.1, floor - h * 0.4, x + r * 0.2, y);
        g.fill();
        g.fillStyle = `hsl(${hue} 72% ${52 + p.open * 14}%)`;
        g.beginPath();
        g.moveTo(x - r, y + r * 0.25);
        g.bezierCurveTo(x - r, y - r * 1.1, x + r, y - r * 1.1, x + r, y + r * 0.25);
        g.quadraticCurveTo(x, y + r * 0.55, x - r, y + r * 0.25);
        g.fill();
        g.fillStyle = '#ffffffd0';
        for (const [a, b, c] of [
          [-0.45, -0.12, 0.13],
          [0.12, -0.42, 0.16],
          [0.55, -0.02, 0.1],
        ]) {
          g.beginPath();
          g.arc(x + a * r, y + b * r, c * r, 0, TAU);
          g.fill();
        }
        return;
      }
      g.strokeStyle = `hsl(${settings.hue - 24} 42% 34%)`;
      g.lineWidth = 1.5;
      g.beginPath();
      g.moveTo(p.x, floor);
      g.quadraticCurveTo(p.x, floor - h * 0.6, x, y);
      g.stroke();
      if (p.kind === 'fern') {
        const green = `hsl(${settings.hue - 16} 46% 32%)`;
        for (let i = 1; i < 8; i++) {
          const k = i / 8,
            fx = p.x + (x - p.x) * k * k,
            fy = floor - h * k,
            long = (1 - k) * 15 * size + 3;
          leaf(g, fx, fy, -0.5, long, green);
          leaf(g, fx, fy, Math.PI + 0.5, long, green);
        }
      } else if (p.kind === 'bells') {
        for (let i = 0; i < 4; i++) {
          const k = 1 - i * 0.17,
            side = i % 2 ? 1 : -1,
            bx = p.x + (x - p.x) * k * k + side * 4.5 * size,
            by = floor - h * k + 2,
            r = (2.6 + i * 0.35) * size * (0.75 + 0.4 * p.open);
          g.fillStyle = `hsl(${hue} 68% 74%)`;
          g.beginPath();
          g.moveTo(bx, by - r * 0.6);
          g.quadraticCurveTo(bx + r, by, bx + r * 1.15, by + r * 1.7);
          g.lineTo(bx, by + r * 1.25);
          g.lineTo(bx - r * 1.15, by + r * 1.7);
          g.quadraticCurveTo(bx - r, by, bx, by - r * 0.6);
          g.fill();
        }
      } else {
        if (p.open > 0.6) glow(g, x, y, 26 * size, hue, (p.open - 0.6) * 0.9);
        flower(g, x, y, 8.5 * size, hue, p.open, p.seed + push * 0.02, 6);
      }
    };

    // ----- The hedgehog: asleep, unless the pointer comes to see it -----
    const hedgehog = { x: 0, goal: 0, side: -1, awake: 0, up: 0, step: 0 };
    const rouse = () => {
      hedgehog.up = 5;
      hedgehog.goal = kit.w * (hedgehog.x > kit.w / 2 ? between(0.12, 0.36) : between(0.6, 0.86));
    };
    const drawHedgehog = (g, dt, t) => {
      const h = hedgehog,
        size = settings.hedgehog;
      if (!size) return;
      if (!h.x) h.x = h.goal = kit.w * 0.7;
      h.goal = clamp(h.goal, 30, kit.w - 30);
      const close =
        kit.pointer && Math.hypot(kit.pointer.x - h.x, kit.pointer.y - kit.floor + 12) < 70 * size;
      if (close) h.up = Math.max(h.up, 1.6);
      h.up = Math.max(0, h.up - dt);
      const away = h.goal - h.x,
        walks = Math.abs(away) > 2;
      if (walks) h.up = Math.max(h.up, 1);
      h.awake += ((h.up ? 1 : 0) - h.awake) * Math.min(1, dt * 2.5);
      if (walks && h.awake > 0.7) {
        h.side = Math.sign(away);
        h.x += h.side * Math.min(Math.abs(away), 42 * dt);
        h.step += dt * 11;
      } else if (close && !walks) h.side = kit.pointer.x < h.x ? -1 : 1;
      const breath = Math.sin(t * 1.5) * 0.035 * (1 - h.awake);

      g.save();
      g.translate(h.x, kit.floor + 1 - (walks ? Math.abs(Math.sin(h.step)) * 1.4 : 0));
      g.scale(h.side * size, size * (1 + breath));
      if (h.awake > 0.3) {
        g.strokeStyle = '#6d4d38';
        g.lineWidth = 3;
        g.beginPath();
        for (const [i, foot] of [-8, 5].entries()) {
          g.moveTo(foot, -4);
          g.lineTo(foot + (walks ? Math.sin(h.step + i * 3) * 3 : 0), 0);
        }
        g.stroke();
      }
      // Muzzle, tucked in while it sleeps
      const nose = 17 + h.awake * 6;
      g.fillStyle = '#e8c9a2';
      g.beginPath();
      g.moveTo(5, -14);
      g.quadraticCurveTo(15, -13, nose, -5.5);
      g.quadraticCurveTo(14, 0, 3, -1);
      g.fill();
      g.fillStyle = '#2b1b16';
      g.beginPath();
      g.arc(nose, -5.8, 1.7, 0, TAU);
      g.fill();
      // Spines
      g.fillStyle = '#5a4033';
      g.beginPath();
      g.moveTo(9, -1);
      for (let i = 0; i <= 22; i++) {
        const a = -0.35 - (i / 22) * (Math.PI - 0.35),
          r = i % 2 ? 1.17 : 0.98;
        g.lineTo(-3 + Math.cos(a) * 14 * r, -1 + Math.sin(a) * 17 * r);
      }
      g.lineTo(-16, 0);
      g.fill();
      g.strokeStyle = '#a98769';
      g.lineWidth = 1;
      g.beginPath();
      for (let i = 0; i < 11; i++) {
        const a = -0.6 - ((i * 0.618) % 1) * 2.2,
          r = 0.45 + ((i * 0.37) % 0.45);
        const sx = -3 + Math.cos(a) * 14 * r,
          sy = -1 + Math.sin(a) * 17 * r;
        g.moveTo(sx, sy);
        g.lineTo(sx + Math.cos(a) * 3.6, sy + Math.sin(a) * 3.6);
      }
      g.stroke();
      // A daisy fell on its back
      flower(g, -6, -17, 4.6, settings.hue2 + 278, 1, 0.4, 6);
      g.strokeStyle = g.fillStyle = '#2b1b16';
      g.lineWidth = 1.2;
      g.beginPath();
      if (h.awake > 0.5) {
        g.arc(13, -8.5, 1.5, 0, TAU);
        g.fill();
      } else {
        g.arc(12, -8, 1.8, 0.2, Math.PI - 0.2);
        g.stroke();
      }
      g.restore();
      if (h.awake < 0.4) {
        g.fillStyle = '#ffffff';
        for (let i = 0; i < 3; i++) {
          const k = (t * 0.22 + i / 3) % 1;
          g.globalAlpha = Math.sin(k * Math.PI) * 0.7 * kit.dim;
          g.font = `${(7 + k * 7) * size}px sans-serif`;
          g.fillText(
            'z',
            h.x + h.side * (16 + k * 12) * size + Math.sin(k * 6) * 3,
            kit.floor - (16 + k * 32) * size
          );
        }
        g.globalAlpha = kit.dim;
      }
    };

    // ----- Everything that drifts -----
    const petal = (extra = {}) => ({
      x: Math.random() * kit.w,
      y: Math.random() * kit.floor,
      a: Math.random() * TAU,
      flip: Math.random() * TAU,
      s: between(0.7, 1.35),
      tint: between(-26, 18),
      fall: between(14, 27),
      side: 0,
      ...extra,
    });
    const spark = (x, y, hue, power = 1) => {
      if (dust.length > 420) dust.shift();
      dust.push({
        x,
        y,
        vx: between(-26, 26) * power,
        vy: between(-30, 14) * power,
        r: between(3, 7),
        hue,
        age: 0,
        long: between(0.9, 2.1),
      });
    };
    const open = (x, y, size, delay = 0) => {
      if (!size) return;
      blooms.push({
        x,
        y,
        r: 21 * size ** 0.7,
        tint: tint(),
        age: -delay,
        turn: Math.random() * TAU,
        count: 6 + ((Math.random() * 3) | 0),
      });
      if (blooms.length > 40) blooms.shift();
    };
    const drawBlooms = (g, dt) => {
      for (let i = blooms.length - 1; i >= 0; i--) {
        const b = blooms[i];
        b.age += dt;
        if (b.age < 0) continue;
        if (b.age > 2) {
          for (let n = 0; n < 9; n++) {
            const a = (n / 9) * TAU;
            spark(
              b.x + Math.cos(a) * b.r * 0.6,
              b.y + Math.sin(a) * b.r * 0.6,
              settings.hue2 + b.tint,
              0.8
            );
          }
          blooms.splice(i, 1);
          continue;
        }
        const k = ease(b.age / 1.1),
          fade = clamp((2 - b.age) / 0.6),
          hue = settings.hue2 + b.tint;
        glow(g, b.x, b.y, b.r * 3 * k, hue, 0.55 * fade);
        g.globalAlpha = fade * 0.9 * kit.dim;
        const r = b.r * (0.25 + 0.75 * k),
          turn = b.turn + b.age * 0.22;
        flower(g, b.x, b.y, r, hue, k, turn, b.count);
        flower(g, b.x, b.y, r * 0.64, hue + 14, k, turn + Math.PI / b.count, b.count);
        g.globalAlpha = kit.dim;
      }
    };
    const breathe = (power = 1) => {
      gust = Math.min(1.6, power);
      gustAt = -300;
      for (let i = 0; i < 26 * power && petals.length < 200; i++)
        petals.push(
          petal({ x: between(-380, -10), brief: between(5, 9), side: between(120, 260) })
        );
    };

    const drawButterfly = (g, b, t) => {
      const beat = 0.25 + 0.75 * Math.abs(Math.sin(t * 7 + b.seed)),
        hue = settings.hue2 + b.tint;
      glow(g, b.x, b.y, 17 * b.s, hue, 0.4 * b.alpha);
      g.save();
      g.globalAlpha = b.alpha * kit.dim;
      g.translate(b.x, b.y);
      g.rotate(clamp(b.vx / 90, -0.6, 0.6));
      g.scale(b.s, b.s);
      for (const side of [-1, 1]) {
        g.fillStyle = `hsl(${hue} 85% 78%)`;
        g.beginPath();
        g.ellipse(side * 4.4 * beat, -2.6, 4.9 * beat, 4.6, side * 0.5, 0, TAU);
        g.fill();
        g.fillStyle = `hsl(${hue + 24} 85% 68%)`;
        g.beginPath();
        g.ellipse(side * 3.2 * beat, 3, 3.4 * beat, 3.2, side * -0.4, 0, TAU);
        g.fill();
      }
      g.fillStyle = '#241d2b';
      g.fillRect(-0.6, -4.5, 1.2, 9);
      g.restore();
    };

    // ----- The fairy: a light with four wings, sowing dust -----
    const fairy = { x: 0, y: 0, vx: 0, vy: 0, seen: false, sow: 0 };
    const drawFairy = (g, dt, t) => {
      const size = settings.fairy;
      if (!size || !kit.pointer || kit.dim < 1) {
        fairy.seen = false;
        return;
      }
      const at = kit.pointer,
        side = at.x > kit.w - 90 ? -1 : 1;
      // It flies in wide circles around a pointer at rest
      const wide = 1 + Math.min(1, rested / 4) * 0.7;
      const goalX = at.x + side * 34 * size ** 0.5 + Math.cos(t * 1.1) * 13 * wide,
        goalY = Math.max(16, at.y - 26 * size ** 0.5) + Math.sin(t * 1.7) * 9 * wide;
      if (!fairy.seen) Object.assign(fairy, { x: goalX, y: goalY, vx: 0, vy: 0, seen: true });
      fairy.vx += ((goalX - fairy.x) * 22 - fairy.vx * 6.5) * dt;
      fairy.vy += ((goalY - fairy.y) * 22 - fairy.vy * 6.5) * dt;
      fairy.x += fairy.vx * dt;
      fairy.y += fairy.vy * dt;
      const fast = Math.hypot(fairy.vx, fairy.vy);
      fairy.sow += dt * (5 + Math.min(60, fast / 7)) * size;
      for (; fairy.sow > 1; fairy.sow--)
        spark(
          fairy.x + between(-3, 3),
          fairy.y + between(-2, 4),
          settings.hue2 + between(-12, 12),
          0.45
        );
      glow(g, fairy.x, fairy.y, 30 * size, settings.hue2, 0.75 + 0.15 * Math.sin(t * 3));
      g.save();
      g.translate(fairy.x, fairy.y);
      g.rotate(clamp(fairy.vx / 500, -0.6, 0.6));
      g.scale(size, size);
      const beat = Math.sin(t * 26) * 0.24;
      g.lineWidth = 0.6;
      g.strokeStyle = '#ffffffd0';
      g.fillStyle = `hsl(${settings.hue + 24} 80% 88% / 0.5)`;
      for (const s of [-1, 1])
        for (const [a, long] of [
          [-0.62, 12],
          [0.42, 8.5],
        ]) {
          g.save();
          g.scale(s, 1);
          g.rotate(a + beat);
          g.beginPath();
          g.ellipse(long * 0.58, 0, long * 0.56, long * 0.23, 0, 0, TAU);
          g.fill();
          g.stroke();
          g.restore();
        }
      g.fillStyle = `hsl(${settings.hue2} 100% 93%)`;
      g.beginPath();
      g.ellipse(0, 0.5, 2.2, 3.6, 0, 0, TAU);
      g.fill();
      g.restore();
    };

    // ----- Ivy: along the hovered row, or around the whole interface -----
    /**
     * @param {(d: number) => number[]} place point at a distance along the stem, then its normal
     * @param {number} long distance reached by the ivy
     */
    const ivy = (g, place, long, size, t, gap = 24) => {
      const wave = d => Math.sin(d * 0.045) * 2.2 * size;
      g.strokeStyle = `hsl(${settings.hue - 20} 42% 38%)`;
      g.lineWidth = 1.5 * size;
      g.beginPath();
      for (let d = 0; d <= long; d += 9) {
        const [x, y, nx, ny] = place(d);
        g.lineTo(x + nx * wave(d), y + ny * wave(d));
      }
      g.stroke();
      for (let i = 1; i * gap < long; i++) {
        const d = i * gap,
          k = ease((long - d) / 90),
          [x, y, nx, ny] = place(d),
          px = x + nx * wave(d),
          py = y + ny * wave(d);
        if (i % 5 === 3) {
          flower(g, px, py, 5.6 * size * k, settings.hue2 + TINTS[(i * 7) % 4], k, i, 5);
          continue;
        }
        const side = i % 2 ? 1 : -1;
        const a = Math.atan2(ny * side, nx * side) + 0.5 * side + Math.sin(t * 1.1 + i) * 0.12;
        leaf(
          g,
          px,
          py,
          a,
          9.5 * size * k,
          `hsl(${settings.hue - 24 + (i % 3) * 9} 48% ${34 + (i % 4) * 5}%)`
        );
      }
    };
    let climbed = null,
      climb = 0;
    const drawRow = (g, dt, t) => {
      const row = kit.rowBox();
      if (kit.row !== climbed) {
        climbed = kit.row;
        climb = 0;
      }
      if (!row || !settings.row) return;
      climb = Math.min(row.w, climb + dt * Math.max(500, row.w * 0.9));
      g.save();
      g.transform(...row.matrix);
      g.globalAlpha = 0.85;
      const y = row.y + row.h - 2;
      ivy(
        g,
        d => [row.x + d, y, 0, -1],
        climb,
        0.75 * Math.min(1.7, settings.row ** 0.5),
        t,
        24 / Math.max(0.5, settings.row ** 0.5)
      );
      g.restore();
    };
    let growing = false;
    const LASTS = 9;
    const bloom = () => {
      if (growing) return;
      growing = true;
      const boxes = [
        ...document.querySelectorAll(
          '#app header, #app .app-rail, #app main .bg-card:not(th, td, tr, button)'
        ),
      ]
        .map(panel => panel.getBoundingClientRect())
        .filter(b => b.width > 110 && b.height > 30 && b.top < kit.floor && b.bottom > 0)
        .sort((a, b) => b.width * b.height - a.width * a.height)
        .slice(0, 9);
      for (const b of boxes) {
        const x = Math.max(4, b.left),
          y = Math.max(4, b.top),
          w = Math.min(kit.w - 4, b.right) - x,
          h = Math.min(kit.floor, b.bottom) - y;
        wreaths.push({ x, y, w, h, age: -Math.random() * 0.8 });
      }
      for (let i = 0; i < 24; i++)
        open(
          between(30, kit.w - 30),
          between(60, kit.floor - 20),
          between(0.7, 2),
          between(1.5, 6)
        );
      // The interface breathes in, slowly
      kit.scatter(
        i => [
          { transform: 'none', easing: 'ease-in-out' },
          {
            transform: `translateY(-5px) rotate(${i % 2 ? 0.35 : -0.35}deg)`,
            easing: 'ease-in-out',
          },
          { transform: 'none' },
        ],
        5200,
        900
      );
      kit.after(LASTS * 1000 + 900, () => (growing = false));
    };
    const drawWreaths = (g, dt, t) => {
      for (let i = wreaths.length - 1; i >= 0; i--) {
        const v = wreaths[i];
        v.age += dt;
        if (v.age < 0) continue;
        if (v.age > LASTS) {
          wreaths.splice(i, 1);
          continue;
        }
        const around = 2 * (v.w + v.h);
        g.globalAlpha = clamp(LASTS - v.age) * kit.dim;
        // From the lower left corner, up and all the way around
        const place = d => {
          if (d < v.h) return [v.x, v.y + v.h - d, 1, 0];
          d -= v.h;
          if (d < v.w) return [v.x + d, v.y, 0, 1];
          d -= v.w;
          if (d < v.h) return [v.x + v.w, v.y + d, -1, 0];
          return [v.x + v.w - (d - v.h), v.y + v.h, 0, -1];
        };
        ivy(g, place, around * (1 - (1 - clamp(v.age / 5)) ** 2), 1.15, t, 27);
      }
      g.globalAlpha = kit.dim;
    };

    const release = (x, y, count, spread) => {
      for (let i = 0; i < count && butterflies.length < 40; i++)
        butterflies.push({
          x,
          y,
          vx: between(-spread, spread),
          vy: between(-spread, 0),
          s: between(0.75, 1.15),
          tint: tint(),
          seed: Math.random() * 9,
          age: 0,
          alpha: 0,
        });
    };

    return {
      fragment: CLEARING,
      scale: 0.5,
      uniforms: () => ({
        mist: settings.mist,
        rays: settings.rays,
        moon: settings.moon,
        breeze: settings.breeze,
        drift,
      }),
      styles: () => ({ breath: settings.breath }),
      onPress(x, y, target) {
        const power = settings.click * (target.closest?.('button') ? 1 : 0.75);
        if (!power) return;
        open(x, y, power);
        kit.wave(x, y, power * 0.4);
      },
      onMove: () => (rested = 0),
      onType(box) {
        const x = between(box.left, box.right);
        for (let i = 0; i < 4; i++) spark(x, box.top, settings.hue2 + tint(), 0.7);
      },
      onWhole(box) {
        const x = box.x + box.width / 2,
          y = box.y + box.height / 2;
        for (let i = 0; i < 8; i++) {
          const a = (i / 8) * TAU;
          open(x + Math.cos(a) * 58, y + Math.sin(a) * 42, 0.6, i * 0.09);
        }
        release(x, y, 6, 90);
      },
      onUpload(box, rate) {
        if (
          butterflies.length < 22 &&
          Math.random() < settings.traffic * clamp(0.006 + rate / 40000, 0, 0.07)
        )
          release(box.x + box.width * 0.4, box.y + box.height / 2, 1, 24);
      },
      onView: () => breathe(0.7),
      onLogo: bloom,
      button(g, w, h, t, age) {
        const fill = g.createLinearGradient(0, 0, 0, h);
        fill.addColorStop(0, `hsl(${settings.hue} 45% 24%)`);
        fill.addColorStop(1, `hsl(${settings.hue - 24} 52% 34%)`);
        g.fillStyle = fill;
        g.fillRect(0, 0, w, h);
        // Flowers come up one after the other
        const count = Math.max(2, Math.round((w / 20) * Math.min(1.6, settings.fill ** 0.5)));
        for (let i = 0; settings.fill && i < count; i++) {
          const k = ease(age * settings.fill * 0.9 - ((i * 0.618) % 1) * 0.7),
            x = ((i + 0.5) / count) * w,
            tall = h * (0.3 + ((i * 0.37) % 0.42)) * k,
            sway = Math.sin(t * 1.3 + i * 1.7) * 2.4;
          if (k <= 0) continue;
          g.strokeStyle = `hsl(${settings.hue - 26} 50% 52%)`;
          g.lineWidth = 1.2;
          g.beginPath();
          g.moveTo(x, h);
          g.quadraticCurveTo(x, h - tall * 0.6, x + sway, h - tall);
          g.stroke();
          g.globalAlpha = 0.85;
          flower(
            g,
            x + sway,
            h - tall,
            clamp(h * 0.17, 3, 7) * k,
            settings.hue2 + TINTS[i % 4],
            k,
            i + t * 0.15,
            5
          );
          g.globalAlpha = 1;
        }
        g.fillStyle = `hsl(${settings.hue2} 100% 85%)`;
        for (let i = 0; i < 6; i++) {
          const k = (t * 0.22 + i * 0.29) % 1;
          g.globalAlpha = Math.sin(k * Math.PI) * 0.8;
          g.beginPath();
          g.arc(((i * 0.618 + 0.2) % 1) * w + Math.sin(t + i) * 4, h * (1 - k), 0.9, 0, TAU);
          g.fill();
        }
        g.globalAlpha = 1;
      },
      paint(g, dt, t) {
        rested += dt;
        gustAt += dt * 620;
        if (gustAt > kit.w + 700) gust = 0;
        const goal = kit.pointer ? kit.pointer.x / kit.w - 0.5 : 0;
        drift += (goal - drift) * Math.min(1, dt * 1.1);
        g.globalAlpha = kit.dim;

        drawRow(g, dt, t);
        drawWreaths(g, dt, t);
        g.globalAlpha = kit.dim;

        sow();
        if (settings.meadow) {
          drawBlades(g, t, 0);
          for (const p of plants) drawPlant(g, p, dt, t);
        }
        drawHedgehog(g, dt, t);
        if (settings.meadow) {
          drawBlades(g, t, 1);
          drawBlades(g, t, 2);
        }

        // ----- Petals -----
        let steady = petals.filter(p => !p.brief).length;
        for (; steady < settings.petals; steady++) petals.push(petal());
        for (let i = petals.length - 1; i >= 0; i--) {
          const p = petals[i];
          p.side += (breeze(p.x, t) * 34 + 8 - p.side) * Math.min(1, dt * 0.5);
          p.x += (p.side + Math.sin(t * 0.9 + p.flip) * 12) * dt;
          p.y += (p.fall + Math.cos(t * 1.4 + p.a) * 9) * dt;
          p.a += dt * 0.5;
          if (p.brief) p.brief -= dt;
          const out = p.y > kit.floor || p.x > kit.w + 20 || p.x < -400;
          if ((p.brief && (p.brief < 0 || out)) || (!p.brief && steady > settings.petals)) {
            if (!p.brief) steady--;
            petals.splice(i, 1);
            continue;
          }
          if (out) Object.assign(p, petal({ y: -12 }));
          g.save();
          g.globalAlpha = Math.min(1, p.brief ?? 1, (kit.floor - p.y) / 40) * 0.85 * kit.dim;
          g.translate(p.x, p.y);
          g.rotate(p.a);
          g.scale(p.s, p.s * (0.35 + 0.65 * Math.abs(Math.cos(t * 0.8 + p.flip))));
          g.fillStyle = `hsl(${settings.hue2 + p.tint} 78% 82%)`;
          g.beginPath();
          g.moveTo(-5, 0);
          g.quadraticCurveTo(0, -5.5, 5.5, -1);
          g.quadraticCurveTo(3.5, 0, 5.5, 1);
          g.quadraticCurveTo(0, 5.5, -5, 0);
          g.fill();
          g.restore();
        }

        // ----- Fireflies: they gather around a pointer at rest -----
        while (flies.length < settings.fireflies)
          flies.push({
            x: Math.random() * kit.w,
            y: kit.floor * between(0.25, 1),
            a: Math.random() * TAU,
            seed: Math.random() * 50,
            r: between(6, 12),
          });
        flies.length = settings.fireflies;
        const calls = kit.pointer && rested > 1.5 ? Math.min(1, (rested - 1.5) / 3) : 0;
        for (const f of flies) {
          f.a += Math.sin(t * 0.7 + f.seed * 3) * dt * 1.6;
          let vx = Math.cos(f.a) * 17 + breeze(f.x, t) * 7,
            vy = Math.sin(f.a) * 13;
          // Fireflies prefer the lower half
          vy += (kit.floor * (0.45 + ((f.seed * 0.13) % 0.5)) - f.y) * 0.035;
          if (calls) {
            const dx = kit.pointer.x - f.x,
              dy = kit.pointer.y - f.y,
              d = Math.hypot(dx, dy) + 1;
            if (d < 330) {
              const pull = calls * clamp((d - 56) / 60, -1, 1) * 30;
              vx += (dx / d) * pull - (dy / d) * 13 * calls;
              vy += (dy / d) * pull + (dx / d) * 13 * calls;
            }
          }
          f.x += vx * dt;
          f.y = Math.min(kit.floor - 4, f.y + vy * dt);
          if (f.x < -20) f.x = kit.w + 15;
          if (f.x > kit.w + 20) f.x = -15;
          const lit = clamp(0.5 + 0.75 * Math.sin(t * 1.1 + f.seed * 7));
          if (lit > 0.02)
            glow(g, f.x, f.y, f.r * (0.8 + 0.4 * lit), settings.hue2 + (f.seed % 14), lit * 0.9);
        }

        // ----- Butterflies: up, towards the moon -----
        for (let i = butterflies.length - 1; i >= 0; i--) {
          const b = butterflies[i];
          b.age += dt;
          b.vx +=
            (Math.sin(b.age * 1.3 + b.seed) * 46 + (kit.w * 0.76 - b.x) * 0.04 - b.vx) * dt * 1.4;
          b.vy += (-40 + Math.sin(b.age * 3.1 + b.seed) * 30 - b.vy) * dt * 1.8;
          b.x += b.vx * dt;
          b.y += b.vy * dt;
          b.alpha = Math.min(1, b.age * 2, (9 - b.age) / 2, Math.max(0, b.y / 60));
          if (b.age > 9 || b.y < 0) butterflies.splice(i, 1);
          else drawButterfly(g, b, t);
        }

        drawBlooms(g, dt);
        for (let i = dust.length - 1; i >= 0; i--) {
          const d = dust[i];
          d.age += dt;
          if (d.age > d.long) {
            dust.splice(i, 1);
            continue;
          }
          d.vx += (breeze(d.x, t) * 14 - d.vx) * dt * 1.2;
          d.vy += (11 - d.vy) * dt * 1.2;
          d.x += d.vx * dt;
          d.y += d.vy * dt;
          const k = 1 - d.age / d.long;
          glow(
            g,
            d.x,
            d.y,
            d.r * (0.5 + 0.5 * k),
            d.hue,
            k * (0.6 + 0.4 * Math.sin(d.age * 14 + d.r * 9))
          );
        }
        drawFairy(g, dt, t);
      },
      actions: {
        breath: () => breathe(1.6),
        wake: rouse,
        bloom,
      },
    };
  });
}
