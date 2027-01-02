/**
 * The drawings around the windows of the Crazy themes, one per theme, placed by crazyFrames.js:
 * - still(g, f, o) paints what does not move, kept as a picture once it has grown
 * - live(g, f, o) is drawn at every frame
 * `f` is the window: its size, place(d) and at(d, shift) for a point of its edge, its corners
 * [index, x, y, direction of the inside, distance], and rnd(i), always the same number for an index.
 * `o` has the time, the size, the amount and the colors, and `tip`, the distance already grown;
 * `reach` is the same but goes on after the end, for what opens behind the tip.
 */
import { maple } from './crazyPlants.js';
import { drawVine, spring } from './natureVines.js';

const TAU = Math.PI * 2;
export const clamp = (v, a = 0, b = 1) => Math.max(a, Math.min(b, v));
export const fract = v => v - Math.floor(v);

const pictures = new Map();
function picture(key, side, paint) {
  let c = pictures.get(key);
  if (!c) {
    if (pictures.size > 300) pictures.clear();
    c = document.createElement('canvas');
    c.width = c.height = side;
    paint(c.getContext('2d'), side);
    pictures.set(key, c);
  }
  return c;
}
/** A soft round light. */
function light(g, x, y, r, hue, alpha, sat = 100) {
  if (alpha <= 0.01) return;
  const h = Math.round((((hue % 360) + 360) % 360) / 5) * 5;
  const c = picture(`light ${h} ${sat}`, 64, l => {
    const f = l.createRadialGradient(32, 32, 0, 32, 32, 32);
    f.addColorStop(0, `hsl(${h} ${sat}% 95%)`);
    f.addColorStop(0.15, `hsl(${h} ${sat}% 78% / .85)`);
    f.addColorStop(0.45, `hsl(${h} ${sat}% 58% / .22)`);
    f.addColorStop(1, `hsl(${h} ${sat}% 50% / 0)`);
    l.fillStyle = f;
    l.fillRect(0, 0, 64, 64);
  });
  const before = g.globalAlpha;
  g.globalCompositeOperation = 'lighter';
  g.globalAlpha = before * clamp(alpha);
  g.drawImage(c, x - r, y - r, r * 2, r * 2);
  g.globalAlpha = before;
  g.globalCompositeOperation = 'source-over';
}
/** A star with four rays. */
function glint(g, x, y, r, alpha) {
  if (alpha <= 0.02) return;
  g.fillStyle = `rgb(255 255 255 / ${clamp(alpha)})`;
  g.beginPath();
  for (let i = 0; i < 8; i++) {
    const a = (i / 8) * TAU,
      l = i % 2 ? r * 0.14 : r;
    g.lineTo(x + Math.cos(a) * l, y + Math.sin(a) * l);
  }
  g.fill();
}
/** Runs along the edge, from `a` to `b`, moved inwards by shift(d). */
function trace(g, f, a, b, shift, step = 6) {
  g.beginPath();
  if (b <= a) return;
  for (let d = a; ;) {
    const [x, y, nx, ny] = f.place(d),
      s = shift(d);
    g.lineTo(x + nx * s, y + ny * s);
    if (d >= b) break;
    // The corners are never cut
    const corner = f.corners.find(c => c[4] > d + 0.01)?.[4] ?? Infinity;
    d = Math.min(b, d + step, corner);
  }
}
/** Places about every `gap`, the same at each call; what is behind the growing tip only. */
function* spots(f, o, gap, salt = 0, lag = 70) {
  const count = Math.max(1, Math.round(f.around / gap));
  for (let i = 0; i < count; i++) {
    const d = ((i + 0.5 + (f.rnd(i * 3 + salt) - 0.5) * 0.7) / count) * f.around,
      k = clamp((o.reach - d) / lag);
    if (k > 0) yield [i, d, spring(k, 1), ...f.place(d)];
  }
}

// ----- Sakura: a cherry branch -----
const blossom = hue =>
  picture(`sakura ${hue}`, 96, g => {
    g.translate(48, 48);
    const fill = g.createRadialGradient(0, 0, 3, 0, 0, 44);
    fill.addColorStop(0, `hsl(${hue} 78% 66%)`);
    fill.addColorStop(0.4, `hsl(${hue} 85% 86%)`);
    fill.addColorStop(1, `hsl(${hue} 95% 95%)`);
    for (let i = 0; i < 5; i++) {
      g.rotate(TAU / 5);
      g.beginPath();
      g.moveTo(0, 0);
      g.bezierCurveTo(20, -8, 27, -34, 9, -43);
      g.lineTo(0, -35);
      g.lineTo(-9, -43);
      g.bezierCurveTo(-27, -34, -20, -8, 0, 0);
      g.fillStyle = fill;
      g.fill();
      g.strokeStyle = `hsl(${hue} 60% 62% / .4)`;
      g.lineWidth = 1;
      g.stroke();
    }
    g.strokeStyle = `hsl(${hue} 75% 58%)`;
    g.fillStyle = `hsl(${hue + 70} 90% 62%)`;
    for (let i = 0; i < 12; i++) {
      const a = i * 2.4,
        r = 9 + (i % 3) * 4;
      g.beginPath();
      g.moveTo(0, 0);
      g.lineTo(Math.cos(a) * r, Math.sin(a) * r);
      g.stroke();
      g.beginPath();
      g.arc(Math.cos(a) * r, Math.sin(a) * r, 1.9, 0, TAU);
      g.fill();
    }
  });
