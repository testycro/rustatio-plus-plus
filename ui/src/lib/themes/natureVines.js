/**
 * The vines and the flowers of the Crazy Nature theme. Leaves and flowers are painted once, in
 * detail, then drawn as pictures: many of them can grow at once.
 */
const TAU = Math.PI * 2;
const SIDE = 96;

/** From 0 to 1 in `long` seconds, a little too far and back: what grows is alive. */
export const spring = (age, long) => {
  const k = Math.max(0, Math.min(1, age / long)) - 1;
  return 1 + 2.4 * k ** 3 + 1.4 * k ** 2;
};

const painted = new Map();
/** The picture drawn by `paint`, kept until too many of them were made (the hue can be changed). */
function picture(key, paint) {
  let canvas = painted.get(key);
  if (!canvas) {
    if (painted.size > 240) painted.clear();
    canvas = document.createElement('canvas');
    canvas.width = canvas.height = SIDE;
    paint(canvas.getContext('2d'));
    painted.set(key, canvas);
  }
  return canvas;
}

/** An ivy leaf with its veins. Its stalk is at the left, in the middle. */
function leafPicture(hue, light) {
  return picture(`leaf ${hue} ${light}`, g => {
    g.translate(8, SIDE / 2);
    g.lineCap = 'round';
    const half = side => {
      g.beginPath();
      g.moveTo(8, 0);
      g.bezierCurveTo(0, side * 12, 2, side * 30, 14, side * 36);
      g.quadraticCurveTo(24, side * 32, 32, side * 24);
      g.quadraticCurveTo(42, side * 31, 52, side * 29);
      g.quadraticCurveTo(56, side * 14, 82, 0);
      g.closePath();
      g.fill();
    };
    // One half in the light, the other in the shade
    for (const [side, more] of [
      [-1, 11],
      [1, -2],
    ]) {
      const fill = g.createLinearGradient(6, 0, 70, side * 22);
      fill.addColorStop(0, `hsl(${hue + 8} 52% ${light + more - 7}%)`);
      fill.addColorStop(1, `hsl(${hue - 12} 58% ${light + more + 9}%)`);
      g.fillStyle = fill;
      half(side);
    }
    g.strokeStyle = `hsl(${hue - 20} 60% ${light + 32}% / 0.75)`;
    for (const [x, y, wide] of [
      [76, 0, 2.6],
      [48, -24, 1.6],
      [48, 24, 1.6],
      [16, -30, 1.6],
      [16, 30, 1.6],
    ]) {
      g.lineWidth = wide;
      g.beginPath();
      g.moveTo(-6, 0);
      g.lineTo(8, 0);
      g.quadraticCurveTo(14, y * 0.3, x, y);
      g.stroke();
    }
  });
}

/** Petals in the order of drawing: count, length, width, place of the widest part, lightness. */
const ROSE = [
  [5, 44, 25, 0.72, 0],
  [5, 27, 15, 0.7, 7],
];
const DAISY = [
  [13, 44, 8, 0.66, 0],
  [13, 34, 7, 0.66, 8],
];
const STAR = [
  [6, 45, 15, 0.42, -4],
  [6, 26, 9, 0.45, 9],
];
const KINDS = [ROSE, DAISY, STAR];

/** An open flower seen from the front, in the middle of the picture. */
function flowerPicture(hue, heart, kind) {
  return picture(`flower ${hue} ${heart} ${kind}`, g => {
    g.translate(SIDE / 2, SIDE / 2);
    KINDS[kind].forEach(([count, long, wide, belly, more], layer) => {
      const fill = g.createRadialGradient(0, 0, 3, 0, 0, long);
      fill.addColorStop(0, `hsl(${hue - 14} 82% ${52 + more}%)`);
      fill.addColorStop(0.5, `hsl(${hue} 84% ${75 + more}%)`);
      fill.addColorStop(1, `hsl(${hue + 8} 92% ${84 + more}%)`);
      g.save();
      g.rotate((layer * Math.PI) / count);
      for (let i = 0; i < count; i++) {
        g.rotate(TAU / count);
        g.beginPath();
        g.moveTo(0, 0);
        g.bezierCurveTo(wide * 0.5, -long * 0.25, wide, -long * belly, wide * 0.42, -long * 0.96);
        g.quadraticCurveTo(0, -long * (kind === 2 ? 1.14 : 0.9), -wide * 0.42, -long * 0.96);
        g.bezierCurveTo(-wide, -long * belly, -wide * 0.5, -long * 0.25, 0, 0);
        g.fillStyle = fill;
        g.fill();
        g.strokeStyle = `hsl(${hue - 16} 62% 46% / 0.32)`;
        g.lineWidth = 1.2;
        g.stroke();
        g.beginPath();
        g.moveTo(0, -long * 0.25);
        g.lineTo(0, -long * 0.72);
        g.stroke();
      }
      g.restore();
    });
    const middle = g.createRadialGradient(-3, -3, 1, 0, 0, 11);
    middle.addColorStop(0, `hsl(${heart + 4} 100% 78%)`);
    middle.addColorStop(1, `hsl(${heart - 16} 92% 48%)`);
    g.fillStyle = middle;
    g.beginPath();
    g.arc(0, 0, kind === 1 ? 11 : 8, 0, TAU);
    g.fill();
    g.fillStyle = `hsl(${heart - 24} 90% 34% / 0.75)`;
    for (let i = 0; i < 13; i++) {
      const r = 2.3 * Math.sqrt(i) * (kind === 1 ? 1.1 : 0.8);
      g.beginPath();
      g.arc(Math.cos(i * 2.4) * r, Math.sin(i * 2.4) * r, 0.9, 0, TAU);
      g.fill();
    }
  });
}

