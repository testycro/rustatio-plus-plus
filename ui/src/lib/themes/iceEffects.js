/**
 * Effects of the Crazy Ice theme. The interface is caught in a glacier under the northern lights.
 * Frost grows on the window and melts under the pointer, snow piles up at the bottom, where a
 * penguin slides. The styles are in ice.css. Loaded by themeStore only while the theme is selected.
 */
import { between, clamp, startElement } from './crazyElement.js';

const GLACIER = `
uniform float cracks, aurora;
vec2 edges(vec2 p) {
  vec2 cell = floor(p), f = fract(p);
  float a = 9., b = 9.;
  for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) {
    vec2 g = vec2(float(x), float(y)), d = g + .1 + .8 * hash2(cell + g) - f;
    float l = dot(d, d);
    if (l < a) { b = a; a = l; } else if (l < b) b = l;
  }
  return vec2(sqrt(b) - sqrt(a), sqrt(a));
}
vec3 picture(vec2 s, vec2 p, float shock, float near) {
  vec2 look = (ptr / res - .5) * step(-1., ptr.x) * .05;
  float deep = view + p.y * .4;
  vec3 c = mix(c1 * vec3(.32, .42, .5) + .03, c1 * vec3(.04, .09, .17), smoothstep(0., 1.3, deep)) * (.4 + light);
  c += c1 * fbm(p * 2.6 + look) * .16 * light;
  // Northern lights seen through the ice
  float curtain = 0.;
  for (int i = 0; i < 3; i++) {
    float f = float(i);
    float y = .2 + f * .13 + (noise(vec2(p.x * 1.7 + t * .06 + f * 4., t * .05 + f)) - .5) * .5 - view * .25;
    float d = p.y - y;
    float ray = .55 + .45 * noise(vec2(p.x * 26. + t * .5 + f * 9., f));
    curtain += ray * (d < 0. ? exp(d * 5.5) : exp(-d * 34.)) * (.8 - f * .2);
  }
  c += mix(c2, c1, clamp(p.y * 1.2, 0., 1.)) * curtain * aurora * .75;
  for (int i = 0; i < 3; i++) {
    float f = float(i), scale = 1.7 + f * 1.9;
    vec2 q = p * scale + look * (3. - f) * 6. + f * 13. + view * (1. + f * .4);
    q += (noise(q * 3.) - .5) * .28;
    vec2 e = edges(q);
    float line = smoothstep(.05 + f * .01, .0, e.x) * step(hash(floor(q * .37) + f), cracks * 1.25);
    c += mix(c1, vec3(1.), .75) * line * (.34 - f * .08) * (.45 + light * .6 + near * 1.3 + shock * 2.6 + awake * .4);
    c += c1 * smoothstep(.55, .0, e.y) * .035;
  }
  // Trapped bubbles
  vec2 g = p * 15. + look * 20., cell = floor(g), d = fract(g) - .3 - .4 * hash2(cell);
  float r = .05 + .1 * hash(cell + 2.), l = length(d);
  c += step(.8, hash(cell + 9.)) * (smoothstep(r, r * .8, l) - smoothstep(r * .75, r * .4, l) * .8) * .3 * (.5 + near);
  c += mix(c1, vec3(1.), .5) * near * .13;
  return c / (1. + max(vec3(0.), c - .6));
}`;