const stamp = (g, image, x, y, r, turn = 0) => {
  if (r < 0.4) return;
  g.save();
  g.translate(x, y);
  g.rotate(turn);
  g.drawImage(image, -r, -r, r * 2, r * 2);
  g.restore();
};
const sakura = {
  still(g, f, o) {
    const s = o.size,
      bend = d => (Math.sin(d * 0.019 + f.seed) * 3 + Math.sin(d * 0.053 + f.seed * 5) * 1.6) * s;
    for (const [wide, color, dx] of [
      [5.4, '#1e110f', 0],
      [3.8, '#5a3a31', -0.2],
      [1.1, '#a47a66', -1],
    ]) {
      g.strokeStyle = color;
      g.lineWidth = wide * s;
      trace(g, f, 0, o.tip, d => bend(d) + dx * s);
      g.stroke();
    }
    // Twigs, with their flowers and buds
    for (const [i, d, k, , , nx, ny] of spots(f, o, 34 / o.amount)) {
      const [x, y] = f.at(d, bend(d)),
        side = i % 3 ? 1 : -1,
        a = Math.atan2(ny * side, nx * side) + 0.9 * (i % 2 ? 1 : -1),
        long = (9 + 10 * f.rnd(i + 9)) * s * k,
        ex = x + Math.cos(a) * long,
        ey = y + Math.sin(a) * long;
      g.strokeStyle = '#4a2e27';
      g.lineWidth = 1.5 * s;
      g.beginPath();
      g.moveTo(x, y);
      g.quadraticCurveTo(
        x + Math.cos(a + 0.5) * long * 0.5,
        y + Math.sin(a + 0.5) * long * 0.5,
        ex,
        ey
      );
      g.stroke();
      const many = i % 4 === 0 ? 4 : i % 4 === 1 ? 2 : 1;
      for (let n = 0; n < many; n++) {
        const q = n * 2.1 + i;
        stamp(
          g,
          blossom(o.hue + (i % 3) * 5 - 4),
          ex + (n ? Math.cos(q) * 7 * s : 0),
          ey + (n ? Math.sin(q) * 7 * s : 0),
          (5.5 + 2.6 * f.rnd(i * 5 + n)) * s * k,
          q
        );
      }
      g.fillStyle = `hsl(${o.hue} 72% 62%)`;
      g.beginPath();
      g.ellipse(
        x + nx * side * -5 * s,
        y + ny * side * -5 * s,
        1.7 * s * k,
        2.5 * s * k,
        a,
        0,
        TAU
      );
      g.fill();
    }
  },
  live(g, f, o) {
    const count = Math.round((f.w / 150) * o.amount);
    for (let i = 0; i < count; i++) {
      const k = fract(o.t * 0.11 + f.rnd(i)),
        x = f.x + f.rnd(i + 40) * f.w + Math.sin(o.t * 1.3 + i) * 12 + k * 26,
        y = f.y + k * Math.min(f.h, 190);
      g.globalAlpha = o.alpha * Math.sin(k * Math.PI) * 0.9;
      g.fillStyle = `hsl(${o.hue} 90% 88%)`;
      g.beginPath();
      g.ellipse(
        x,
        y,
        3.6 * o.size,
        (1 + 1.3 * Math.abs(Math.sin(o.t * 2 + i))) * o.size,
        o.t + i,
        0,
        TAU
      );
      g.fill();
    }
    g.globalAlpha = o.alpha;
  },
};

// ----- Nature: the vines -----
const nature = {
  live(g, f, o) {
    drawVine(
      g,
      f.place,
      {
        long: f.around,
        reach: o.reach,
        pace: 90,
        size: 1.1 * o.size,
        gap: 22 / o.amount,
        hue: o.hue - 24,
        heart: o.hue2,
        petals: i => o.hue2 + [0, 278, 218, 152][i % 4],
        seed: f.seed,
      },
      o.t
    );
  },
};

