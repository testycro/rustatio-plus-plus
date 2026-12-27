/**
 * Effects of the Crazy Water theme. The interface is under the sea: the deeper the view, the darker
 * the water. A tide rises at the bottom of the window, with fish, bubbles and a rubber duck.
 * The styles are in water.css. Loaded by themeStore only while the theme is selected.
 */
import { between, clamp, startElement } from './crazyElement.js';

const SEA = `
uniform float rays, caustics;
float web(vec2 p) {
  p = mod(p * 6.283, 6.283) - 250.;
  vec2 i = p;
  float c = 1.;
  for (int n = 0; n < 4; n++) {
    float a = t * .55 * (1. - 3.5 / float(n + 1));
    i = p + vec2(cos(a - i.x) + sin(a + i.y), sin(a - i.y) + cos(a + i.x));
    c += 1. / length(vec2(p.x / (sin(i.x + a) / .005), p.y / (cos(i.y + a) / .005)));
  }
  c = 1.17 - pow(c / 4., 1.4);
  return pow(abs(c), 8.);
}
vec3 picture(vec2 s, vec2 p, float shock, float near) {
  p += vec2(sin(p.y * 9. + t * .9), cos(p.x * 8. + t * .8)) * .006;
  float deep = view * 1.1 + p.y * .42;
  vec3 top = mix(c1, c2, .45) * .62, low = c1 * vec3(.05, .07, .16);
  vec3 c = mix(top, low, smoothstep(-.05, 1.15, deep)) * (.35 + light * 1.1);
  float sun = exp(-deep * 1.7);
  float a = (p.x - .75) / (p.y + .55);
  float beam = noise(vec2(a * 9. + t * .12, t * .16)) * noise(vec2(a * 23. - t * .2, 4.));
  c += mix(c2, vec3(1.), .5) * beam * rays * sun * 1.5 * (1. - p.y * .55);
  float lines = web(p * .55) * .7 + web(p * 1.1 + 3.) * .3;
  c += mix(c2, vec3(1.), .6) * lines * caustics * (sun * .55 + near * .5 + shock * .8 + .04);
  c += c2 * near * (.1 + .25 * smoothstep(.4, 1.2, deep));
  // Plankton glowing in the deep
  vec2 g = p * 26. + vec2(sin(t * .13) * 2., t * .22), cell = floor(g);
  vec2 d = fract(g) - .2 - .6 * hash2(cell);
  float spark = step(.72, hash(cell + 3.)) * exp(-dot(d, d) * 260.) * (.5 + .5 * sin(t * 2. + hash(cell) * 40.));
  c += mix(c2, vec3(1.), .4) * spark * (.25 + 1.3 * smoothstep(.3, 1.2, deep) + shock * 2.);
  c += c2 * shock * .12;
  return c / (1. + max(vec3(0.), c - .45));
}`;

