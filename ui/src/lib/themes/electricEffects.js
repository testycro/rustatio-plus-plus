/**
 * Effects of the Crazy Electric theme. Current runs in a circuit behind the interface, the pointer
 * is a Tesla coil, and a hamster produces the electricity. Flashes are soft and never close
 * together. The styles are in electric.css. Loaded by themeStore only while the theme is selected.
 */
import { between, clamp, startElement } from './crazyElement.js';

const CIRCUIT = `
uniform float circuit, plasma, flash, traffic;
float wire(vec2 p, float lane, out float along) {
  vec2 cell = floor(p), f = fract(p) - .5;
  float turn = hash(cell + lane);
  along = 0.;
  float d;
  if (turn < .36) { d = abs(f.y); along = p.x; }
  else if (turn < .6) { d = abs(f.x); along = p.y; }
  else if (turn < .8) { d = f.x + f.y > 0. ? max(abs(f.x + f.y - .5) * .7, 0.) : abs(f.x + f.y + .5) * .7; along = f.x - f.y + cell.x; }
  else { d = min(abs(length(f) - .17), 9.); along = 0.; }
  return d;
}
vec3 picture(vec2 s, vec2 p, float shock, float near) {
  vec3 c = c1 * .035 + c2 * .02 * (1. - p.y);
  float cloud = fbm(p * 2.1 + vec2(t * .05, -t * .03) + fbm(p * 3. - t * .06));
  float veins = pow(1. - abs(cloud * 2. - 1.), 14.);
  c += mix(c2, c1, cloud) * (cloud * cloud * .28 + veins * .75) * plasma * (.35 + light * .8 + awake * .3);
  vec2 q = p + vec2(0., view * 1.6);
  for (int i = 0; i < 2; i++) {
    float f = float(i), along;
    float d = wire(q * (11. + f * 9.) + f * 3.3, f * 7., along);
    float line = smoothstep(.055, .02, d), halo = exp(-d * 13.);
    float who = hash(floor(q * (11. + f * 9.) + f * 3.3).yx * vec2(1., 0.) + f);
    float beat = fract(along * .21 - t * (.35 + traffic * 1.4) * (.5 + who) + who * 9.);
    float pulse = smoothstep(.86, 1., beat);
    float on = .16 + light * .22 + near * 1.1 + shock * 1.9 + awake * .15;
    c += (c1 * (line * on + halo * pulse * .8) + vec3(1.) * line * pulse * 1.1) * circuit * (1. - f * .55);
  }
  c += c1 * near * .1;
  c += mix(c2, vec3(1.), .5) * flash * (.12 + cloud * .5);
  return c / (1. + max(vec3(0.), c - .7));
}`;