// ----- Ice: snow on the top, icicles, frost in the corners -----
const fern = (g, x, y, a, long, depth) => {
  const ex = x + Math.cos(a) * long,
    ey = y + Math.sin(a) * long;
  g.moveTo(x, y);
  g.lineTo(ex, ey);
  if (!depth) return;
  for (let i = 1; i < 6; i++) {
    const k = i / 6;
    for (const side of [-1, 1])
      fern(
        g,
        x + (ex - x) * k,
        y + (ey - y) * k,
        a + side * 0.95,
        long * 0.42 * (1 - k * 0.7),
        depth - 1
      );
  }
};
const ice = {
  still(g, f, o) {
    const s = o.size;
    // Rime all around
    for (const [wide, alpha] of [
      [5, 0.22],
      [2.6, 0.5],
      [1, 0.95],
    ]) {
      g.strokeStyle = `hsl(${o.hue} 80% ${78 + alpha * 18}% / ${alpha})`;
      g.lineWidth = wide * s;
      trace(
        g,
        f,
        0,
        o.tip,
        d => Math.sin(d * 0.31 + f.seed) * 0.7 * s + Math.sin(d * 0.11) * 0.6 * s
      );
      g.stroke();
    }
    // Needles of frost
    g.strokeStyle = `hsl(${o.hue} 90% 92% / .6)`;
    g.lineWidth = 0.7 * s;
    g.beginPath();
    for (const [i, , k, x, y, nx, ny] of spots(f, o, 7 / o.amount, 5)) {
      const l = (2 + 7 * f.rnd(i + 3) ** 2) * s * k,
        lean = (f.rnd(i + 8) - 0.5) * 1.4;
      g.moveTo(x, y);
      g.lineTo(x + (nx - ny * lean) * l, y + (ny + nx * lean) * l);
    }
    g.stroke();
    for (const [n, x, y, a] of f.corners) {
      const k = clamp((o.tip / f.around) * 4 - n);
      if (!k) continue;
      g.strokeStyle = `hsl(${o.hue} 95% 94% / .7)`;
      g.lineWidth = 0.8 * s;
      g.beginPath();
      for (const turn of [-0.62, 0, 0.62])
        fern(g, x, y, a + turn, (turn ? 27 : 34) * s * k * Math.min(1, f.h / 110), 2);
      g.stroke();
    }
    // Icicles: short ones inside, under the top edge, long ones under the window
    const icicle = (x, y, long, wide) => {
      const fill = g.createLinearGradient(x - wide, 0, x + wide, 0);
      fill.addColorStop(0, `hsl(${o.hue} 85% 74% / .8)`);
      fill.addColorStop(0.4, `hsl(${o.hue} 100% 97% / .95)`);
      fill.addColorStop(1, `hsl(${o.hue} 80% 58% / .75)`);
      g.fillStyle = fill;
      g.beginPath();
      g.moveTo(x - wide, y);
      g.quadraticCurveTo(x - wide * 0.55, y + long * 0.35, x, y + long);
      g.quadraticCurveTo(x + wide * 0.55, y + long * 0.35, x + wide, y);
      g.fill();
    };
    const row = (y, gap, most, salt, k) => {
      for (let i = 0, x = f.x + 5; x < f.x + f.w - 4; i++) {
        const v = f.rnd(i + salt),
          wide = (1.6 + 2.6 * v) * s;
        icicle(x, y, (3 + most * v ** 2.4) * s * k, wide);
        x += wide + (gap * (0.3 + f.rnd(i + salt + 50))) / o.amount;
      }
    };
    row(f.y + 1, 13, 13, 100, clamp((o.tip / f.around) * 2 - 0.3));
    row(f.y + f.h - 1, 15, 32, 300, clamp((o.tip / f.around) * 2 - 1));
    // Snow lying on the top edge
    const k = clamp((o.tip / f.around) * 2 - 0.2);
    if (!k) return;
    const fill = g.createLinearGradient(0, f.y - 11 * s, 0, f.y + 4 * s);
    fill.addColorStop(0, '#fff');
    fill.addColorStop(0.6, `hsl(${o.hue} 80% 92%)`);
    fill.addColorStop(1, `hsl(${o.hue} 60% 72%)`);
    g.fillStyle = fill;
    g.beginPath();
    g.moveTo(f.x - 2, f.y + 2);
    const top = x =>
      (5.5 + 2.6 * Math.sin(x * 0.027 + f.seed * 4) + 1.7 * Math.sin(x * 0.071 + f.seed)) *
      s *
      k *
      clamp(Math.min(x + 6, f.w - x + 6) / 20) ** 0.5;
    for (let x = -3; x <= f.w + 3; x += 4) g.lineTo(f.x + x, f.y - top(x));
    g.lineTo(f.x + f.w + 2, f.y + 2);
    for (let x = f.w; x >= 0; x -= 4)
      g.lineTo(f.x + x, f.y + (1.8 + 1.5 * Math.sin(x * 0.12 + f.seed * 2)) * s * k);
    g.fill();
  },
  live(g, f, o) {
    for (const [i, , , x, y] of spots(f, o, 95 / o.amount, 21))
      glint(g, x, y, (4 + 4 * f.rnd(i)) * o.size, Math.sin(o.t * 1.4 + i * 2.3) ** 9 * 0.95);
    for (let i = 0; i < 3; i++) {
      const k = fract(o.t * 0.19 + f.rnd(i + 70)),
        x = f.x + f.rnd(i + Math.floor(o.t * 0.19 + f.rnd(i + 70)) * 7) * f.w;
      if (k > 0.5 || o.tip < f.around) continue;
      g.fillStyle = `hsl(${o.hue} 90% 88% / .85)`;
      g.beginPath();
      g.ellipse(
        x,
        f.y + f.h + 14 * o.size + (k * 2) ** 2 * 60,
        1.2 * o.size,
        2 * o.size,
        0,
        0,
        TAU
      );
      g.fill();
    }
  },
};

// ----- Fire: a crust of lava, flames on it -----
/** One flame: lights piled up, smaller and redder towards the tip. */
const flame = (hue, hue2) =>
  picture(`flame ${hue} ${hue2}`, 128, g => {
    g.globalCompositeOperation = 'lighter';
    for (let i = 0; i < 34; i++) {
      const k = i / 33,
        r = 60 * (1 - k) ** 0.8 * (0.55 + 0.45 * Math.sin(Math.min(1, k * 3 + 0.35) * 1.57)) + 3;
      g.globalAlpha = 0.17 * (1 - k * 0.45);
      const f = g.createRadialGradient(64, 0, 0, 64, 0, r);
      const h = hue2 + (hue - hue2) * Math.min(1, k * 1.25);
      f.addColorStop(0, `hsl(${h} 100% ${72 - k * 22}%)`);
      f.addColorStop(1, `hsl(${h} 100% 50% / 0)`);
      g.fillStyle = f;
      g.setTransform(1, 0, 0, 1, 0, 112 - k * 106);
      g.fillRect(0, -64, 128, 128);
    }
  });
