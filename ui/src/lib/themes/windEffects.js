/**
 * Effects of the Crazy Wind theme. Clouds drift behind the interface, higher views are closer to the
 * stars. Leaves, seeds and paper planes are carried by a wind that the pointer stirs up.
 * The styles are in wind.css. Loaded by themeStore only while the theme is selected.
 */
import { between, clamp, startElement } from './crazyElement.js';

const SKY = `
uniform float speed, clouds;
vec3 picture(vec2 s, vec2 p, float shock, float near) {
  float up = view + (1. - p.y) * .35;
  vec3 horizon = mix(c1, c2, .55) * .75, zenith = c1 * vec3(.13, .16, .3);
  vec3 c = mix(horizon, zenith, smoothstep(-.1, 1.15, up)) * (.3 + light * .95);
  vec2 d = p - vec2(1.35, .3 + view * .5);
  c += mix(c2, vec3(1., .92, .75), .6) * exp(-dot(d, d) * 5.) * .5 * light;
  // Stars, once above the clouds
  vec2 g = p * 34., cell = floor(g), q = fract(g) - .2 - .6 * hash2(cell);
  c += step(.86, hash(cell)) * exp(-dot(q, q) * 420.) * smoothstep(.55, 1.2, up) * (.6 + .4 * sin(t * 2. + hash(cell) * 50.));
  float go = t * .035 * speed;
  for (int i = 0; i < 2; i++) {
    float f = float(i);
    vec2 u = vec2(p.x * (1.1 + f * .8) - go * (1. + f), (p.y + view * (1.4 + f)) * (2.1 + f * .9)) + f * 7.;
    u += (fbm(u * 1.6 + go) - .5) * .8;
    float dense = fbm(u) + (noise(u * 7. - go * 3.) - .5) * .12;
    float cloud = smoothstep(.74 - clouds * .42, .95 - clouds * .3, dense + near * .05 - shock * .5);
    float lit = clamp((dense - fbm(u + vec2(-.12, .2))) * 2.6 + .55, 0., 1.);
    vec3 tone = mix(c1 * .42 + .04, mix(c2, vec3(1.), .72), lit) * (.3 + light * .72);
    c = mix(c, tone, cloud * (.5 + .3 * f) * (1. - smoothstep(.75, 1.5, up) * .75));
  }
  return c / (1. + max(vec3(0.), c - .55));
}`;