/** @param {object} settings see crazySettings/electric.js, read at every frame */
export function startElectricEffects(settings) {
  return startElement(settings, kit => {
    const volt = (l, a = 1, h = settings.hue) => `hsl(${h} 100% ${l}% / ${a})`;
    const bolts = [],
      sparks = [],
      wires = [],
      rings = [];
    let flash = 0,
      lastFlash = -9,
      now = 0,
      targets = [],
      targetTimer = 0,
      arcTimer = 0;

    /** Points of a lightning bolt: each half is moved aside, again and again. */
    const jag = (x1, y1, x2, y2, rough = 0.2) => {
      let points = [
        [x1, y1],
        [x2, y2],
      ];
      let shift = Math.hypot(x2 - x1, y2 - y1) * rough;
      while (shift > 3) {
        const next = [points[0]];
        for (let i = 1; i < points.length; i++) {
          const [ax, ay] = points[i - 1],
            [bx, by] = points[i],
            l = Math.hypot(bx - ax, by - ay) || 1,
            off = between(-shift, shift);
          next.push(
            [(ax + bx) / 2 - ((by - ay) / l) * off, (ay + by) / 2 + ((bx - ax) / l) * off],
            points[i]
          );
        }
        points = next;
        shift *= 0.52;
      }
      return points;
    };
    const bolt = (x1, y1, x2, y2, extra = {}) => {
      if (bolts.length > 60) return;
      const b = {
        ends: [x1, y1, x2, y2],
        wide: 2,
        life: 0.26,
        age: 0,
        redraw: 0,
        hue: Math.random() < 0.3 ? settings.hue2 : settings.hue,
        forks: 2,
        ...extra,
      };
      bolts.push(b);
    };
    const shape = b => {
      const main = jag(...b.ends, b.rough);
      b.lines = [[main, 1]];
      const [x1, y1, x2, y2] = b.ends,
        a = Math.atan2(y2 - y1, x2 - x1),
        long = Math.hypot(x2 - x1, y2 - y1);
      for (let i = 0; i < b.forks; i++) {
        const [x, y] = main[(between(0.15, 0.8) * main.length) | 0],
          turn = a + between(-0.9, 0.9),
          l = long * between(0.12, 0.34);
        b.lines.push([jag(x, y, x + Math.cos(turn) * l, y + Math.sin(turn) * l, 0.22), 0.5]);
      }
    };
    const stroke = (g, points, wide, hue, alpha) => {
      for (const [w, l, a] of [
        [5.5, 55, 0.2],
        [2.3, 68, 0.6],
        [0.9, 97, 1],
      ]) {
        g.strokeStyle = volt(l, a * alpha, hue);
        g.lineWidth = wide * w;
        g.beginPath();
        points.forEach(([x, y], i) => g[i ? 'lineTo' : 'moveTo'](x, y));
        g.stroke();
      }
    };
    const spark = (x, y, vx, vy, extra = {}) => {
      if (sparks.length < 300)
        sparks.push({ x, y, vx, vy, life: 1, decay: between(1, 2.4), ...extra });
    };
    // One soft glow at a time, at least a second apart
    const light = power => {
      if (now - lastFlash < 1) return;
      lastFlash = now;
      flash = Math.max(flash, Math.min(1, power));
    };
    const edge = (box, x, y) => [clamp(x, box.left, box.right), clamp(y, box.top, box.bottom)];
    const strike = (x, y, power = 1) => {
      power *= settings.click;
      if (!power) return;
      kit.wave(x, y, power);
      light(0.5 * power);
      rings.push({ x, y, age: 0, size: 80 * Math.sqrt(power) });
      bolt(x + between(-160, 160), -10, x, y, {
        wide: 2.1 * Math.sqrt(power),
        life: 0.4,
        forks: 5,
        rough: 0.13,
      });
      // The current jumps to what is around
      const near = targets
        .map(box => ({ at: edge(box, x, y), box }))
        .map(({ at }) => ({ at, d: Math.hypot(at[0] - x, at[1] - y) }))
        .filter(({ d }) => d > 14 && d < 330)
        .sort((a, b) => a.d - b.d)
        .slice(0, Math.round(4 * power));
      for (const { at } of near) bolt(x, y, ...at, { wide: 1.2, life: 0.32 });
      for (let i = near.length; i < 4 * power; i++) {
        const a = Math.random() * 6.283;
        bolt(x, y, x + Math.cos(a) * between(50, 120), y + Math.sin(a) * between(50, 120), {
          wide: 1.1,
          life: 0.3,
        });
      }
      for (let i = 0; i < 26 * power; i++) {
        const a = Math.random() * 6.283,
          v = between(80, 460) * Math.sqrt(power);
        spark(x, y, Math.cos(a) * v, Math.sin(a) * v - 80);
      }
    };

    // ----- The hamster in its wheel -----
    const pet = { x: 0, y: 0, a: 0, speed: 2, boost: 0 };
    const drawPet = (g, dt) => {
      const size = settings.hamster;
      if (!size) return;
      const r = 21 * size;
      pet.x = Math.min(kit.w - r - 16, kit.w * 0.8);
      pet.y = kit.floor - r - 3;
      pet.boost = Math.max(0, pet.boost - dt * 0.45);
      pet.speed += (2.4 + kit.rate * 9 + pet.boost * 26 - pet.speed) * Math.min(1, dt * 3);
      pet.a += pet.speed * dt;
      if (Math.random() < dt * pet.speed * 0.16) {
        const a = Math.random() * 6.283;
        bolt(
          pet.x + Math.cos(a) * r,
          pet.y + Math.sin(a) * r,
          pet.x + Math.cos(a) * r * between(1.7, 3.2),
          Math.min(kit.floor, pet.y + Math.sin(a) * r * between(1.7, 3.2)),
          { wide: 0.7, life: 0.16, forks: 1 }
        );
      }
      g.save();
      g.globalAlpha = kit.dim;
      g.translate(pet.x, pet.y);
      g.strokeStyle = volt(40);
      g.lineWidth = 3 * size;
      g.beginPath();
      g.moveTo(0, 0);
      g.lineTo(-r * 0.7, r + 3);
      g.moveTo(0, 0);
      g.lineTo(r * 0.7, r + 3);
      g.stroke();
      g.fillStyle = '#0009';
      g.beginPath();
      g.arc(0, 0, r, 0, 6.283);
      g.fill();
      g.strokeStyle = volt(66, 0.55 + pet.boost * 0.4);
      g.lineWidth = 1.3 * size;
      g.beginPath();
      for (let i = 0; i < 8; i++) {
        const a = pet.a + (i / 8) * 6.283;
        g.moveTo(0, 0);
        g.lineTo(Math.cos(a) * r, Math.sin(a) * r);
      }
      g.stroke();
      g.strokeStyle = volt(72);
      g.lineWidth = 2.6 * size;
      g.beginPath();
      g.arc(0, 0, r, 0, 6.283);
      g.stroke();
      g.scale(size, size);
      const run = pet.a * 2.4;
      g.translate(0, 9 + Math.abs(Math.sin(run)) * -1.6);
      g.fillStyle = '#ffb8a8';
      for (const [x, k] of [
        [-5, 0],
        [-3, 3.14],
        [5, 1.57],
        [7, 4.7],
      ]) {
        g.beginPath();
        g.ellipse(x + Math.sin(run + k) * 3, 6, 2.5, 1.6, 0, 0, 6.283);
        g.fill();
      }
      g.fillStyle = '#e8a35c';
      g.beginPath();
      g.ellipse(0, 0, 10.5, 6.8, 0, 0, 6.283);
      g.fill();
      g.beginPath();
      g.ellipse(8, -2.4, 5.8, 5.2, 0, 0, 6.283);
      g.fill();
      g.fillStyle = '#fff1dc';
      g.beginPath();
      g.ellipse(1, 3, 7, 3.4, 0, 0, 6.283);
      g.ellipse(10.5, -0.6, 3, 2.6, 0, 0, 6.283);
      g.fill();
      g.fillStyle = '#c77f43';
      g.beginPath();
      g.arc(5, -7, 2.3, 0, 6.283);
      g.fill();
      g.fillStyle = '#17131c';
      g.beginPath();
      g.arc(9.5, -3.6, 1.3 + pet.boost * 0.7, 0, 6.283);
      g.arc(13.6, -1.2, 0.9, 0, 6.283);
      g.fill();
      // Hair standing on end
      g.strokeStyle = '#c77f43';
      g.lineWidth = 1.1;
      g.beginPath();
      for (let i = -3; i < 4; i++) {
        g.moveTo(i * 2.4, -5.6);
        g.lineTo(i * 2.9 - 1, -8 - pet.boost * 5 - Math.random() * 1.6);
      }
      g.stroke();
      g.restore();
    };

    // ----- Power cut: only the pointer lights the room, then it all comes back -----
    let cut = null;
    const blackout = () => {
      if (cut) return;
      cut = { age: 0 };
      for (let i = 0; i < 26; i++) spark(kit.w / 2, 40, between(-420, 420), between(-80, 260));
    };
    const drawCut = (g, dt) => {
      if (!cut) return;
      const before = cut.age;
      cut.age += dt;
      const a = cut.age;
      // Fades out, one weak return, then the light for good: no strobe
      const dark =
        a < 0.4
          ? a / 0.4
          : a < 3
            ? 1
            : a < 3.4
              ? 1 - (a - 3) * 1.2
              : a < 4
                ? 0.52 + (a - 3.4) * 0.7
                : 1 - (a - 4) / 0.8;
      if (before < 4 && a >= 4) {
        pet.boost = 1;
        kit.wave(kit.w / 2, kit.h / 2, 2.4);
        for (let i = 0; i < 7; i++)
          bolt(between(0, kit.w), 0, between(0, kit.w), kit.floor, {
            wide: 1.4,
            life: 0.6,
            rough: 0.12,
          });
      }
      if (a > 4.8) {
        cut = null;
        return;
      }
      const at = kit.pointer ?? { x: kit.w / 2, y: kit.h / 2 };
      const fill = g.createRadialGradient(at.x, at.y, 20, at.x, at.y, 210);
      fill.addColorStop(0, `rgba(2,3,8,${clamp(dark) * 0.1})`);
      fill.addColorStop(0.55, `rgba(2,3,8,${clamp(dark) * 0.55})`);
      fill.addColorStop(1, `rgba(2,3,8,${clamp(dark) * 0.97})`);
      g.fillStyle = fill;
      g.fillRect(0, 0, kit.w, kit.h);
    };

    return {
      fragment: CIRCUIT,
      scale: 0.7,
      uniforms: () => ({
        circuit: settings.circuit,
        plasma: settings.plasma,
        flash: (flash * settings.flash) / 0.3,
        traffic: kit.rate,
      }),
      onPress(x, y, target) {
        if (settings.hamster && Math.hypot(x - pet.x, y - pet.y) < 28 * settings.hamster)
          pet.boost = 1;
        strike(x, y, target.closest?.('button') ? 1 : 0.7);
      },
      onType(box) {
        const x = box.left + Math.random() * box.width;
        bolt(x, box.top, x + between(-40, 40), box.bottom, { wide: 0.9, life: 0.18, forks: 1 });
        for (let i = 0; i < 5; i++)
          spark(x, box.top + box.height / 2, between(-150, 150), between(-210, -30));
      },
      onWhole(box) {
        const x = box.x + box.width / 2,
          y = box.y + box.height / 2;
        for (let i = 0; i < 3; i++)
          kit.after(i * 230, () => strike(x + between(-60, 60), y + between(-20, 20), 1));
      },
      onUpload(box, rate) {
        if (
          wires.length < 34 &&
          Math.random() < settings.traffic * clamp(0.02 + rate / 14000, 0, 0.13)
        ) {
          // Along the lines and columns, up to the logo
          const x = box.x + box.width * between(0.2, 0.8),
            y = box.y + box.height / 2,
            top = between(38, 78),
            aside = x + between(-90, -20);
          wires.push({
            path: [
              [x, y],
              [aside, y],
              [aside, top],
              [246, top],
              [246, 20],
            ],
            at: 0,
            hue: Math.random() < 0.4 ? settings.hue2 : settings.hue,
          });
        }
      },
      onView() {
        light(0.7);
        for (let i = 0; i < 5 * settings.click; i++)
          bolt(0, between(40, kit.floor), kit.w, between(40, kit.floor), {
            wide: 1.3,
            life: 0.45,
            rough: 0.09,
            forks: 5,
          });
      },
      onLogo: blackout,
      button(g, w, h, t) {
        g.fillStyle = volt(8);
        g.fillRect(0, 0, w, h);
        const cx =
            kit.pointer && kit.lit
              ? clamp(kit.pointer.x - kit.lit.getBoundingClientRect().left, 4, w - 4)
              : w / 2,
          cy = h / 2;
        const fill = g.createRadialGradient(cx, cy, 0, cx, cy, Math.max(w, h) * 0.6);
        fill.addColorStop(0, volt(60, 0.75, settings.hue2));
        fill.addColorStop(0.4, volt(40, 0.4));
        fill.addColorStop(1, volt(20, 0));
        g.fillStyle = fill;
        g.fillRect(0, 0, w, h);
        // A plasma ball: threads from the pointer to the glass
        const n = Math.round(3 + settings.fill * (2 + w / 26));
        for (let i = 0; i < n; i++) {
          const a = (i / n) * 6.283 + Math.sin(t * 0.9 + i * 1.7) * 0.6;
          const reach = Math.min(
            Math.abs((Math.cos(a) > 0 ? w - cx : cx) / (Math.cos(a) || 0.01)),
            Math.abs(h / 2 / (Math.sin(a) || 0.01))
          );
          stroke(
            g,
            jag(cx, cy, cx + Math.cos(a) * reach, cy + Math.sin(a) * reach, 0.15),
            0.55,
            i % 3 ? settings.hue : settings.hue2,
            0.85
          );
        }
      },
      paint(g, dt, t) {
        now = t;
        flash = Math.max(0, flash - dt * 2.4);
        targetTimer -= dt;
        if (targetTimer < 0) {
          targetTimer = 0.5;
          targets = [
            ...document.querySelectorAll(
              '#app button:not(:disabled), #app tbody td:first-child, #app main .bg-card.border'
            ),
          ]
            .map(element => element.getBoundingClientRect())
            .filter(
              box =>
                box.width && box.bottom > 0 && box.top < kit.h && box.right > 0 && box.left < kit.w
            );
        }
        drawCut(g, dt);
        g.globalCompositeOperation = 'lighter';

        // ----- The pointer is a coil -----
        if (kit.pointer && settings.arcs && kit.dim === 1) {
          arcTimer -= dt;
          if (arcTimer < 0) {
            arcTimer = between(0.05, 0.15) / settings.arcs;
            const { x, y } = kit.pointer;
            const near = targets
              .map(box => edge(box, x, y))
              .filter(at => {
                const d = Math.hypot(at[0] - x, at[1] - y);
                return d > 10 && d < settings.reach;
              });
            if (near.length)
              bolt(x, y, ...near[(Math.random() * near.length) | 0], {
                wide: 0.75,
                life: 0.13,
                forks: 1,
              });
            else if (Math.random() < 0.6) {
              const a = Math.random() * 6.283,
                d = between(14, 38);
              bolt(x, y, x + Math.cos(a) * d, y + Math.sin(a) * d, {
                wide: 0.6,
                life: 0.1,
                forks: 0,
              });
            }
          }
        }

        // ----- Current around the hovered row -----
        const row = kit.rowBox();
        if (row && settings.row) {
          g.save();
          g.transform(...row.matrix);
          const around = 2 * (row.w + row.h),
            place = d => {
              d = ((d % around) + around) % around;
              if (d < row.w) return [row.x + d, row.y];
              if (d < row.w + row.h) return [row.x + row.w, row.y + d - row.w];
              if (d < 2 * row.w + row.h)
                return [row.x + row.w - (d - row.w - row.h), row.y + row.h];
              return [row.x, row.y + row.h - (d - 2 * row.w - row.h)];
            };
          g.strokeStyle = volt(60, 0.55);
          g.lineWidth = 1.1;
          g.strokeRect(row.x, row.y, row.w, row.h);
          for (let i = 0; i < 2; i++) {
            const head = t * Math.min(950, around) + (i * around) / 2,
              points = [];
            for (let d = 0; d < Math.min(230, around * 0.2); d += 13) {
              const [x, y] = place(head - d);
              points.push([
                x + between(-2.4, 2.4) * settings.row,
                y + between(-2.4, 2.4) * settings.row,
              ]);
            }
            stroke(g, points, 1, i ? settings.hue2 : settings.hue, 0.95);
          }
          g.restore();
        }

        // ----- Uploads running along the wires -----
        for (let i = wires.length - 1; i >= 0; i--) {
          const w = wires[i];
          w.at += 760 * dt;
          let left = w.at,
            done = true;
          const seen = [];
          for (let j = 1; j < w.path.length; j++) {
            const [ax, ay] = w.path[j - 1],
              [bx, by] = w.path[j],
              l = Math.hypot(bx - ax, by - ay);
            seen.push([ax, ay]);
            if (left < l) {
              seen.push([ax + ((bx - ax) * left) / l, ay + ((by - ay) * left) / l]);
              done = false;
              break;
            }
            left -= l;
          }
          if (done) {
            wires.splice(i, 1);
            for (let j = 0; j < 3; j++) spark(246, 20, between(-90, 90), between(-20, 130));
            continue;
          }
          // Only the last stretch shines
          let tail = 120;
          const [hx, hy] = seen.at(-1);
          for (let j = seen.length - 1; j > 0 && tail > 0; j--) {
            const [ax, ay] = seen[j],
              [bx, by] = seen[j - 1],
              l = Math.hypot(bx - ax, by - ay) || 1,
              k = Math.min(1, tail / l);
            g.strokeStyle = volt(66, clamp(tail / 120) * 0.8 * kit.dim, w.hue);
            g.lineWidth = 1.8;
            g.beginPath();
            g.moveTo(ax, ay);
            g.lineTo(ax + (bx - ax) * k, ay + (by - ay) * k);
            g.stroke();
            tail -= l;
          }
          g.fillStyle = volt(92, kit.dim, w.hue);
          g.beginPath();
          g.arc(hx, hy, 2.6, 0, 6.283);
          g.fill();
        }

        // ----- Bolts: each takes a few shapes before it fades -----
        for (let i = bolts.length - 1; i >= 0; i--) {
          const b = bolts[i];
          b.age += dt;
          if (b.age > b.life) {
            bolts.splice(i, 1);
            continue;
          }
          b.redraw -= dt;
          if (b.redraw < 0) {
            b.redraw = 0.07;
            shape(b);
          }
          for (const [points, thin] of b.lines)
            stroke(g, points, b.wide * thin, b.hue, (1 - b.age / b.life) * kit.dim);
        }
        for (let i = rings.length - 1; i >= 0; i--) {
          const r = rings[i];
          r.age += dt * 2;
          if (r.age > 1) {
            rings.splice(i, 1);
            continue;
          }
          g.strokeStyle = volt(72, 1 - r.age);
          g.lineWidth = 3 * (1 - r.age);
          g.beginPath();
          g.arc(r.x, r.y, r.size * r.age ** 0.5, 0, 6.283);
          g.stroke();
        }
        g.globalCompositeOperation = 'source-over';
        drawPet(g, dt);
        g.globalAlpha = 1;
        g.globalCompositeOperation = 'lighter';
        for (let i = sparks.length - 1; i >= 0; i--) {
          const p = sparks[i];
          p.life -= p.decay * dt;
          if (p.life <= 0) {
            sparks.splice(i, 1);
            continue;
          }
          p.vy += 700 * dt;
          p.x += p.vx * dt;
          p.y += p.vy * dt;
          if (p.y > kit.floor) {
            p.y = kit.floor;
            p.vy *= -0.5;
          }
          g.strokeStyle = volt(60 + p.life * 36, Math.min(1, p.life * 2) * kit.dim);
          g.lineWidth = 1.6;
          g.beginPath();
          g.moveTo(p.x, p.y);
          g.lineTo(p.x - p.vx * 0.025, p.y - p.vy * 0.025);
          g.stroke();
        }
        g.globalCompositeOperation = 'source-over';
      },
      actions: {
        storm() {
          for (let i = 0; i < 8; i++)
            kit.after(i * 330, () => strike(between(60, kit.w - 60), between(120, kit.floor), 1.2));
        },
        blackout,
        hamster: () => (pet.boost = 1),
      },
    };
  });
}