const fire = {
  still(g, f, o) {
    const s = o.size;
    const rough = d =>
      (Math.sin(d * 0.17 + f.seed) + Math.sin(d * 0.43 + f.seed * 3) * 0.7) * 0.9 * s;
    for (const [wide, color] of [
      [8, `hsl(${o.hue} 90% 30% / .45)`],
      [5.6, '#150a08'],
      [3.6, '#33201a'],
    ]) {
      g.strokeStyle = color;
      g.lineWidth = wide * s;
      trace(g, f, 0, o.tip, rough, 4);
      g.stroke();
    }
    // Lumps of the crust
    for (const [i, , k, x, y] of spots(f, o, 9 / o.amount, 2)) {
      const r = (1.8 + 2.8 * f.rnd(i + 4)) * s * k;
      g.fillStyle = `hsl(${o.hue} 32% ${8 + 9 * f.rnd(i + 5)}%)`;
      g.beginPath();
      for (let n = 0; n < 6; n++) {
        const a = (n / 6) * TAU,
          l = r * (0.75 + 0.5 * f.rnd(i * 6 + n));
        g.lineTo(x + Math.cos(a) * l, y + Math.sin(a) * l);
      }
      g.fill();
    }
  },
  live(g, f, o) {
    const s = o.size;
    // Cracks that breathe
    g.globalCompositeOperation = 'lighter';
    for (const [i, d, k] of spots(f, o, 27 / o.amount, 31)) {
      const hot = 0.45 + 0.55 * Math.sin(o.t * 1.7 + i * 1.9 + Math.sin(o.t * 0.9 + i));
      if (hot < 0.05) continue;
      g.strokeStyle = `hsl(${o.hue + 16 + hot * 14} 100% ${50 + hot * 20}% / ${hot * k})`;
      g.lineWidth = 1.5 * s;
      const long = 7 + 16 * f.rnd(i);
      trace(
        g,
        f,
        Math.max(0, d - long / 2),
        Math.min(f.around, d + long / 2),
        q => Math.sin(q * 0.5 + i) * 0.8 * s,
        3
      );
      g.stroke();
    }
    g.globalCompositeOperation = 'source-over';
    // Flames: tall on the top edge, small on the others
    const tongue = flame(o.hue, o.hue2);
    g.globalCompositeOperation = 'lighter';
    for (const [i, d, k, x, y, nx, ny] of spots(f, o, 7.5 / o.amount, 77)) {
      const top = ny === 1,
        speed = 5 + 5 * f.rnd(i + 1),
        flicker =
          0.6 + 0.25 * Math.sin(o.t * speed + i) + 0.15 * Math.sin(o.t * speed * 2.3 + i * 3),
        gusts =
          0.55 + 0.45 * Math.sin(d * 0.021 + o.t * 1.2 + f.seed) * Math.sin(d * 0.007 - o.t * 0.5),
        high =
          (top ? 40 : ny ? 15 : 24) * flicker * (0.4 + gusts) * (0.6 + 0.7 * f.rnd(i + 3)) * s * k,
        wide = (top ? 13 : 10) * s * (0.8 + 0.4 * f.rnd(i + 4));
      g.save();
      g.globalAlpha = o.alpha * (top ? 0.8 : 0.6);
      g.transform(1, 0, Math.sin(o.t * 2.4 + d * 0.05) * 0.22 - nx * 0.12, 1, x, y + 3 * s);
      g.drawImage(tongue, -wide / 2, -high, wide, high);
      g.restore();
    }
    g.globalCompositeOperation = 'source-over';
    for (let i = 0; i < (f.w / 130) * o.amount; i++) {
      const k = fract(o.t * (0.3 + 0.2 * f.rnd(i)) + f.rnd(i + 60));
      light(
        g,
        f.x + f.rnd(i + 20) * f.w + Math.sin(k * 8 + i) * 9,
        f.y - k * 75 * s,
        2.6 * s,
        o.hue2,
        o.tip >= f.around ? 1 - k : 0
      );
    }
  },
};

// ----- Electricity: a cable, its insulators, and arcs between them -----
const electric = {
  nodes(f, o) {
    const gap = 210 / o.amount,
      list = f.corners.map(c => c[4]);
    f.sides.forEach(([from, long]) => {
      const n = Math.floor(long / gap);
      for (let i = 1; i < n; i++) list.push(from + (long * i) / n);
    });
    return list.sort((a, b) => a - b).filter(d => d <= o.tip);
  },
  still(g, f, o) {
    const s = o.size;
    for (const [wide, color] of [
      [3.6, '#04090e'],
      [2.2, `hsl(${o.hue} 30% 26%)`],
      [0.8, `hsl(${o.hue} 70% 62%)`],
    ]) {
      g.strokeStyle = color;
      g.lineWidth = wide * s;
      trace(g, f, 0, o.tip, () => 0, 40);
      g.stroke();
    }
    for (const d of electric.nodes(f, o)) {
      const [x, y, nx, ny] = f.place(d);
      g.save();
      g.translate(x, y);
      g.rotate(Math.atan2(ny, nx));
      for (let i = -1; i <= 1; i++) {
        const fill = g.createLinearGradient(0, -6 * s, 0, 6 * s);
        fill.addColorStop(0, '#0b131b');
        fill.addColorStop(0.35, `hsl(${o.hue} 25% 74%)`);
        fill.addColorStop(1, '#131c27');
        g.fillStyle = fill;
        g.beginPath();
        g.roundRect(-(i ? 4 : 5.5) * s, (i * 3.6 - 1.4) * s, (i ? 8 : 11) * s, 2.8 * s, 1.4 * s);
        g.fill();
      }
      g.fillStyle = `hsl(${o.hue} 100% 88%)`;
      g.beginPath();
      g.arc(0, 0, 2 * s, 0, TAU);
      g.fill();
      g.restore();
    }
  },
  live(g, f, o) {
    const s = o.size,
      nodes = electric.nodes(f, o),
      beat = Math.floor(o.t * 16);
    for (const [i, d] of nodes.entries()) {
      const [x, y] = f.place(d);
      light(g, x, y, 13 * s, o.hue, 0.5 + 0.3 * Math.sin(o.t * 5 + i * 2));
      const end = nodes[i + 1] ?? (o.tip >= f.around ? f.around : d);
      // Each span is lit for a moment, in its turn
      const on = fract(o.t * 0.31 + f.rnd(i + 11));
      if (end - d < 20 || on > 0.42) continue;
      const hue = i % 3 === 1 ? o.hue2 : o.hue;
      const arc = d2 => {
        const k = (d2 - d) / (end - d);
        return (
          Math.sin(k * Math.PI) ** 0.6 *
          ((f.rnd(Math.round(d2) + beat * 13) - 0.5) * 11 + Math.sin(k * 9 + beat + i) * 3.5) *
          s
        );
      };
      g.globalCompositeOperation = 'lighter';
      for (const [wide, color] of [
        [6, `hsl(${hue} 100% 55% / .2)`],
        [2.6, `hsl(${hue} 100% 65% / .55)`],
        [1, '#fff'],
      ]) {
        g.strokeStyle = color;
        g.lineWidth = wide * s;
        trace(g, f, d, end, arc, 9);
        g.stroke();
      }
      g.globalCompositeOperation = 'source-over';
    }
    for (let i = 0; i < 2; i++) {
      const head = fract(o.t * 0.09 + i / 2 + f.seed) * f.around;
      for (let n = 0; n < 12; n++) {
        const d = head - n * 6;
        if (d < 0 || d > o.tip) continue;
        const [x, y] = f.place(d);
        light(g, x, y, (8 - n * 0.5) * s, i ? o.hue2 : o.hue, 0.9 - n * 0.075);
      }
    }
  },
};