/** @param {number} r radius of the open flower @param {number} open from 0 to 1 */
export function drawFlower(g, x, y, r, { hue, heart, kind = 0, turn = 0, open = 1 }) {
  if (open <= 0.02) return;
  g.save();
  g.translate(x, y);
  g.rotate(turn - (1 - open) * 1.3);
  const side = (r * open * SIDE) / 45;
  g.drawImage(flowerPicture(hue, heart, kind), -side / 2, -side / 2, side, side);
  g.restore();
}

/** @param {number} a direction of the tip, in radians */
export function drawLeaf(g, x, y, a, long, hue, light) {
  if (long <= 0.3) return;
  const k = long / 82;
  g.save();
  g.translate(x, y);
  g.rotate(a);
  g.drawImage(leafPicture(hue, light), -4 * k, (-SIDE / 2) * k, SIDE * k, SIDE * k);
  g.restore();
}

/**
 * A vine that grows along a path: two twisted stems, leaves and flowers that spring out behind the
 * tip, and a tendril that curls at the end.
 * @param {(d: number) => number[]} place point at a distance along the path, then its normal
 * @param {object} vine
 * @param {number} vine.long length of the path
 * @param {number} vine.reach distance covered by the tip, which may go beyond the path
 * @param {number} vine.pace distance from the tip at which a leaf is fully open
 * @param {number} vine.size 1 for a leaf of about 11 px
 * @param {number} vine.gap distance between two leaves
 * @param {number} vine.hue of the leaves
 * @param {number} vine.heart hue of the heart of the flowers
 * @param {(i: number) => number} vine.petals hue of a flower
 * @param {number} t
 */
export function drawVine(
  g,
  place,
  { long, reach, pace, size, gap, hue, heart, petals, seed = 0 },
  t
) {
  const tip = Math.min(long, reach);
  if (tip < 2) return;
  // Flat at the start, where two vines may meet
  const wave = (d, side) =>
    Math.min(1, d / 24) *
    side *
    (Math.sin(d * 0.052 + seed) * 2.6 + Math.sin(d * 0.021 + seed * 2) * 1.2) *
    size;
  const at = (d, side) => {
    const [x, y, nx, ny] = place(d),
      w = wave(d, side);
    return [x + nx * w, y + ny * w, nx, ny];
  };

  // The stems get thinner towards the tip: a few pieces, each with its own width
  const PIECE = 48,
    from = Math.max(0, tip - PIECE * 3);
  const stem = (side, wide, color, dx = 0) => {
    g.strokeStyle = color;
    const piece = (a, b, width) => {
      g.lineWidth = width;
      g.beginPath();
      for (let d = a; ; d = Math.min(b, d + 7)) {
        const [x, y] = at(d, side);
        g.lineTo(x + dx, y + dx);
        if (d >= b) break;
      }
      g.stroke();
    };
    if (from) piece(0, from, wide);
    for (let d = from, n = 0; d < tip; d += PIECE / 2, n++)
      piece(
        d,
        Math.min(tip, d + PIECE / 2),
        wide * Math.max(0.35, 1 - ((n * PIECE) / 2 / (tip - from)) * 0.65)
      );
  };
  stem(-1, 1.1 * size, `hsl(${hue - 6} 38% 24%)`);
  stem(1, 2.3 * size, `hsl(${hue - 4} 40% 20%)`);
  stem(1, 1.3 * size, `hsl(${hue - 16} 42% 42%)`, -0.3 * size);

  // Where the vine still grows, its end curls
  const curl = 1 - Math.max(0, Math.min(1, (reach - long) / pace));
  if (curl > 0.05) {
    const [x, y] = at(tip, 1),
      [bx, by] = at(Math.max(0, tip - 5), 1),
      a = Math.atan2(y - by, x - bx);
    g.strokeStyle = `hsl(${hue - 22} 50% 50%)`;
    g.lineWidth = 0.9 * size;
    g.beginPath();
    g.moveTo(x, y);
    let cx = x,
      cy = y;
    for (let i = 0; i < 16; i++) {
      const turn = a - i * i * 0.03;
      cx += Math.cos(turn) * (2.1 - i * 0.1) * size * curl;
      cy += Math.sin(turn) * (2.1 - i * 0.1) * size * curl;
      g.lineTo(cx, cy);
    }
    g.stroke();
  }

  const flowers = [];
  for (let i = 1; i * gap < tip; i++) {
    const d = i * gap,
      k = spring(reach - d, pace),
      [x, y, nx, ny] = at(d, 1),
      n = i + Math.round(seed * 10);
    if (n % 6 === 3) {
      flowers.push([x, y, k, n]);
      continue;
    }
    const side = n % 2 ? 1 : -1,
      sway = Math.sin(t * 1.3 + n * 1.9) * 0.11,
      a = Math.atan2(ny * side, nx * side) + 0.55 * side * (n % 3 ? 1 : -0.6) + sway;
    drawLeaf(
      g,
      x,
      y,
      a - (1 - k) * 0.9 * side,
      (9.5 + ((n * 7) % 5)) * size * k,
      hue - ((n * 5) % 4) * 6,
      26 + ((n * 3) % 4) * 4
    );
  }
  for (const [x, y, k, n] of flowers)
    drawFlower(g, x, y, 6.8 * size, {
      hue: petals(n),
      heart,
      kind: ((n / 6) | 0) % 3,
      turn: n + Math.sin(t * 0.8 + n) * 0.12,
      open: k,
    });
}