/** @param {object} settings see crazySettings/ice.js, read at every frame */
export function startIceEffects(settings) {
  return startElement(settings, kit => {
    const ice = (l, a = 1, s = 80) => `hsl(${settings.hue} ${s}% ${l}% / ${a})`;
    const flakes = [],
      shards = [],
      stars = [],
      hits = [];

    // ----- Snow -----
    const STEP = 6;
    let snow = new Float32Array(2);
    const snowAt = x => snow[clamp(Math.round(x / STEP), 0, snow.length - 1)];
    const settle = (x, amount) => {
      const i = Math.round(x / STEP);
      if (i > 0 && i < snow.length - 1) snow[i] += amount;
    };

    // ----- Frost: drawn once, wiped by the pointer, then it grows back -----
    const pattern = document.createElement('canvas'),
      wiped = document.createElement('canvas'),
      pane = document.createElement('canvas');
    let drawnFrost = '',
      frostTimer = 0;
    const drawFrost = () => {
      const key = `${kit.w}/${kit.h}/${settings.frost}/${settings.hue}`;
      if (key === drawnFrost) return;
      drawnFrost = key;
      const { w, h } = kit;
      for (const [canvas, scale] of [
        [pattern, 1],
        [wiped, 0.125],
        [pane, 1],
      ]) {
        canvas.width = Math.ceil(w * scale);
        canvas.height = Math.ceil(h * scale);
      }
      const g = pattern.getContext('2d');
      if (!settings.frost) return;
      const reach = Math.min(w, h) * 0.42 * settings.frost;
      // Pale edges
      for (const [x0, y0, x1, y1] of [
        [0, 0, reach * 0.55, 0],
        [w, 0, w - reach * 0.55, 0],
        [0, 0, 0, reach * 0.4],
        [0, h, 0, h - reach * 0.55],
      ]) {
        const fill = g.createLinearGradient(x0, y0, x1, y1);
        fill.addColorStop(0, ice(92, 0.2));
        fill.addColorStop(1, ice(92, 0));
        g.fillStyle = fill;
        g.fillRect(0, 0, w, h);
      }
      // Ferns growing inwards
      g.lineCap = 'round';
      const fern = (x, y, a, long, wide) => {
        const n = Math.max(3, Math.round(long / 6));
        for (let i = 0; i < n; i++) {
          const nx = x + Math.cos(a) * 6,
            ny = y + Math.sin(a) * 6,
            left = 1 - i / n;
          g.strokeStyle = ice(94, 0.38 * left + 0.05);
          g.lineWidth = wide * left + 0.3;
          g.beginPath();
          g.moveTo(x, y);
          g.lineTo(nx, ny);
          g.stroke();
          x = nx;
          y = ny;
          a += between(-0.09, 0.09);
          if (long > 14 && i > 0)
            for (const side of [-1, 1])
              if (Math.random() < 0.75)
                fern(
                  x,
                  y,
                  a + side * between(0.75, 1.05),
                  long * left * between(0.2, 0.36),
                  wide * 0.55
                );
        }
      };
      const count = Math.round(((w + h) / 46) * Math.min(1.5, 0.4 + settings.frost));
      for (let i = 0; i < count; i++) {
        const side = Math.random() * (2 * w + 2 * h);
        const long = reach * between(0.25, 0.8);
        if (side < w) fern(side, 0, 1.57 + between(-0.7, 0.7), long * 0.55, 1.6);
        else if (side < 2 * w) fern(side - w, h, -1.57 + between(-0.7, 0.7), long, 1.8);
        else if (side < 2 * w + h) fern(0, side - 2 * w, between(-0.7, 0.7), long, 1.8);
        else fern(w, side - 2 * w - h, 3.14 + between(-0.7, 0.7), long, 1.8);
      }
      blendFrost();
    };
    const blendFrost = () => {
      const g = pane.getContext('2d');
      g.globalCompositeOperation = 'source-over';
      g.clearRect(0, 0, pane.width, pane.height);
      g.drawImage(pattern, 0, 0);
      g.globalCompositeOperation = 'destination-out';
      g.drawImage(wiped, 0, 0, pane.width, pane.height);
    };
    const melt = (x, y, r = settings.melt) => {
      if (!r || !wiped.width) return;
      const g = wiped.getContext('2d');
      const fill = g.createRadialGradient(x / 8, y / 8, 0, x / 8, y / 8, r / 8);
      fill.addColorStop(0, 'rgba(0,0,0,0.5)');
      fill.addColorStop(0.6, 'rgba(0,0,0,0.25)');
      fill.addColorStop(1, 'rgba(0,0,0,0)');
      g.globalCompositeOperation = 'source-over';
      g.fillStyle = fill;
      g.fillRect((x - r) / 8, (y - r) / 8, r / 4, r / 4);
    };

    const star = (g, r, detail = 1) => {
      g.beginPath();
      for (let i = 0; i < 6; i++) {
        const c = Math.cos((i * Math.PI) / 3),
          s = Math.sin((i * Math.PI) / 3);
        g.moveTo(0, 0);
        g.lineTo(c * r, s * r);
        if (detail)
          for (const [at, long] of [
            [0.45, 0.3],
            [0.72, 0.2],
          ])
            for (const side of [-1, 1]) {
              const a = (i * Math.PI) / 3 + side * 0.95;
              g.moveTo(c * r * at, s * r * at);
              g.lineTo(c * r * at + Math.cos(a) * r * long, s * r * at + Math.sin(a) * r * long);
            }
      }
      g.stroke();
    };
    const shard = (x, y, vx, vy, r = between(3, 10), extra = {}) => {
      if (shards.length < 320)
        shards.push({
          x,
          y,
          vx,
          vy,
          r,
          a: Math.random() * 6.28,
          turn: between(-8, 8),
          l: between(68, 94),
          points: [0, 2.1, 4.2].map(a => [a + between(-0.5, 0.5), between(0.5, 1.2)]),
          ...extra,
        });
    };
    const shatter = (x, y, power = 1) => {
      power *= settings.click;
      if (!power) return;
      kit.wave(x, y, power);
      melt(x, y, 90 * Math.sqrt(power));
      const n = 9 + ((Math.random() * 4) | 0);
      hits.push({
        x,
        y,
        age: 0,
        size: 88 * Math.sqrt(power),
        rays: Array.from({ length: n }, (_, i) => [
          (i / n) * 6.283 + between(-0.2, 0.2),
          between(0.6, 1.1),
          between(-0.12, 0.12),
        ]),
      });
      if (hits.length > 8) hits.shift();
      stars.push({ x, y, age: 0, r: 38 * Math.sqrt(power), a: Math.random() });
      for (let i = 0; i < 22 * power; i++) {
        const a = Math.random() * 6.283,
          v = between(70, 380) * Math.sqrt(power);
        shard(x, y, Math.cos(a) * v, Math.sin(a) * v - 110);
      }
    };

    // ----- The penguin -----
    const bird = { x: -60, way: 1, wait: 2, slide: 0, fall: 0, y: 0, vy: 0 };
    const drawBird = (g, dt, t) => {
      const size = settings.penguin;
      if (!size) return;
      bird.wait -= dt;
      if (bird.wait < 0) {
        bird.slide = bird.slide ? 0 : 1;
        bird.wait = bird.slide ? between(2, 4) : between(4, 9);
        if (!bird.slide && Math.random() < 0.4) bird.way *= -1;
      }
      const speed = bird.fall > 0 ? 40 : bird.slide ? 190 : 34;
      bird.x += bird.way * speed * dt;
      if (bird.x > kit.w + 70 || bird.x < -70) {
        bird.x = clamp(bird.x, -70, kit.w + 70);
        bird.way *= -1;
      }
      const ground = kit.floor - snowAt(bird.x);
      if (bird.fall > 0) {
        bird.vy += 900 * dt;
        bird.y += bird.vy * dt;
        bird.fall -= dt;
        if (bird.y > ground) {
          bird.y = ground;
          bird.vy *= -0.4;
        }
      } else bird.y = ground;
      if (bird.slide && Math.random() < dt * 30)
        flakes.push({
          x: bird.x - bird.way * 14 * size,
          y: ground - 3,
          vx: -bird.way * between(20, 80),
          vy: between(-90, -30),
          r: between(0.8, 2),
          brief: 1,
          seed: 0,
        });
      g.save();
      g.globalAlpha = kit.dim;
      g.translate(bird.x, bird.y + 2);
      g.scale(bird.way * size, size);
      if (bird.fall > 0) {
        g.translate(0, -13);
        g.rotate((1.4 - bird.fall) * 9);
        g.translate(0, 13);
      } else if (bird.slide) {
        g.translate(2, -8);
        g.rotate(1.5);
        g.translate(0, 13);
      } else g.rotate(Math.sin(t * 9) * 0.13);
      g.fillStyle = '#1d2436';
      g.beginPath();
      g.ellipse(0, -14, 9, 14, 0, 0, 6.283);
      g.fill();
      g.fillStyle = '#fff';
      g.beginPath();
      g.ellipse(2.6, -12, 6.2, 10.5, 0, 0, 6.283);
      g.fill();
      g.beginPath();
      g.ellipse(3.4, -22, 4, 3.4, 0, 0, 6.283);
      g.fill();
      g.fillStyle = '#1d2436';
      g.beginPath();
      g.arc(4.6, -22.4, 1.2, 0, 6.283);
      g.fill();
      g.beginPath();
      g.ellipse(-4, -13, 2.8, 8, 0.35 + (bird.slide ? 0.9 : Math.sin(t * 9) * 0.3), 0, 6.283);
      g.fill();
      g.fillStyle = '#ffa63d';
      g.beginPath();
      g.moveTo(7, -22.6);
      g.lineTo(13, -20.4);
      g.lineTo(7, -19.2);
      g.fill();
      for (const x of [-2.5, 4]) {
        g.beginPath();
        g.ellipse(x, -0.6, 3.8, 1.7, 0, 0, 6.283);
        g.fill();
      }
      // Scarf
      g.strokeStyle = `hsl(${settings.hue2 + 200} 85% 62%)`;
      g.lineWidth = 3;
      g.beginPath();
      g.moveTo(-6, -17.4);
      g.quadraticCurveTo(1, -15, 7.6, -17.6);
      g.moveTo(-5, -17);
      g.quadraticCurveTo(-10, -16 + Math.sin(t * 7) * 2, -15, -18 + Math.sin(t * 7 + 1) * 3);
      g.stroke();
      g.restore();
    };

    // ----- An ice age: everything freezes, then shatters -----
    let age = null;
    const freeze = () => {
      if (age) return;
      const tiles = [],
        side = Math.max(90, kit.w / 13);
      const cols = Math.ceil(kit.w / side) + 1,
        rows = Math.ceil(kit.h / side) + 1;
      const at = (i, j) => {
        const r = Math.abs(Math.sin(i * 12.9 + j * 78.2) * 43758.5) % 1,
          q = Math.abs(Math.sin(i * 39.3 + j * 11.1) * 24634.6) % 1;
        return [(i - 0.5 + r * 0.7) * side, (j - 0.5 + q * 0.7) * side];
      };
      for (let i = 0; i < cols; i++)
        for (let j = 0; j < rows; j++)
          for (const corners of [
            [at(i, j), at(i + 1, j), at(i, j + 1)],
            [at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)],
          ]) {
            const x = (corners[0][0] + corners[1][0] + corners[2][0]) / 3,
              y = (corners[0][1] + corners[1][1] + corners[2][1]) / 3;
            const edge = Math.min(x, kit.w - x, y, kit.h - y) / (Math.min(kit.w, kit.h) / 2);
            tiles.push({
              corners: corners.map(([a, b]) => [a - x, b - y]),
              x,
              y,
              from: clamp(edge) * 1.05 + between(0, 0.15),
              l: between(70, 90),
              vx: between(-90, 90),
              vy: between(-160, 40),
              turn: between(-3, 3),
              delay: between(0, 0.5),
            });
          }
      age = { t: 0, tiles };
    };
    const drawAge = (g, dt) => {
      if (!age) return;
      const before = age.t;
      age.t += dt;
      const broken = 2.3;
      if (before < broken && age.t >= broken) kit.wave(kit.w / 2, kit.h / 2, 2.4);
      kit.app.style.filter =
        age.t < broken
          ? `saturate(${1 - Math.min(0.8, age.t * 0.7)}) brightness(${1 + age.t * 0.12})`
          : '';
      for (const p of age.tiles) {
        const k = clamp((age.t - p.from) * 4),
          loose = age.t - broken - p.delay;
        if (!k) continue;
        let { x, y } = p,
          a = 0;
        if (loose > 0) {
          x += p.vx * loose;
          y += p.vy * loose + 1000 * loose * loose;
          a = p.turn * loose;
        }
        if (y > kit.h + 160) continue;
        g.save();
        g.translate(x, y);
        g.rotate(a);
        g.scale(k, k);
        g.beginPath();
        for (const c of p.corners) g.lineTo(...c);
        g.closePath();
        g.fillStyle = ice(p.l, 0.72);
        g.fill();
        g.strokeStyle = ice(97, 0.9);
        g.lineWidth = 1.4;
        g.stroke();
        g.restore();
      }
      if (age.t > broken + 2.6) age = null;
    };

    return {
      fragment: GLACIER,
      scale: 0.6,
      uniforms: () => ({ cracks: settings.cracks, aurora: settings.aurora }),
      onResize() {
        snow = new Float32Array(Math.ceil(kit.w / STEP) + 2);
        for (let i = 0; i < snow.length; i++)
          snow[i] =
            settings.heap * (0.42 + 0.14 * Math.sin(i * 0.035) + 0.09 * Math.sin(i * 0.083 + 1));
      },
      onPress(x, y, target) {
        if (
          Math.abs(x - bird.x) < 26 * settings.penguin &&
          Math.abs(y - bird.y + 14) < 34 * settings.penguin
        ) {
          bird.fall = 1.4;
          bird.vy = -420;
        }
        shatter(x, y, target.closest?.('button') ? 1 : 0.7);
      },
      onMove: (x, y) => melt(x, y),
      onType(box) {
        for (let i = 0; i < 4; i++)
          shard(
            box.left + Math.random() * box.width,
            box.bottom,
            between(-60, 60),
            between(-170, -40),
            between(2, 4)
          );
      },
      onWhole(box) {
        const x = box.x + box.width / 2,
          y = box.y + box.height / 2;
        shatter(x, y, 1.2);
        for (let i = 0; i < 8; i++)
          kit.after(i * 90, () =>
            stars.push({
              x: x + between(-120, 120),
              y: y + between(-80, 80),
              age: 0,
              r: between(14, 34),
              a: Math.random(),
            })
          );
      },
      onUpload(box, rate) {
        if (
          flakes.length < 420 &&
          Math.random() < settings.traffic * clamp(0.04 + rate / 6000, 0, 0.26)
        )
          flakes.push({
            x: box.x + Math.random() * box.width,
            y: box.y + box.height / 2,
            vx: between(-20, 20),
            vy: 20,
            r: between(2.4, 5),
            crystal: 1,
            seed: Math.random() * 9,
          });
      },
      onView() {
        for (let i = 0; i < 46 * settings.click; i++)
          shard(Math.random() * kit.w, 30, between(-30, 30), between(0, 260), between(4, 13));
        kit.wave(kit.w / 2, 0, 1.3);
      },
      onLogo: freeze,
      button(g, w, h, t, since) {
        const fill = g.createLinearGradient(0, 0, w, h);
        fill.addColorStop(0, ice(48));
        fill.addColorStop(0.5, ice(30));
        fill.addColorStop(1, ice(42));
        g.fillStyle = fill;
        g.fillRect(0, 0, w, h);
        // Cracks spreading from the lower left corner
        const k = 1 - Math.exp(-since * 5);
        g.strokeStyle = '#ffffffd0';
        g.lineCap = 'round';
        for (let i = 0; i < 4 + settings.fill * 7; i++) {
          let x = w * ((i * 0.618) % 1),
            y = i % 2 ? h : 0,
            a = (i % 2 ? -1.57 : 1.57) + Math.sin(i * 9.1) * 0.8;
          g.lineWidth = 1.3 - (i % 3) * 0.35;
          g.beginPath();
          g.moveTo(x, y);
          for (let j = 0; j < 6 * k; j++) {
            a += Math.sin(i * 5.3 + j * 7.7) * 0.8;
            x += Math.cos(a) * h * 0.24;
            y += Math.sin(a) * h * 0.24;
            g.lineTo(x, y);
          }
          g.stroke();
        }
        g.save();
        g.translate(w / 2, h / 2);
        g.rotate(t * 0.7);
        g.strokeStyle = ice(92, 0.75);
        g.lineWidth = 1.5;
        star(g, h * 0.75 * k);
        g.restore();
        const shine = ((since * 0.9) % 2) * w * 1.4 - w * 0.4;
        const glint = g.createLinearGradient(shine, 0, shine + w * 0.3, h);
        glint.addColorStop(0, '#fff0');
        glint.addColorStop(0.5, '#ffffff90');
        glint.addColorStop(1, '#fff0');
        g.fillStyle = glint;
        g.fillRect(0, 0, w, h);
      },
      paint(g, dt, t) {
        // ----- Frost -----
        drawFrost();
        if (settings.frost) {
          frostTimer += dt;
          if (frostTimer > 0.06) {
            const m = wiped.getContext('2d');
            if (kit.pointer) melt(kit.pointer.x, kit.pointer.y);
            m.globalCompositeOperation = 'destination-out';
            m.fillStyle = `rgba(0,0,0,${Math.min(0.3, frostTimer * 0.22)})`;
            m.fillRect(0, 0, wiped.width, wiped.height);
            frostTimer = 0;
            blendFrost();
          }
          g.globalAlpha = kit.dim;
          g.drawImage(pane, 0, 0, kit.w, kit.h);
          g.globalAlpha = 1;
        }

        // ----- Icicles under the hovered row -----
        const row = kit.rowBox();
        if (row && settings.icicles) {
          g.save();
          g.transform(...row.matrix);
          kit.row.frozen = Math.min(1, (kit.row.frozen ?? 0) + dt * 2.4);
          const y = row.y + row.h - 1;
          for (const [color, shift] of [
            [ice(72, 0.92), 0],
            [ice(96, 0.9), 1],
          ]) {
            g.fillStyle = color;
            g.beginPath();
            for (let x = row.x, i = 0; x < row.x + row.w; x += 8, i++) {
              const r = Math.abs(Math.sin(i * 12.9898) * 43758.5) % 1;
              const near = kit.pointer ? Math.abs(x - kit.pointer.x) : 999;
              const long =
                (3 + r * r * 12) *
                Math.min(1, row.h / 32) *
                settings.icicles *
                clamp(kit.row.frozen * 2.2 - near / 800);
              const wide = shift ? 1.6 : 7.4;
              g.moveTo(x + shift, y);
              g.lineTo(x + shift + wide, y);
              g.lineTo(x + shift + wide / 2, y + long * (shift ? 0.7 : 1));
            }
            g.fill();
          }
          g.restore();
        }

        // ----- Impacts -----
        for (let i = hits.length - 1; i >= 0; i--) {
          const c = hits[i];
          c.age += dt;
          if (c.age > 1.5) {
            hits.splice(i, 1);
            continue;
          }
          const k = Math.min(1, c.age / 0.09),
            left = clamp((1.5 - c.age) / 0.8);
          g.strokeStyle = `rgba(255,255,255,${left * 0.95})`;
          g.lineWidth = 1.5;
          const point = (ray, d) => [
            c.x + Math.cos(ray[0] + ray[2] * d) * ray[1] * c.size * d * k,
            c.y + Math.sin(ray[0] + ray[2] * d) * ray[1] * c.size * d * k,
          ];
          g.beginPath();
          c.rays.forEach((ray, j) => {
            g.moveTo(c.x, c.y);
            g.lineTo(...point(ray, 0.5));
            g.lineTo(...point(ray, 1));
            const next = c.rays[(j + 1) % c.rays.length];
            for (const d of [0.3, 0.62]) {
              g.moveTo(...point(ray, d));
              g.lineTo(...point(next, d + ((j % 3) - 1) * 0.06));
            }
          });
          g.stroke();
        }
        for (let i = stars.length - 1; i >= 0; i--) {
          const s = stars[i];
          s.age += dt;
          if (s.age > 1.6) {
            stars.splice(i, 1);
            continue;
          }
          g.save();
          g.translate(s.x, s.y);
          g.rotate(s.a + s.age * 0.5);
          g.globalAlpha = clamp((1.6 - s.age) * 1.6);
          g.strokeStyle = ice(90);
          g.lineWidth = 2;
          star(g, s.r * (1 - Math.exp(-s.age * 7)));
          g.restore();
        }

        // ----- Snow on the ground -----
        const cap = settings.heap;
        if (cap) {
          for (let i = 1; i < snow.length - 1; i++) {
            const mean = (snow[i - 1] + snow[i + 1]) / 2;
            snow[i] += (mean - snow[i]) * Math.min(1, dt * 1.6);
            if (snow[i] > cap) snow[i] -= (snow[i] - cap) * dt * 2;
          }
          if (kit.pointer && kit.pointer.y > kit.floor - cap - 14) {
            const c = kit.pointer.x / STEP;
            for (let i = Math.max(1, Math.floor(c - 6)); i < Math.min(snow.length - 1, c + 6); i++)
              snow[i] *= 1 - Math.min(1, dt * 6) * (1 - Math.abs(i - c) / 7);
          }
        } else snow.fill(0);
        g.globalAlpha = kit.dim;
        drawBird(g, dt, t);
        if (cap) {
          g.globalAlpha = kit.dim;
          const fill = g.createLinearGradient(0, kit.floor - cap, 0, kit.floor);
          fill.addColorStop(0, '#ffffff');
          fill.addColorStop(1, ice(76));
          g.fillStyle = fill;
          g.beginPath();
          g.moveTo(0, kit.floor);
          for (let i = 0; i < snow.length; i++) g.lineTo(i * STEP, kit.floor - snow[i]);
          g.lineTo(kit.w, kit.floor);
          g.fill();
        }

        // ----- Flakes -----
        let falling = 0;
        for (let i = flakes.length - 1; i >= 0; i--) {
          const p = flakes[i];
          if (!p.brief && !p.crystal && ++falling > settings.snow) {
            flakes.splice(i, 1);
            continue;
          }
          p.vy += ((p.brief ? 260 : 26 + p.r * 13) - p.vy) * dt * (p.brief ? 2 : 1.2);
          p.vx += (Math.sin(t * 0.8 + p.seed) * 20 * (p.brief ? 0 : 1) - p.vx) * dt;
          if (kit.pointer && !p.brief) {
            const dx = p.x - kit.pointer.x,
              dy = p.y - kit.pointer.y,
              d = dx * dx + dy * dy;
            if (d < 6400) {
              p.vx += (dx / 80) * 900 * dt;
              p.vy += (dy / 80) * 500 * dt;
            }
          }
          p.x += p.vx * dt;
          p.y += p.vy * dt;
          if (p.y > kit.floor - snowAt(p.x)) {
            settle(p.x, p.r * (p.crystal ? 0.5 : 0.25));
            flakes.splice(i, 1);
            continue;
          }
          g.globalAlpha = kit.dim * (p.crystal ? 1 : 0.85);
          if (p.crystal) {
            g.save();
            g.translate(p.x, p.y);
            g.rotate(t * 1.3 + p.seed);
            g.strokeStyle = ice(90);
            g.lineWidth = 1.1;
            star(g, p.r * 1.5, p.r > 3.6 ? 1 : 0);
            g.restore();
          } else {
            g.fillStyle = '#fff';
            g.beginPath();
            g.arc(p.x, p.y, p.r, 0, 6.283);
            g.fill();
          }
        }
        for (let i = falling; i < settings.snow && kit.dim === 1; i++) {
          // At first they are everywhere, then they come from above
          if (falling && Math.random() > dt * 0.6) continue;
          flakes.push({
            x: Math.random() * kit.w,
            y: falling ? -8 : Math.random() * kit.floor * 0.9,
            vx: 0,
            vy: 30,
            r: between(0.8, 2.9),
            seed: Math.random() * 9,
          });
        }
        g.globalAlpha = 1;

        // ----- Shards -----
        for (let i = shards.length - 1; i >= 0; i--) {
          const p = shards[i];
          p.vy += 980 * dt;
          p.x += p.vx * dt;
          p.y += p.vy * dt;
          p.a += p.turn * dt;
          if (p.y > kit.floor - snowAt(p.x)) {
            settle(p.x, p.r * 0.3);
            shards.splice(i, 1);
            continue;
          }
          g.beginPath();
          for (const [a, r] of p.points)
            g.lineTo(p.x + Math.cos(a + p.a) * p.r * r, p.y + Math.sin(a + p.a) * p.r * r);
          g.closePath();
          g.fillStyle = ice(p.l, 0.8);
          g.fill();
          g.strokeStyle = '#fffc';
          g.lineWidth = 0.8;
          g.stroke();
        }
        drawAge(g, dt);
      },
      stop: () => (kit.app.style.filter = ''),
      actions: {
        freeze,
        hail() {
          for (let i = 0; i < 110; i++)
            kit.after(i * 18, () =>
              shard(Math.random() * kit.w, -10, between(-50, 50), between(200, 520), between(3, 10))
            );
        },
        penguin() {
          bird.fall = 1.4;
          bird.vy = -560;
          bird.x = clamp(bird.x, 60, kit.w - 60);
        },
      },
    };
  });
}