// ----- Water: the sea laps the edge; corals, shells and weeds at the bottom -----
const water = {
  still(g, f, o) {
    const s = o.size;
    const coral = (x, y, a, long, wide, depth) => {
      const ex = x + Math.cos(a) * long,
        ey = y + Math.sin(a) * long;
      g.lineWidth = wide;
      g.beginPath();
      g.moveTo(x, y);
      g.lineTo(ex, ey);
      g.stroke();
      if (!depth) return;
      for (const turn of [-0.5, 0.42]) coral(ex, ey, a + turn, long * 0.74, wide * 0.72, depth - 1);
    };
    const count = Math.max(2, Math.round((f.w / 120) * o.amount)),
      grown = clamp(o.tip / f.around);
    for (let i = 0; i < count; i++) {
      const edge = i < 2,
        x = edge ? f.x + (i ? f.w - 10 * s : 10 * s) : f.x + ((i - 1) / (count - 1)) * f.w,
        y = f.y + f.h,
        hue = [350, 28, 318, 46][(i + Math.round(f.seed * 3)) % 4];
      if (edge || i % 3 === 0) {
        for (const [dx, wide, l] of [
          [0, 5, 34],
          [-0.6, 3, 54],
        ]) {
          g.strokeStyle = `hsl(${hue} 78% ${l + 12}%)`;
          for (const q of [-0.5, 0, 0.5])
            coral(
              x + dx * s + q * 9 * s,
              y,
              -Math.PI / 2 + q * 0.8,
              (edge ? 9 : 6) * s * grown,
              wide * s * 0.8,
              3
            );
        }
      } else if (i % 3 === 1) {
        // A shell
        const r = 7 * s * grown;
        for (let n = 0; n < 7; n++) {
          const a = Math.PI + ((n + 0.5) / 7) * Math.PI;
          g.fillStyle = `hsl(${hue} 65% ${n % 2 ? 84 : 74}%)`;
          g.beginPath();
          g.moveTo(x, y + 2);
          g.arc(x, y, r, a - 0.25, a + 0.25);
          g.fill();
        }
      } else {
        // A starfish
        g.fillStyle = `hsl(${hue} 85% 64%)`;
        g.beginPath();
        for (let n = 0; n < 10; n++) {
          const a = (n / 10) * TAU + i,
            r = (n % 2 ? 3 : 7.5) * s * grown;
          g.lineTo(x + Math.cos(a) * r, y - 2 + Math.sin(a) * r);
        }
        g.fill();
        g.fillStyle = `hsl(${hue} 90% 84%)`;
        for (let n = 0; n < 5; n++) {
          const a = (n / 5) * TAU + i;
          g.beginPath();
          g.arc(
            x + Math.cos(a) * 3.4 * s * grown,
            y - 2 + Math.sin(a) * 3.4 * s * grown,
            0.8 * s,
            0,
            TAU
          );
          g.fill();
        }
      }
    }
  },
  live(g, f, o) {
    const s = o.size;
    const swell = (d, n) =>
      (Math.sin(d * 0.034 - o.t * 1.5 + n * 1.3) * 2.3 +
        Math.sin(d * 0.079 + o.t * 1.1 + n * 2) * 1.3) *
      s;
    for (const [n, wide, color] of [
      [0, 9, `hsl(${o.hue} 90% 45% / .32)`],
      [1, 5.5, `hsl(${o.hue2} 90% 52% / .4)`],
      [2, 2.6, `hsl(${o.hue2} 95% 74% / .8)`],
      [2.25, 0.9, '#fffc'],
    ]) {
      g.strokeStyle = color;
      g.lineWidth = wide * s;
      trace(g, f, 0, o.tip, d => swell(d, n), 7);
      g.stroke();
    }
    // Foam on the crests
    g.fillStyle = '#ffffffd8';
    for (const [i, d] of spots(f, o, 15 / o.amount, 12)) {
      const crest = Math.sin(d * 0.034 - o.t * 1.5 + 2.6);
      if (crest < 0.35) continue;
      const [x, y] = f.at(d, swell(d, 2) + (f.rnd(i) - 0.5) * 5 * s);
      g.beginPath();
      g.arc(x, y, (0.7 + 1.3 * f.rnd(i + 2)) * s * crest, 0, TAU);
      g.fill();
    }
    // Weeds in the lower corners
    const grown = clamp(o.tip / f.around);
    for (let i = 0; i < 8; i++) {
      const right = i % 2,
        x = right ? f.x + f.w - (i >> 1) * 7 * s + 4 : f.x + (i >> 1) * 7 * s - 4,
        tall = Math.min(f.h * 0.6, 34 + 46 * f.rnd(i + 90)) * s * grown;
      g.strokeStyle = `hsl(${140 + i * 5} 62% ${26 + i * 2.5}%)`;
      g.lineWidth = 3.4 * s;
      g.beginPath();
      for (let q = 0; q <= 1; q += 0.125) {
        g.lineTo(x + Math.sin(q * 4 - o.t * 1.3 + i) * 6 * q * s, f.y + f.h - tall * q);
      }
      g.stroke();
    }
    for (let i = 0; i < 9 * o.amount; i++) {
      const k = fract(o.t * (0.07 + 0.06 * f.rnd(i)) + f.rnd(i + 30)),
        x =
          (i % 2 ? f.x + f.w : f.x) + Math.sin(o.t * 1.6 + i * 2) * 6 + (f.rnd(i + 31) - 0.5) * 12,
        y = f.y + f.h - k * f.h,
        r = (1.6 + 3 * f.rnd(i + 32)) * s;
      if (grown < 1) break;
      g.strokeStyle = '#ffffffb0';
      g.fillStyle = `hsl(${o.hue2} 90% 85% / .18)`;
      g.lineWidth = 0.9;
      g.beginPath();
      g.arc(x, y, r, 0, TAU);
      g.fill();
      g.stroke();
      g.fillStyle = '#fff';
      g.beginPath();
      g.arc(x - r * 0.35, y - r * 0.35, r * 0.22, 0, TAU);
      g.fill();
    }
  },
};