/** @param {object} settings see crazySettings/water.js, read at every frame */
export function startWaterEffects(settings) {
  return startElement(settings, kit => {
    const water = (l, a = 1, h = settings.hue) => `hsl(${h} 90% ${l}% / ${a})`;
    const STEP = 8;
    let height = new Float32Array(2),
      speed = new Float32Array(2),
      tide = settings.level,
      flood = 0;
    const bubbles = [],
      drops = [],
      rings = [],
      fish = [];

    const surface = x => {
      const i = clamp(x / STEP, 0, height.length - 1.001),
        j = Math.floor(i);
      return kit.floor + 4 - tide - height[j] - (height[j + 1] - height[j]) * (i - j);
    };
    const slope = x => (surface(x + 10) - surface(x - 10)) / 20;
    const push = (x, force, width = 3) => {
      const c = Math.round(x / STEP);
      for (let i = Math.max(1, c - width); i <= Math.min(height.length - 2, c + width); i++)
        speed[i] += force * (1 - Math.abs(i - c) / (width + 1));
    };
    const bubble = (x, y, r = between(1.5, 6), extra = {}) => {
      if (bubbles.length < 260 * Math.max(0.4, settings.bubbles) && settings.bubbles)
        bubbles.push({
          x,
          y,
          r,
          vx: 0,
          vy: 0,
          seed: Math.random() * 9,
          life: between(2, 7),
          ...extra,
        });
    };
    const drop = (x, y, vx, vy, r = between(1.2, 3.4)) => {
      if (drops.length < 260) drops.push({ x, y, vx, vy, r });
    };
    const splash = (x, y, power = 1) => {
      power *= settings.click;
      if (!power) return;
      kit.wave(x, y, power);
      rings.push({ x, y, age: 0, power });
      for (let i = 0; i < 22 * power; i++) {
        const a = between(-2.7, -0.44),
          v = between(120, 430) * Math.sqrt(power);
        drop(x, y, Math.cos(a) * v, Math.sin(a) * v);
      }
      for (let i = 0; i < 12 * power; i++)
        bubble(x + between(-14, 14), y + between(-8, 8), between(1.5, 7), {
          vx: between(-120, 120),
          vy: between(-60, 60),
        });
      push(x, y > surface(x) ? -240 * power : 150 * power, 6);
    };

    // ----- The rubber duck -----
    const duck = { x: 0, vx: 20, y: 0, vy: 0, a: 0, flip: 0, face: 1 };
    const drawDuck = (g, dt) => {
      if (!settings.duck || (tide < 8 && !flood)) return;
      if (!duck.x) duck.x = kit.w * 0.6;
      const top = surface(duck.x),
        lean = slope(duck.x);
      duck.vx += (lean * 240 + (duck.face * 14 - duck.vx) * 0.5) * dt;
      if (kit.pointer && Math.abs(kit.pointer.y - top) < 60) {
        const d = duck.x - kit.pointer.x;
        if (Math.abs(d) < 90) duck.vx += Math.sign(d || 1) * 260 * dt;
      }
      duck.x += duck.vx * dt;
      if (duck.x < 26 || duck.x > kit.w - 26) {
        duck.x = clamp(duck.x, 26, kit.w - 26);
        duck.vx *= -0.8;
        duck.face *= -1;
      }
      if (duck.flip > 0) {
        duck.vy += 900 * dt;
        duck.y += duck.vy * dt;
        duck.a += dt * 11 * duck.face;
        if (duck.y > top && duck.vy > 0) {
          duck.flip = 0;
          duck.a = 0;
          push(duck.x, -260, 5);
          for (let i = 0; i < 16; i++) drop(duck.x, top, between(-170, 170), between(-300, -80));
        }
      } else {
        duck.y += (top - duck.y) * Math.min(1, dt * 12);
        duck.a += (Math.atan(lean) - duck.a) * Math.min(1, dt * 8);
      }
      const size = settings.duck;
      g.save();
      g.translate(duck.x, duck.y - 6 * size);
      g.rotate(duck.a);
      g.scale(duck.face * size, size);
      g.fillStyle = '#ffd43b';
      g.beginPath();
      g.moveTo(-17, -6);
      g.quadraticCurveTo(-14, 10, 2, 10);
      g.quadraticCurveTo(17, 10, 15, -2);
      g.quadraticCurveTo(4, -6, -5, -3);
      g.quadraticCurveTo(-11, -2, -17, -6);
      g.fill();
      g.beginPath();
      g.arc(9, -11, 8, 0, 6.283);
      g.fill();
      g.fillStyle = '#f5b60a';
      g.beginPath();
      g.ellipse(-2, 1, 7, 4, -0.2, 0, 6.283);
      g.fill();
      g.fillStyle = '#ff7a2f';
      g.beginPath();
      g.moveTo(15, -13);
      g.quadraticCurveTo(24, -11, 15, -7);
      g.fill();
      g.fillStyle = '#1b1b2b';
      g.beginPath();
      g.arc(11, -13, 1.6, 0, 6.283);
      g.fill();
      g.restore();
    };

    // ----- Fish -----
    const drawFish = (g, dt, t) => {
      while (fish.length < settings.fish)
        fish.push({
          x: between(0, kit.w),
          y: between(60, kit.h - 80),
          vx: between(-60, 60),
          vy: 0,
          s: between(0.7, 1.5),
          hue: between(-30, 200),
          seed: Math.random() * 99,
        });
      fish.length = settings.fish;
      for (const f of fish) {
        const turn = Math.sin(t * 0.4 + f.seed) * 0.6 + Math.sin(t * 0.13 + f.seed * 3);
        f.vx += Math.sign(turn) * 40 * dt;
        f.vy += (Math.sin(t * 0.7 + f.seed * 2) * 26 - f.vy) * dt;
        if (kit.pointer) {
          const dx = f.x - kit.pointer.x,
            dy = f.y - kit.pointer.y,
            d = Math.hypot(dx, dy) || 1;
          if (d < 130) {
            const force = (1 - d / 130) * 1500 * dt;
            f.vx += (dx / d) * force;
            f.vy += (dy / d) * force;
          }
        }
        if (f.x < 40) f.vx += 130 * dt;
        if (f.x > kit.w - 40) f.vx -= 130 * dt;
        if (f.y < 70) f.vy += 130 * dt;
        if (f.y > kit.floor - 12) f.vy -= 200 * dt;
        const fast = Math.hypot(f.vx, f.vy),
          limit = 75;
        if (fast > limit) {
          f.vx -= f.vx * (1 - limit / fast) * dt * 3;
          f.vy -= f.vy * (1 - limit / fast) * dt * 3;
        }
        f.x += f.vx * dt;
        f.y += f.vy * dt;
        if (Math.random() < dt * 0.12) bubble(f.x, f.y, between(1, 2.5));
        const wag = Math.sin(t * (6 + fast * 0.06) + f.seed) * 0.5;
        g.save();
        g.translate(f.x, f.y);
        g.scale(f.vx < 0 ? -f.s : f.s, f.s);
        g.rotate(clamp(f.vy / 160, -0.6, 0.6));
        g.globalAlpha = 0.9 * kit.dim;
        g.fillStyle = `hsl(${settings.hue2 + f.hue} 88% 62%)`;
        g.beginPath();
        g.moveTo(-7, 0);
        g.lineTo(-15, -6 + wag * 5);
        g.lineTo(-13, wag * 4);
        g.lineTo(-15, 6 + wag * 5);
        g.fill();
        g.beginPath();
        g.ellipse(0, 0, 10, 5.4, 0, 0, 6.283);
        g.fill();
        g.fillStyle = '#ffffff70';
        g.fillRect(-3, -4.6, 2, 9.2);
        g.fillRect(1.6, -4.8, 1.6, 9.6);
        g.fillStyle = '#fff';
        g.beginPath();
        g.arc(6, -1.4, 1.9, 0, 6.283);
        g.fill();
        g.fillStyle = '#10131f';
        g.beginPath();
        g.arc(6.5, -1.4, 1, 0, 6.283);
        g.fill();
        g.restore();
      }
    };

    const drawBubble = (g, x, y, r, alpha = 1) => {
      g.globalAlpha = alpha;
      g.fillStyle = water(80, 0.13, settings.hue2);
      g.strokeStyle = water(88, 0.8, settings.hue2);
      g.lineWidth = Math.max(0.6, r * 0.13);
      g.beginPath();
      g.arc(x, y, r, 0, 6.283);
      g.fill();
      g.stroke();
      g.fillStyle = '#fffc';
      g.beginPath();
      g.arc(x - r * 0.35, y - r * 0.4, r * 0.2, 0, 6.283);
      g.fill();
    };

    const drawTide = (g, t, back) => {
      const n = height.length;
      // The status bar stays dry, except during a tsunami
      const bottom = flood || tide > kit.h * 0.6 ? kit.h : kit.floor;
      g.beginPath();
      g.moveTo(0, bottom);
      for (let i = 0; i < n; i++) {
        const x = i * STEP;
        g.lineTo(x, surface(back ? kit.w - x : x) + (back ? -4 + Math.sin(x * 0.02 - t) * 2 : 0));
      }
      g.lineTo(kit.w, bottom);
      g.closePath();
      const top = kit.floor - tide - 10;
      const fill = g.createLinearGradient(0, top, 0, kit.h);
      fill.addColorStop(0, water(58, back ? 0.2 : 0.36, settings.hue2));
      fill.addColorStop(1, water(28, back ? 0.2 : 0.42));
      g.fillStyle = fill;
      g.fill();
      if (back) return;
      g.strokeStyle = water(90, 0.85, settings.hue2);
      g.lineWidth = 1.8;
      g.beginPath();
      for (let i = 0; i < n; i++) g[i ? 'lineTo' : 'moveTo'](i * STEP, surface(i * STEP));
      g.stroke();
    };

    let walked = 0;
    return {
      fragment: SEA,
      scale: 0.6,
      uniforms: () => ({ rays: settings.rays, caustics: settings.caustics }),
      onResize() {
        height = new Float32Array(Math.ceil(kit.w / STEP) + 2);
        speed = new Float32Array(height.length);
      },
      onPress(x, y, target) {
        if (settings.duck && Math.hypot(x - duck.x, y - duck.y) < 34) {
          duck.flip = 1;
          duck.vy = -520;
        }
        splash(x, y, target.closest?.('button') ? 1.1 : 0.7);
      },
      onMove(x, y) {
        walked += settings.wake;
        if (walked > 6) {
          walked = 0;
          bubble(x + between(-5, 5), y + between(0, 14), between(1, 3.6));
        }
        if (Math.abs(y - surface(x)) < 22) push(x, 34 * settings.wake, 2);
      },
      onType(box) {
        for (let i = 0; i < 5; i++)
          bubble(box.left + Math.random() * box.width, box.top + box.height / 2);
      },
      onWhole(box) {
        const x = box.x + box.width / 2;
        for (let i = 0; i < 12; i++)
          kit.after(i * 60, () => {
            for (let j = 0; j < 7; j++)
              drop(x, box.y + box.height / 2, between(-70, 70), between(-620, -380));
          });
        kit.wave(x, box.y, 1.4);
      },
      onUpload(box, rate) {
        if (Math.random() < settings.traffic * clamp(0.05 + rate / 5000, 0, 0.3))
          bubble(
            box.x + Math.random() * box.width,
            box.y + box.height / 2,
            between(2, 3 + clamp(rate / 500, 0, 5))
          );
      },
      onView() {
        for (let i = 0; i < 90 * settings.bubbles; i++)
          kit.after(i * 7, () =>
            bubble(Math.random() * kit.w, kit.h + 10, between(2, 11), {
              life: 5,
              vy: between(-420, -160),
            })
          );
        for (let i = 1; i < speed.length - 1; i++)
          speed[i] += Math.sin((i / speed.length) * 6.283) * 130;
      },
      onLogo: () => tsunami(),
      button(g, w, h, t, age) {
        g.fillStyle = water(12);
        g.fillRect(0, 0, w, h);
        const full =
          settings.fill *
          (1 - Math.exp(-age * 4)) *
          (1 + 0.18 * Math.exp(-age * 3) * Math.sin(age * 13));
        for (const [shift, light, alpha] of [
          [2, 46, 0.6],
          [0, 56, 0.75],
        ]) {
          g.fillStyle = water(light, alpha, shift ? settings.hue : settings.hue2);
          g.beginPath();
          g.moveTo(0, h);
          for (let x = 0; x <= w; x += 4)
            g.lineTo(
              x,
              h -
                h * full +
                Math.sin(x * 0.09 + t * 5 + shift * 2) * h * 0.07 * (1 + 2 * Math.exp(-age * 2)) -
                shift
            );
          g.lineTo(w, h);
          g.fill();
        }
        for (let i = 0; i < Math.max(3, w / 9); i++) {
          const k = (t * (0.4 + (i % 5) * 0.13) + i * 0.37) % 1;
          if (k < full)
            drawBubble(
              g,
              ((i * 61.8) % w) + Math.sin(t * 3 + i) * 2,
              h - h * k,
              1 + (i % 4) * 0.8,
              0.9
            );
        }
      },
      paint(g, dt, t) {
        // ----- Springs that carry the waves -----
        const wanted = flood ? kit.h * 1.08 : settings.level * kit.dim ** 0.3;
        tide += (wanted - tide) * Math.min(1, dt * (flood ? 1.9 : 2.4));
        const n = height.length;
        for (let step = 0; step < 2; step++) {
          const d = dt / 2;
          for (let i = 1; i < n - 1; i++)
            speed[i] +=
              ((height[i - 1] + height[i + 1] - 2 * height[i]) * 900 -
                height[i] * 12 -
                speed[i] * 0.9) *
              d;
          for (let i = 1; i < n - 1; i++) height[i] = clamp(height[i] + speed[i] * d, -90, 90);
          height[0] = height[1];
          height[n - 1] = height[n - 2];
        }
        for (let i = 1; i < n - 1; i++)
          speed[i] +=
            Math.sin(i * 0.09 + t * 1.7) * Math.sin(t * 0.6 + i * 0.013) * 26 * settings.swell * dt;

        // ----- A wave runs in the hovered row -----
        const row = kit.rowBox();
        if (row && settings.row) {
          g.save();
          g.transform(...row.matrix);
          g.fillStyle = water(60, 0.24 * Math.min(1.6, settings.row), settings.hue2);
          g.strokeStyle = water(86, 0.8, settings.hue2);
          g.lineWidth = 1.4;
          const small = settings.row * Math.min(1, row.h / 32);
          const line = x =>
            row.y +
            row.h * 0.24 +
            Math.sin(x * 0.028 - t * 3.4) * 3.4 * small +
            Math.sin(x * 0.011 + t * 1.9) * 2.6 * small;
          g.beginPath();
          for (let x = row.x; x <= row.x + row.w; x += 7) g.lineTo(x, line(x));
          g.stroke();
          g.lineTo(row.x + row.w, row.y + row.h);
          g.lineTo(row.x, row.y + row.h);
          g.fill();
          g.restore();
        }

        if (kit.dim === 1) drawFish(g, dt, t);
        g.globalAlpha = kit.dim;
        if (tide > 1) drawTide(g, t, true);
        drawDuck(g, dt);
        g.globalAlpha = kit.dim;
        if (tide > 1) drawTide(g, t, false);

        // ----- Bubbles -----
        for (let i = bubbles.length - 1; i >= 0; i--) {
          const b = bubbles[i];
          b.life -= dt;
          b.vy += (-46 - b.r * 9 - b.vy) * Math.min(1, dt * 2);
          b.vx += (Math.sin(t * 3 + b.seed) * 22 - b.vx) * Math.min(1, dt * 2);
          b.x += b.vx * dt;
          b.y += b.vy * dt;
          if (b.y < 40 || b.life <= 0) {
            rings.push({ x: b.x, y: b.y, age: 0, power: 0.12 + b.r * 0.025, pop: true });
            bubbles.splice(i, 1);
          } else drawBubble(g, b.x, b.y, b.r, kit.dim);
        }
        g.globalAlpha = 1;

        // ----- Drops -----
        g.fillStyle = water(80, 0.95, settings.hue2);
        for (let i = drops.length - 1; i >= 0; i--) {
          const p = drops[i];
          p.vy += 1000 * dt;
          p.x += p.vx * dt;
          p.y += p.vy * dt;
          const top = tide > 1 ? surface(p.x) : kit.floor;
          if (p.vy > 0 && p.y > top) {
            push(p.x, -p.r * 22, 1);
            drops.splice(i, 1);
            continue;
          }
          const a = Math.atan2(p.vy, p.vx),
            long = 1 + Math.min(1.8, Math.hypot(p.vx, p.vy) / 330);
          g.beginPath();
          g.ellipse(p.x, p.y, p.r * long, p.r, a, 0, 6.283);
          g.fill();
        }

        // ----- Rings -----
        for (let i = rings.length - 1; i >= 0; i--) {
          const r = rings[i];
          r.age += dt;
          const life = r.pop ? 0.35 : 1.1;
          if (r.age > life) {
            rings.splice(i, 1);
            continue;
          }
          g.strokeStyle = water(86, 1 - r.age / life, settings.hue2);
          for (let j = 0; j < (r.pop ? 1 : 3); j++) {
            const k = r.age / life - j * 0.16;
            if (k <= 0) continue;
            g.lineWidth = 2.4 * (1 - k) + 0.3;
            g.beginPath();
            g.ellipse(
              r.x,
              r.y,
              (r.pop ? 44 : 110) * r.power ** 0.6 * k ** 0.6,
              (r.pop ? 44 : 62) * r.power ** 0.6 * k ** 0.6,
              0,
              0,
              6.283
            );
            g.stroke();
          }
        }
      },
      actions: {
        tsunami: () => tsunami(),
        duck() {
          duck.flip = 1;
          duck.vy = -640;
        },
        storm() {
          for (let i = 0; i < 9; i++)
            kit.after(i * 170, () => splash(Math.random() * kit.w, between(60, kit.floor), 1.3));
        },
      },
    };

    // The sea rises above the window, everything floats, then it is drained
    function tsunami() {
      if (flood) return;
      flood = 1;
      for (let i = 1; i < speed.length - 1; i++) speed[i] += 260 * Math.exp(-i / 14);
      kit.scatter(
        () => {
          const a = between(-5, 5);
          return [
            { transform: 'none' },
            { transform: 'none', offset: 0.14, easing: 'ease-in-out' },
            {
              transform: `translate(${between(-40, 40)}px, ${between(-50, 10)}px) rotate(${a}deg)`,
              offset: 0.36,
              easing: 'ease-in-out',
            },
            {
              transform: `translate(${between(-50, 50)}px, ${between(-20, 40)}px) rotate(${-a}deg)`,
              offset: 0.62,
              easing: 'ease-in-out',
            },
            { transform: 'none' },
          ];
        },
        5200,
        300
      );
      for (let i = 0; i < 40; i++)
        kit.after(500 + i * 60, () =>
          bubble(Math.random() * kit.w, kit.h, between(3, 14), { life: 6 })
        );
      kit.after(3300, () => (flood = 0));
    }
  });
}