/** @param {object} settings see crazySettings/wind.js, read at every frame */
export function startWindEffects(settings) {
  return startElement(settings, kit => {
    const air = (l, a = 1, h = settings.hue) => `hsl(${h} 70% ${l}% / ${a})`;
    const things = [],
      planes = [],
      streaks = [],
      twisters = [];
    let gust = 0,
      stir = { x: 0, y: 0 };

    /** Speed of the wind at a point. */
    const wind = (x, y, t) => {
      const strong = settings.speed * (1 + gust * 5 + kit.rate * 0.5);
      let vx = 70 * strong * (1 + 0.5 * Math.sin(y * 0.008 + t * 0.7)),
        vy = 26 * strong ** 0.5 * Math.sin(x * 0.006 + t * 1.1 + y * 0.004);
      if (kit.pointer) {
        const dx = x - kit.pointer.x,
          dy = y - kit.pointer.y,
          k = Math.exp(-(dx * dx + dy * dy) / 16000);
        vx += (stir.x * 0.75 - dy * 1.6) * k;
        vy += (stir.y * 0.75 + dx * 1.6) * k;
      }
      for (const w of twisters) {
        const dx = x - w.x,
          dy = y - w.y,
          d = Math.hypot(dx, dy) + 1,
          k = Math.exp(-d / (170 * w.power)) * w.force;
        vx += (-dy / d) * 720 * k - (dx / d) * 330 * k;
        vy += (dx / d) * 260 * k - (dy / d) * 200 * k - 190 * k;
      }
      return [vx, vy];
    };

    const LEAVES = [24, 38, 12, 88, 350];
    const thing = (extra = {}) => ({
      x: Math.random() * kit.w,
      y: Math.random() * kit.floor,
      vx: 0,
      vy: 0,
      a: Math.random() * 6.28,
      turn: between(-2.4, 2.4),
      flip: Math.random() * 6.28,
      s: between(0.7, 1.5),
      kind: Math.random() < 0.62 ? 0 : Math.random() < 0.6 ? 1 : 2,
      hue: LEAVES[(Math.random() * LEAVES.length) | 0] + between(-8, 8),
      ...extra,
    });
    const twist = (x, y, power = 1) => {
      power *= settings.click;
      if (!power) return;
      twisters.push({
        x,
        y,
        age: 0,
        power: Math.min(2.4, power),
        force: 0,
        long: 1.3 + power * 0.4,
        vx: between(-30, 60),
      });
      if (twisters.length > 6) twisters.shift();
      kit.wave(x, y, power);
      for (let i = 0; i < 12 * power && things.length < 260; i++)
        things.push(
          thing({ x: x + between(-60, 60), y: y + between(-50, 50), brief: between(2.5, 5) })
        );
    };

    const drawThing = (g, p) => {
      g.save();
      g.translate(p.x, p.y);
      g.rotate(p.a);
      g.scale(p.s, p.s * Math.cos(p.flip) || 0.05);
      if (p.kind === 0) {
        g.fillStyle = `hsl(${p.hue} 72% ${50 + 12 * Math.cos(p.flip)}%)`;
        g.beginPath();
        g.moveTo(-9, 0);
        g.quadraticCurveTo(-2, -7, 9, 0);
        g.quadraticCurveTo(-2, 7, -9, 0);
        g.fill();
        g.strokeStyle = '#0004';
        g.lineWidth = 0.8;
        g.beginPath();
        g.moveTo(-12, 0);
        g.lineTo(7, 0);
        g.stroke();
      } else if (p.kind === 1) {
        // Dandelion seed: always hangs under its umbrella
        g.setTransform(kit.dpr, 0, 0, kit.dpr, p.x * kit.dpr, p.y * kit.dpr);
        g.rotate(Math.sin(p.flip) * 0.4);
        g.strokeStyle = '#ffffffd0';
        g.lineWidth = 0.7;
        g.beginPath();
        g.moveTo(0, 8);
        g.lineTo(0, 0);
        for (let i = -4; i <= 4; i++) {
          g.moveTo(0, 0);
          g.lineTo(i * 1.9, -6 + Math.abs(i) * 0.9);
        }
        g.stroke();
        g.fillStyle = '#b98d5a';
        g.fillRect(-0.9, 7, 1.8, 4);
      } else {
        g.fillStyle = `hsl(${settings.hue2 + 160} 85% 84%)`;
        g.beginPath();
        g.ellipse(0, 0, 5.5, 3.4, 0, 0, 6.283);
        g.fill();
      }
      g.restore();
    };

    const drawPlane = (g, p) => {
      g.save();
      g.translate(p.x, p.y);
      g.rotate(Math.atan2(p.vy, p.vx));
      g.scale(p.s, p.s);
      g.fillStyle = '#ffffff';
      g.beginPath();
      g.moveTo(11, 0);
      g.lineTo(-9, -8);
      g.lineTo(-5, 0);
      g.fill();
      g.fillStyle = air(76);
      g.beginPath();
      g.moveTo(11, 0);
      g.lineTo(-5, 0);
      g.lineTo(-9, 5);
      g.fill();
      g.restore();
    };

    // ----- The kite tied to the pointer -----
    const kite = { x: 0, y: 0, vx: 0, vy: 0, tail: [] };
    const drawKite = (g, dt, t) => {
      const size = settings.kite;
      if (!size || !kit.pointer || kit.dim < 1) {
        kite.tail = [];
        return;
      }
      const from = kit.pointer;
      const side = from.x > kit.w - 210 ? -1 : 1;
      const [wx, wy] = wind(kite.x, kite.y, t);
      const goalX = from.x + side * (90 + 30 * size) + Math.sin(t * 1.3) * 24,
        goalY = Math.max(34, from.y - 70 - 26 * size + Math.sin(t * 1.9) * 16);
      if (!kite.tail.length)
        Object.assign(kite, {
          x: goalX,
          y: goalY,
          vx: 0,
          vy: 0,
          tail: Array.from({ length: 12 }, () => ({ x: goalX, y: goalY })),
        });
      kite.vx += ((goalX - kite.x) * 16 - kite.vx * 4 + wx * 0.7) * dt;
      kite.vy += ((goalY - kite.y) * 16 - kite.vy * 4 + wy * 0.7) * dt;
      kite.x += kite.vx * dt;
      kite.y += kite.vy * dt;
      const a = clamp(kite.vx / 420, -0.7, 0.7) + side * 0.32;
      const r = 13 * size;
      g.strokeStyle = '#ffffff90';
      g.lineWidth = 1;
      g.beginPath();
      g.moveTo(from.x, from.y);
      g.quadraticCurveTo((from.x + kite.x) / 2, (from.y + kite.y) / 2 + 26, kite.x, kite.y);
      g.stroke();
      // The tail follows, link after link
      let px = kite.x - Math.sin(a) * r * 1.4,
        py = kite.y + Math.cos(a) * r * 1.4;
      g.strokeStyle = `hsl(${settings.hue2} 80% 70%)`;
      g.lineWidth = 1.6;
      g.beginPath();
      g.moveTo(px, py);
      kite.tail.forEach((link, i) => {
        link.x += (wx * 0.5 + Math.sin(t * 6 - i * 0.7) * 34) * dt;
        link.y += (50 + Math.cos(t * 5 - i * 0.7) * 26) * dt;
        const dx = link.x - px,
          dy = link.y - py,
          d = Math.hypot(dx, dy) || 1,
          long = 5 * size;
        link.x = px + (dx / d) * long;
        link.y = py + (dy / d) * long;
        px = link.x;
        py = link.y;
        g.lineTo(px, py);
      });
      g.stroke();
      kite.tail.forEach((link, i) => {
        if (i % 3 !== 2) return;
        g.fillStyle = `hsl(${settings.hue2 + i * 40} 85% 68%)`;
        g.beginPath();
        for (const k of [-1, 1]) {
          g.moveTo(link.x, link.y);
          g.lineTo(link.x + k * 5 * size, link.y - 3 * size);
          g.lineTo(link.x + k * 5 * size, link.y + 3 * size);
        }
        g.fill();
      });
      g.save();
      g.translate(kite.x, kite.y);
      g.rotate(a);
      const shape = [
        [0, -r],
        [r * 0.8, -r * 0.1],
        [0, r * 1.4],
        [-r * 0.8, -r * 0.1],
      ];
      for (let i = 0; i < 4; i++) {
        g.fillStyle = `hsl(${settings.hue2 + [150, 190, 150, 190][i]} 85% ${i < 2 ? 64 : 56}%)`;
        g.beginPath();
        g.moveTo(0, -r * 0.1);
        g.lineTo(...shape[i]);
        g.lineTo(...shape[(i + 1) % 4]);
        g.fill();
      }
      // The two "+" of the logo
      g.fillStyle = '#fff';
      for (const y of [-r * 0.12, r * 0.5]) {
        g.fillRect(-r * 0.22, y - r * 0.06, r * 0.44, r * 0.12);
        g.fillRect(-r * 0.06, y - r * 0.22, r * 0.12, r * 0.44);
      }
      g.restore();
    };

    const blow = (power = 1) => {
      gust = Math.min(2, gust + power);
      for (let i = 0; i < 46 * power && things.length < 260; i++)
        things.push(thing({ x: between(-400, 0), brief: between(3, 6) }));
    };
    let blown = false;
    const storm = () => {
      if (blown) return;
      blown = true;
      blow(1.6);
      kit.scatter(
        () => {
          const y = between(-260, 160),
            a = between(120, 520);
          return [
            { transform: 'none', easing: 'cubic-bezier(.6,0,.9,.5)' },
            {
              transform: `translate(24px, -4px) rotate(3deg)`,
              offset: 0.1,
              easing: 'cubic-bezier(.7,0,1,.7)',
            },
            { transform: `translate(${kit.w * 1.2}px, ${y}px) rotate(${a}deg)`, offset: 0.4 },
            {
              transform: `translate(${-kit.w * 1.2}px, ${y / 2}px) rotate(${-a / 3}deg)`,
              offset: 0.401,
            },
            {
              transform: `translate(${-kit.w * 1.2}px, ${y / 2}px) rotate(${-a / 3}deg)`,
              offset: 0.56,
              easing: 'cubic-bezier(.1,.9,.3,1.15)',
            },
            { transform: 'none' },
          ];
        },
        3600,
        700
      );
      kit.after(4400, () => (blown = false));
    };

    let walked = null;
    return {
      fragment: SKY,
      scale: 0.5,
      uniforms: () => ({ speed: settings.speed, clouds: settings.clouds * 1.5 }),
      styles: () => ({ sway: settings.sway }),
      onPress: (x, y, target) => twist(x, y, target.closest?.('button') ? 1 : 0.7),
      onMove(x, y) {
        const now = performance.now();
        if (walked) {
          const dt = Math.max(8, now - walked.now) / 1000;
          stir.x += (clamp((x - walked.x) / dt, -1500, 1500) - stir.x) * 0.3;
          stir.y += (clamp((y - walked.y) / dt, -1500, 1500) - stir.y) * 0.3;
        }
        walked = { x, y, now };
      },
      onType(box) {
        if (things.length < 200)
          things.push(
            thing({ kind: 1, x: box.left + Math.random() * box.width, y: box.top, brief: 4 })
          );
      },
      onWhole(box) {
        for (let i = 0; i < 9; i++)
          planes.push({
            x: box.x,
            y: box.y + box.height / 2,
            vx: between(60, 260),
            vy: between(-260, 40),
            s: between(0.9, 1.5),
            age: 0,
            seed: i,
          });
        twist(box.x + box.width / 2, box.y, 1.2);
      },
      onUpload(box, rate) {
        if (
          planes.length < 40 &&
          Math.random() < settings.traffic * clamp(0.01 + rate / 30000, 0, 0.09)
        )
          planes.push({
            x: box.x + box.width * 0.4,
            y: box.y + box.height / 2,
            vx: 60,
            vy: between(-70, -20),
            s: between(0.7, 1.05),
            age: 0,
            seed: Math.random() * 9,
          });
      },
      onView: () => blow(1),
      onLogo: storm,
      button(g, w, h, t, age) {
        const fill = g.createLinearGradient(0, 0, 0, h);
        fill.addColorStop(0, air(46));
        fill.addColorStop(1, air(26));
        g.fillStyle = fill;
        g.fillRect(0, 0, w, h);
        // A pinwheel gathering speed
        const r = Math.max(h * 0.62, Math.min(w * 0.3, h * 1.1)),
          a = settings.fill * age ** 2 * 5 * Math.min(1, 2 / (age + 0.1));
        g.save();
        g.translate(w / 2, h / 2);
        g.rotate(a);
        for (let i = 0; i < 6; i++) {
          g.rotate(6.283 / 6);
          g.fillStyle = `hsl(${settings.hue2 + (i % 2) * 150} 80% 62% / 0.75)`;
          g.beginPath();
          g.moveTo(0, 0);
          g.quadraticCurveTo(r * 0.6, -r * 0.75, r, 0);
          g.fill();
        }
        g.restore();
        g.strokeStyle = '#ffffffb0';
        g.lineWidth = 1;
        for (let i = 0; i < 5; i++) {
          const x = ((t * (1.2 + i * 0.23) + i * 0.4) % 1.5) * w * 1.3 - w * 0.4,
            y = ((i + 0.7) / 5.4) * h;
          g.beginPath();
          g.moveTo(x, y);
          g.lineTo(x + w * 0.25, y);
          g.stroke();
        }
      },
      paint(g, dt, t) {
        gust = Math.max(0, gust - dt * 0.9);
        stir.x *= 1 - Math.min(1, dt * 5);
        stir.y *= 1 - Math.min(1, dt * 5);
        for (let i = twisters.length - 1; i >= 0; i--) {
          const w = twisters[i];
          w.age += dt;
          w.x += w.vx * dt;
          w.force = Math.sin(Math.min(1, w.age / w.long) * Math.PI);
          if (w.age > w.long) twisters.splice(i, 1);
        }

        // ----- Lines drawn by the wind -----
        while (streaks.length < settings.lines)
          streaks.push({ x: 0, y: 0, path: [], loop: 0, life: Math.random() * -2 });
        streaks.length = settings.lines;
        for (const s of streaks) {
          s.life -= dt;
          if (s.life < 0 && !s.path.length && s.life > -900) {
            if (Math.random() < dt * 0.9)
              Object.assign(s, {
                x: between(-60, kit.w * 0.75),
                y: between(50, kit.floor - 30),
                life: between(1, 2.4),
                loop: 0,
                a: 0,
                path: [],
                fast: between(3.4, 5.5),
              });
          }
          if (s.life > 0) {
            const [vx, vy] = wind(s.x, s.y, t);
            if (!s.loop && Math.random() < dt * 0.7) s.loop = 6.283;
            if (s.loop > 0) {
              const turn = Math.min(s.loop, dt * 9);
              s.loop -= turn;
              s.a -= turn;
            }
            const v = Math.hypot(vx, vy) * s.fast * (s.loop > 0 ? 0.55 : 1),
              a = Math.atan2(vy, vx) + s.a;
            s.x += Math.cos(a) * v * dt;
            s.y += Math.sin(a) * v * dt;
            s.path.push([s.x, s.y]);
          }
          if (s.path.length > 26 || (s.life <= 0 && s.path.length)) s.path.shift();
          for (let i = 1; i < s.path.length; i++) {
            g.strokeStyle = `rgba(255,255,255,${(i / s.path.length) * 0.55 * kit.dim})`;
            g.lineWidth = (i / s.path.length) * 2.2;
            g.beginPath();
            g.moveTo(...s.path[i - 1]);
            g.lineTo(...s.path[i]);
            g.stroke();
          }
        }

        // ----- The hovered row is in the draught -----
        const row = kit.rowBox();
        if (row && settings.row) {
          g.save();
          g.transform(...row.matrix);
          const long = Math.min(200, row.w * 0.6);
          g.lineWidth = 1.3;
          for (let i = 0; i < 9 * settings.row; i++) {
            const k = (t * (0.35 + (i % 4) * 0.13) + i * 0.29) % 1,
              x = row.x + k * (row.w + long) - long,
              y = row.y + row.h * (0.14 + ((i * 0.37) % 0.76));
            const from = Math.max(row.x, x),
              to = Math.min(row.x + row.w, x + long * 0.65);
            if (to < from) continue;
            g.strokeStyle = `rgba(255,255,255,${0.42 * Math.sin(k * Math.PI)})`;
            g.beginPath();
            g.moveTo(from, y);
            g.quadraticCurveTo((from + to) / 2, y + Math.sin(t * 5 + i) * 4, to, y);
            g.stroke();
          }
          g.restore();
        }

        // ----- Twisters: stacked rings -----
        for (const w of twisters)
          for (let i = 0; i < 15; i++) {
            const k = i / 14,
              r = (5 + 62 * k ** 1.5) * w.power * w.force;
            const x = w.x + Math.sin(t * 6 + k * 5) * 13 * k * w.power,
              y = w.y + 26 - k * 135 * w.power * w.force;
            g.strokeStyle = air(88, (0.65 - k * 0.38) * w.force);
            g.lineWidth = 2.2;
            g.beginPath();
            g.ellipse(x, y, r, r * 0.27, 0, t * 13 + i, t * 13 + i + 4.7);
            g.stroke();
          }

        // ----- Everything that flies -----
        const steady = things.filter(p => !p.brief).length;
        for (let i = steady; i < settings.leaves; i++) things.push(thing());
        let extra = steady - settings.leaves;
        for (let i = things.length - 1; i >= 0; i--) {
          const p = things[i];
          const [vx, vy] = wind(p.x, p.y, t),
            follow = Math.min(1, dt * (p.kind === 1 ? 3.4 : 2.1));
          p.vx += (vx - p.vx) * follow;
          p.vy += (vy + (p.kind === 1 ? 5 : 17) - p.vy) * follow;
          p.x += p.vx * dt;
          p.y += p.vy * dt;
          p.a += p.turn * dt * (1 + Math.abs(p.vx) / 160);
          p.flip += dt * (1.6 + Math.abs(p.vy) / 50);
          if (p.brief) p.brief -= dt;
          else if (extra > 0) {
            extra -= 1;
            things.splice(i, 1);
            continue;
          }
          const out = p.x > kit.w + 30 || p.x < -460 || p.y > kit.floor + 20 || p.y < -80;
          if (p.brief < 0 || (p.brief && out)) {
            things.splice(i, 1);
            continue;
          }
          if (out)
            Object.assign(p, {
              x: p.x > kit.w ? -20 : Math.random() * kit.w,
              y: p.x > kit.w ? Math.random() * kit.floor : -30,
              vy: 0,
            });
          g.globalAlpha = (p.brief ? Math.min(1, p.brief) : 1) * kit.dim;
          drawThing(g, p);
        }
        for (let i = planes.length - 1; i >= 0; i--) {
          const p = planes[i];
          p.age += dt;
          const [vx, vy] = wind(p.x, p.y, t);
          p.vx += (150 + vx * 1.5 - p.vx) * dt * 0.9;
          p.vy += (-46 + vy + Math.sin(p.age * 2.2 + p.seed) * 85 - p.vy) * dt * 1.6;
          p.x += p.vx * dt;
          p.y += p.vy * dt;
          if (p.x > kit.w + 30 || p.y < -30 || p.y > kit.h + 30 || p.age > 14) {
            planes.splice(i, 1);
            continue;
          }
          g.globalAlpha = Math.min(1, p.age * 4) * kit.dim;
          drawPlane(g, p);
        }
        g.globalAlpha = 1;
        drawKite(g, dt, t);
      },
      actions: {
        gust: () => blow(1.6),
        storm,
        twister() {
          for (let i = 0; i < 4; i++)
            kit.after(i * 260, () => twist(kit.w * (0.2 + i * 0.2), kit.h * 0.6, 2));
        },
      },
    };
  });
}