// ----- Wind: streams of air that run around the window and carry leaves -----
const gone = (hue, n) =>
  picture(`gone ${hue} ${n}`, 64, g => {
    g.translate(6, 32);
    const fill = g.createLinearGradient(0, -20, 40, 20);
    fill.addColorStop(0, `hsl(${hue} 88% 68%)`);
    fill.addColorStop(1, `hsl(${hue - 12} 85% 44%)`);
    g.fillStyle = fill;
    if (n) maple(g, 54);
    else {
      g.beginPath();
      g.moveTo(0, 0);
      g.quadraticCurveTo(22, -24, 52, 0);
      g.quadraticCurveTo(22, 24, 0, 0);
    }
    g.fill();
    g.strokeStyle = `hsl(${hue} 90% 84% / .8)`;
    g.lineWidth = 1.5;
    g.beginPath();
    g.moveTo(0, 0);
    g.lineTo(46, 0);
    g.stroke();
  });
const wind = {
  live(g, f, o) {
    const s = o.size;
    for (let n = 0; n < 4; n++) {
      const count = Math.max(2, Math.round((f.around / 430) * o.amount)),
        far = (n - 1.5) * 3.4 * s;
      for (let i = 0; i < count; i++) {
        const long = 130 + 130 * f.rnd(i + n * 9),
          head =
            fract(
              o.t * (0.05 + n * 0.012) * (900 / f.around) ** 0.5 +
                (i + f.rnd(n + i * 3) * 0.6) / count
            ) *
            (f.around + long),
          shift = d =>
            far +
            (Math.sin(d * 0.026 - o.t * 1.2 + n * 1.7) * 3.2 + Math.sin(d * 0.011 + n) * 2) * s;
        // Thin, thick, then thin again
        for (let q = 0; q < 8; q++) {
          const a = head - long + (long * q) / 8,
            b = a + long / 8;
          if (b < 0 || a > Math.min(o.tip, f.around)) continue;
          const k = Math.sin(((q + 0.5) / 8) * Math.PI);
          g.strokeStyle = `hsl(${n % 2 ? o.hue2 : o.hue} 75% ${86 - n * 4}% / ${k * 0.75})`;
          g.lineWidth = (0.5 + k * 1.7) * s;
          trace(g, f, Math.max(0, a), Math.min(f.around, b), shift, 8);
          g.stroke();
        }
      }
    }
    // Curls that open at the corners
    for (const [n, x, y, a] of f.corners) {
      const k = fract(o.t * 0.16 + n * 0.27 + f.seed);
      if (o.tip < f.around * (n / 4)) continue;
      g.strokeStyle = `hsl(${o.hue2} 70% 90% / ${Math.sin(k * Math.PI) * 0.8})`;
      g.lineWidth = 1.5 * s;
      g.beginPath();
      for (let q = 0; q < 1; q += 0.04) {
        const r = 15 * s * (1 - q) * Math.min(1, k * 2.4),
          w = a + Math.PI + q * 8 * Math.min(1, k * 2) + o.t * 0.5;
        g.lineTo(
          x + Math.cos(a) * 9 * s + Math.cos(w) * r,
          y + Math.sin(a) * 9 * s + Math.sin(w) * r
        );
      }
      g.stroke();
    }
    const many = Math.round((f.around / 210) * o.amount);
    for (let i = 0; i < many; i++) {
      const d =
        fract(o.t * (0.035 + 0.03 * f.rnd(i + 5)) * (900 / f.around) ** 0.5 + f.rnd(i + 6)) *
        f.around;
      if (d > o.tip) continue;
      const [x, y] = f.at(d, (Math.sin(d * 0.03 + o.t + i) * 7 + (f.rnd(i) - 0.5) * 8) * s);
      const r = (6 + 4 * f.rnd(i + 8)) * s;
      g.save();
      g.translate(x, y);
      g.rotate(o.t * (1 + f.rnd(i)) + i);
      g.scale(1, 0.35 + 0.65 * Math.abs(Math.cos(o.t * 1.7 + i)));
      g.drawImage(gone([28, 44, 96, 8][i % 4], i % 2), -r, -r, r * 2, r * 2);
      g.restore();
    }
  },
};

// ----- Galaxy: star dust, constellations, planets on the edge -----
const planet = (exact, n) => {
  const hue = Math.round(exact / 6) * 6;
  return picture(`planet ${hue} ${n}`, 96, g => {
    g.translate(48, 48);
    const ring = front => {
      g.save();
      g.rotate(-0.35);
      g.scale(1, 0.3);
      for (const [r, a] of [
        [40, 0.8],
        [34, 0.5],
      ]) {
        g.strokeStyle = `hsl(${hue + 40} 80% 82% / ${a})`;
        g.lineWidth = 4;
        g.beginPath();
        g.arc(0, 0, r, front ? 0 : Math.PI, front ? Math.PI : TAU);
        g.stroke();
      }
      g.restore();
    };
    if (n) ring(false);
    g.save();
    g.beginPath();
    g.arc(0, 0, 23, 0, TAU);
    g.clip();
    const fill = g.createRadialGradient(-9, -10, 2, 0, 0, 27);
    fill.addColorStop(0, `hsl(${hue + 20} 95% 86%)`);
    fill.addColorStop(0.5, `hsl(${hue} 80% 58%)`);
    fill.addColorStop(1, `hsl(${hue - 30} 80% 16%)`);
    g.fillStyle = fill;
    g.fillRect(-30, -30, 60, 60);
    g.rotate(-0.35);
    for (let i = 0; i < 5; i++) {
      g.fillStyle = `hsl(${hue + i * 14} 80% ${i % 2 ? 80 : 30}% / .28)`;
      g.fillRect(-30, -18 + i * 8, 60, 3.4);
    }
    g.restore();
    if (n) ring(true);
  });
};
const galaxy = {
  live(g, f, o) {
    const s = o.size;
    for (const [n, x, y] of f.corners)
      light(g, x, y, 62 * s, n % 2 ? o.hue2 : o.hue, 0.3 * clamp((o.tip / f.around) * 4 - n + 0.5));
    // Dust: a thin band, denser in places
    for (const [i, d, k, x, y, nx, ny] of spots(f, o, 4.2 / o.amount, 3)) {
      const far =
          (f.rnd(i + 1) + f.rnd(i + 2) + f.rnd(i + 3) - 1.5) *
          13 *
          s *
          (1 + 0.5 * Math.sin(d * 0.013 + f.seed)),
        lit = 0.45 + 0.55 * Math.sin(o.t * (0.8 + 2 * f.rnd(i + 4)) + i),
        r = (0.5 + 1.1 * f.rnd(i + 5) ** 4) * s;
      g.fillStyle = `hsl(${i % 3 ? o.hue : o.hue2} 90% ${i % 5 ? 82 : 97}% / ${lit * k})`;
      g.fillRect(x + nx * far - r, y + ny * far - r, r * 2, r * 2);
    }
    // Constellations
    const stars = [...spots(f, o, 62 / o.amount, 44)].map(([i, d, k]) => [
      ...f.at(d, (f.rnd(i + 45) - 0.5) * 17 * s),
      k,
      i,
    ]);
    g.strokeStyle = `hsl(${o.hue2} 85% 86% / .42)`;
    g.lineWidth = 0.8 * s;
    g.beginPath();
    stars.forEach(([x, y, , i], n) => g[n && i % 6 ? 'lineTo' : 'moveTo'](x, y));
    g.stroke();
    for (const [x, y, k, i] of stars) {
      const beat = 0.65 + 0.35 * Math.sin(o.t * 1.7 + i * 1.3);
      light(g, x, y, 8 * s * k, i % 2 ? o.hue : o.hue2, 0.85 * beat);
      glint(g, x, y, (3.4 + 2.4 * f.rnd(i)) * s * k, beat);
    }
    const many = Math.max(1, Math.round((f.around / 1100) * o.amount));
    for (let i = 0; i < many; i++) {
      const d = fract((i + f.rnd(i + 80) * 0.5) / many + o.t * 0.006) * f.around;
      if (d > o.tip) continue;
      const [x, y] = f.place(d);
      light(g, x, y, 24 * s, o.hue2, 0.3);
      stamp(
        g,
        planet(i % 2 ? o.hue - 60 : o.hue2 + 20, i % 2 ? 0 : 1),
        x,
        y,
        (i % 2 ? 11 : 15) * s
      );
    }
    // A comet goes round
    const head = fract(o.t * 0.07 + f.seed) * (f.around + 200);
    for (let n = 0; n < 26; n++) {
      const d = head - n * 6;
      if (d < 0 || d > Math.min(o.tip, f.around)) continue;
      const [x, y] = f.place(d);
      light(g, x, y, (8 - n * 0.24) * s, o.hue + n * 3, 0.9 * (1 - n / 26) ** 1.5);
    }
  },
};

// ----- Earth: dry stones, moss on the top, crystals in the corners -----
const earth = {
  still(g, f, o) {
    const s = o.size;
    g.strokeStyle = `hsl(${o.clay} 42% 9% / .9)`;
    g.lineWidth = 7 * s;
    trace(g, f, 0, o.tip, () => 0, 20);
    g.stroke();
    for (const [i, , k, x, y, nx, ny] of spots(f, o, 11.5 / o.amount, 6)) {
      const r = (4.4 + 3.6 * f.rnd(i + 1)) * s * k,
        off = (f.rnd(i + 2) - 0.5) * 2.5 * s,
        cx = x + nx * off,
        cy = y + ny * off,
        grey = f.rnd(i + 3);
      const shape = (grow, dx = 0) => {
        g.beginPath();
        for (let n = 0; n < 8; n++) {
          const a = (n / 8) * TAU + i,
            l = r * grow * (0.82 + 0.3 * f.rnd(i * 9 + n));
          g.lineTo(
            cx + dx + Math.cos(a) * l * (1 + 0.25 * Math.abs(ny)),
            cy + dx + Math.sin(a) * l * (1 + 0.25 * Math.abs(nx))
          );
        }
        g.closePath();
      };
      g.fillStyle = '#0009';
      shape(1.12, 1);
      g.fill();
      const fill = g.createLinearGradient(cx - r * 0.6, cy - r, cx + r * 0.6, cy + r);
      fill.addColorStop(0, `hsl(${o.clay} ${10 + grey * 30}% ${58 + grey * 10}%)`);
      fill.addColorStop(0.5, `hsl(${o.clay} ${10 + grey * 30}% ${36 + grey * 6}%)`);
      fill.addColorStop(1, `hsl(${o.clay} ${12 + grey * 26}% 15%)`);
      g.fillStyle = fill;
      shape(1);
      g.fill();
      g.fillStyle = `hsl(${o.clay} 30% 82% / .28)`;
      for (let n = 0; n < 3; n++)
        g.fillRect(cx + (f.rnd(i * 4 + n) - 0.6) * r, cy + (f.rnd(i * 5 + n) - 0.7) * r, 1, 1);
    }
    // Moss, and grass that hangs from it
    const k = clamp((o.tip / f.around) * 2 - 0.4);
    for (let i = 0; i < (f.w / 3.4) * o.amount && k; i++) {
      const u = f.rnd(i + 400),
        patch = Math.sin(u * f.w * 0.019 + f.seed * 5);
      if (patch < -0.1) continue;
      const x = f.x + u * f.w,
        y = f.y - (4 + 2 * f.rnd(i + 401)) * s;
      g.fillStyle = `hsl(${o.moss + f.rnd(i) * 16 - 8} 55% ${24 + 24 * f.rnd(i + 402)}%)`;
      g.beginPath();
      g.ellipse(x, y, (2.4 + 2.4 * patch) * s * k, (1.5 + 1.4 * patch) * s * k, 0, 0, TAU);
      g.fill();
      if (i % 7) continue;
      g.strokeStyle = g.fillStyle;
      g.lineWidth = 1.2 * s;
      g.beginPath();
      g.moveTo(x, y);
      g.quadraticCurveTo(x + 2, y + 5 * s, x + Math.sin(i) * 3, y + (8 + 8 * f.rnd(i + 5)) * s * k);
      g.stroke();
    }
    for (const [n, x, y, a] of f.corners) {
      const grown = clamp((o.tip / f.around) * 4 - n);
      if (!grown) continue;
      for (const [q, turn] of [-1.25, 1.25, -0.72, 0.72, 0].entries()) {
        // They point to the outside where there is room, otherwise to the inside
        const dir = a + turn,
          long = (11 + q * 2.6 + 5 * f.rnd(n * 5 + q)) * s * grown,
          wide = (2.6 + q * 0.35) * s;
        g.save();
        g.translate(x, y);
        g.rotate(dir);
        for (const [side, l] of [
          [-1, 74],
          [1, 38],
        ]) {
          g.fillStyle = `hsl(${o.gem} 75% ${l}% / .93)`;
          g.beginPath();
          g.moveTo(-4, 0);
          g.lineTo(0, side * wide);
          g.lineTo(long * 0.76, side * wide);
          g.lineTo(long, 0);
          g.fill();
        }
        g.fillStyle = `hsl(${o.gem} 95% 92% / .75)`;
        g.fillRect(0, -wide * 0.35, long * 0.74, wide * 0.4);
        g.restore();
      }
    }
  },
  live(g, f, o) {
    for (const [n, x, y, a] of f.corners) {
      const k = clamp((o.tip / f.around) * 4 - n);
      light(
        g,
        x + Math.cos(a) * 9,
        y + Math.sin(a) * 9,
        34 * o.size,
        o.gem,
        k * (0.3 + 0.16 * Math.sin(o.t * 1.2 + n * 2))
      );
      glint(
        g,
        x + Math.cos(a) * 15 * o.size,
        y + Math.sin(a) * 15 * o.size,
        7 * o.size,
        k * Math.sin(o.t * 0.9 + n * 1.7) ** 15
      );
    }
    for (const [i, d, , x, y] of spots(f, o, 260 / o.amount, 61))
      light(g, x, y, 5 * o.size, o.gem, 0.6 * Math.max(0, Math.sin(o.t * 0.8 + i * 2 + d)));
  },
};

// ----- Plus: a neon line and a chain of turning "+" -----
const CROSS = [
  [-1, -0.34],
  [-0.34, -0.34],
  [-0.34, -1],
  [0.34, -1],
  [0.34, -0.34],
  [1, -0.34],
  [1, 0.34],
  [0.34, 0.34],
  [0.34, 1],
  [-0.34, 1],
  [-0.34, 0.34],
  [-1, 0.34],
];
const plus = {
  live(g, f, o) {
    const s = o.size;
    g.globalCompositeOperation = 'lighter';
    for (const [wide, color] of [
      [8, 'rgb(255 208 46 / .12)'],
      [3.4, 'rgb(255 208 46 / .32)'],
      [1.2, '#ffe98f'],
    ]) {
      g.strokeStyle = color;
      g.lineWidth = wide * s;
      trace(g, f, 0, o.tip, () => 0, 40);
      g.stroke();
    }
    g.globalCompositeOperation = 'source-over';
    const pace = o.t * 15;
    const count = Math.max(4, Math.round(f.around / (46 / o.amount)));
    for (let i = 0; i < count; i++) {
      const d = ((((i / count) * f.around + pace) % f.around) + f.around) % f.around,
        k = spring(clamp((o.tip - d) / 90), 1);
      if (k <= 0.03) continue;
      const [x, y] = f.place(d),
        big = i % 4 === 0,
        r = (big ? 8 : 5.2) * s * k,
        a = o.t * 1.5 + i * 0.55,
        c = Math.cos(a),
        depth = Math.sin(a) * r * 0.55,
        hue = [48, 150, 206][i % 3];
      if (big) light(g, x, y, 19 * s, hue, 0.5);
      const face = dx => {
        g.beginPath();
        for (const [u, v] of CROSS) g.lineTo(x + u * r * c + dx, y + v * r);
        g.closePath();
      };
      // The thickness, from the back to the front
      for (let n = 5; n >= 0; n--) {
        face((depth * (n - 2.5)) / 5);
        g.fillStyle = n
          ? `hsl(${hue} 75% ${26 + (5 - n) * 3}%)`
          : `hsl(${hue} 100% ${62 + 16 * Math.abs(c)}%)`;
        g.fill();
      }
      g.strokeStyle = `hsl(${hue} 100% 90% / .8)`;
      g.lineWidth = 0.7;
      g.stroke();
    }
    const head = fract(o.t * 0.13 + f.seed) * f.around;
    for (let n = 0; n < 18; n++) {
      const d = head - n * 7;
      if (d < 0 || d > o.tip) continue;
      const [x, y] = f.place(d);
      light(g, x, y, (10 - n * 0.4) * s, 48, 0.85 * (1 - n / 18));
    }
  },
};

export const PAINTERS = { nature, sakura, ice, fire, electric, water, wind, galaxy, earth, plus };
