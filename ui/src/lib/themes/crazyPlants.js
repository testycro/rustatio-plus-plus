/**
 * Trees and banks drawn on the layers of the painted sceneries, see crazyScene.js. The red channel is
 * the light received, from the upper right; green is moss and leaves, blue the flowers.
 */
const clamp255 = v => Math.max(0, Math.min(255, v)) | 0;
const ink = light => `rgb(${clamp255(light)},0,0)`;

/** The outline of a maple leaf, its stem at 0, 0 and its tip at `long`, 0. */
export function maple(g, long) {
  const half = [
    [0.06, 0.05],
    [0.02, 0.3],
    [0.13, 0.27],
    [0.2, 0.52],
    [0.31, 0.42],
    [0.47, 0.56],
    [0.44, 0.38],
    [0.58, 0.36],
    [0.5, 0.17],
    [0.66, 0.2],
    [0.72, 0.09],
    [0.8, 0.11],
  ];
  g.beginPath();
  g.moveTo(0, 0);
  for (const [x, y] of half) g.lineTo(x * long, y * long);
  g.lineTo(long, 0);
  for (const [x, y] of half.toReversed()) g.lineTo(x * long, -y * long);
  g.closePath();
}

/**
 * @param {CanvasRenderingContext2D} g
 * @param {number} unit height of the window
 * @param {Function} random see seeded()
 * @param {number[][]} tufts receives where leaves or blossoms grow: x, y, depth of the branch, size
 */
export function gardener(g, unit, random, tufts) {
  /** A branch, from points [x, y, thickness]: whole strokes on top of one another, then its grain. */
  const bark = points => {
    const lit = points.map(([x, y, size], i) => {
      const [ax, ay] = points[Math.max(0, i - 1)],
        [bx, by] = points[Math.min(points.length - 1, i + 1)];
      const long = Math.hypot(bx - ax, by - ay) || 1;
      let ox = (by - ay) / long,
        oy = -(bx - ax) / long;
      // The side turned to the light, in the upper right
      if (ox * 0.5 - oy * 0.8 < 0) [ox, oy] = [-ox, -oy];
      return [x, y, size, ox, oy];
    });
    const stroke = (shift, wide, light, from = 0, to = lit.length - 1) => {
      g.strokeStyle = ink(light);
      for (let i = from; i < to; i++) {
        const [x, y, size, ox, oy] = lit[i],
          [nx, ny, , px, py] = lit[i + 1];
        g.lineWidth = Math.max(0.6, size * wide);
        g.beginPath();
        g.moveTo(x + ox * size * shift, y + oy * size * shift);
        g.lineTo(nx + px * size * shift, ny + py * size * shift);
        g.stroke();
      }
    };
    stroke(0, 1, 30);
    stroke(0.1, 0.76, 48);
    stroke(0.18, 0.54, 74);
    stroke(0.26, 0.34, 108);
    stroke(0.34, 0.16, 150);
    // Furrows along the wood
    if (lit[0][2] < unit * 0.014) return;
    for (let i = 0; i < 190; i++) {
      const from = (random() * (lit.length - 2)) | 0,
        shift = random.between(-0.46, 0.46);
      const base = 40 + (shift + 0.46) * 130;
      stroke(
        shift,
        random.between(0.012, 0.04),
        base * (random() < 0.6 ? 0.45 : 1.5),
        from,
        Math.min(lit.length - 1, from + 2 + ((random() * 5) | 0))
      );
    }
  };
  /** `keep`: the direction the branch is drawn to. */
  const grow = (x, y, a, long, thick, depth, keep = a, share = 0.36) => {
    const steps = Math.max(4, Math.round(long / unit / 0.028));
    const curve = random.between(-0.05, 0.05);
    const path = [];
    for (let i = 0; i < steps; i++) {
      const k = i / steps,
        size = thick * (1 - k * 0.6);
      const nx = x + (Math.cos(a) * long) / steps,
        ny = y + (Math.sin(a) * long) / steps;
      path.push([x, y, size]);
      [x, y] = [nx, ny];
      a += curve + random.between(-0.17, 0.17) + (keep - a) * 0.1;
      if (depth < 3 && i > 0 && random() < share)
        grow(
          x,
          y,
          a + random.between(0.4, 1) * (random() < 0.5 ? -1 : 1),
          long * random.between(0.26, 0.46),
          size * 0.52,
          depth + 1
        );
      if (depth > 0 || k > 0.35) tufts.push([x, y, depth, 1]);
    }
    path.push([x, y, thick * 0.4]);
    bark(path);
    tufts.push([x, y, 3, 1]);
  };
  const strand = (x, y, long) => {
    const steps = Math.round(long / unit / 0.013),
      lean = random.between(-0.05, 0.05);
    g.strokeStyle = ink(44);
    g.lineWidth = Math.max(0.6, unit * 0.0015);
    g.beginPath();
    g.moveTo(x, y);
    for (let i = 1; i <= steps; i++) {
      const k = i / steps,
        px = x + lean * long * k + Math.sin(k * 5 + x) * unit * 0.004,
        py = y + long * k;
      g.lineTo(px, py);
      // Fuller at the top, a few buds at the end
      if (i > 1) tufts.push([px, py, 0, 0.72 - k * 0.3]);
    }
    g.stroke();
  };

  /** A gnarled old tree, on the left (side 1) or on the right (side -1) of the pond. */
  const old = (from, side, limbs) => {
    let x = from,
      y = unit * 1.04;
    const path = [],
      limbsFrom = [];
    let next = 0;
    for (let i = 0; i < 72; i++) {
      const k = i / 3;
      const knot = 1 + 0.2 * Math.sin(k * 1.9 + side) * (1 - k / 30) + 0.06 * Math.sin(k * 5.3);
      // Roots spread at its foot
      path.push([x, y, unit * (0.088 - k * 0.0027) * knot * (1 + 0.7 * Math.max(0, 1 - k / 3.5))]);
      const a = -1.57 + side * (0.42 * Math.sin(k * 0.62 + 0.4) - 0.05 + 0.1 * Math.sin(k * 2.3));
      x += Math.cos(a) * unit * 0.012;
      y += Math.sin(a) * unit * 0.012;
      if (next < limbs.length && k === limbs[next][0]) limbsFrom.push([x, y, ...limbs[next++]]);
    }
    for (const [lx, ly, , turn, long, thick] of limbsFrom) {
      const toward = side > 0 ? turn : Math.PI - turn;
      grow(lx, ly, toward, unit * long, unit * thick, 1, toward, 0.5);
    }
    grow(x, y, -1.57 + side * 0.4, unit * 0.32, unit * 0.026, 1, -1.57 + side * 0.4, 0.5);
    bark(path);
  };
  const limb = (x, y, a, long, thick) => grow(x, y, a, unit * long, unit * thick, 1, a, 0.46);

  // ----- The banks: rocks, clipped bushes, grass -----
  const shine = (dx, dy) => 78 + dx * 46 - dy * 104;
  const bush = (cx, cy, r, azalea) => {
    g.fillStyle = `rgb(12,${azalea ? 90 : 255},${azalea ? 130 : 0})`;
    g.beginPath();
    g.ellipse(cx, cy, r, r * 0.72, 0, Math.PI, 0);
    g.fill();
    for (let i = 0; i < 620; i++) {
      const a = random() * 6.2832,
        d = Math.sqrt(random()),
        dx = Math.cos(a) * d,
        dy = Math.sin(a) * d;
      if (dy > 0.25) continue;
      const light = shine(dx, dy) + random.between(-46, 46);
      const red = azalea && random() < 0.62;
      g.fillStyle = `rgb(${clamp255(light)},${red ? 0 : 255},${red ? 255 : 0})`;
      g.beginPath();
      g.ellipse(
        cx + dx * r * 1.03,
        cy + dy * r * 0.76,
        r * random.between(0.018, 0.05),
        r * random.between(0.014, 0.034),
        random() * 3,
        0,
        6.2832
      );
      g.fill();
    }
  };
  const rock = (cx, cy, r) => {
    const points = Array.from({ length: 11 }, (_, i) => {
      const a = (i / 11) * 6.2832,
        d = random.between(0.78, 1.08);
      return [cx + Math.cos(a) * r * d, cy + Math.sin(a) * r * 0.62 * d];
    });
    const fill = g.createLinearGradient(cx - r * 0.5, cy + r * 0.5, cx + r * 0.4, cy - r * 0.6);
    fill.addColorStop(0, ink(24));
    fill.addColorStop(0.5, ink(96));
    fill.addColorStop(1, ink(190));
    g.save();
    g.fillStyle = fill;
    g.beginPath();
    points.forEach(([px, py]) => g.lineTo(px, py));
    g.closePath();
    g.fill();
    g.clip();
    // Grain of the stone, and moss on its back
    for (let i = 0; i < 260; i++) {
      const dx = random.between(-1, 1),
        dy = random.between(-0.62, 0.62),
        mossy = dy < -0.12 + 0.2 * Math.sin(dx * 5 + cx) && random() < 0.86;
      g.fillStyle = mossy
        ? `rgb(${clamp255(shine(dx, dy) + random.between(-30, 50))},255,0)`
        : `rgba(${random() < 0.5 ? 8 : 190},0,0,.2)`;
      g.beginPath();
      g.ellipse(
        cx + dx * r,
        cy + dy * r,
        r * random.between(0.02, 0.08),
        r * random.between(0.015, 0.04),
        random() * 3,
        0,
        6.2832
      );
      g.fill();
    }
    g.restore();
  };
  const tuft = (cx, cy, r) => {
    for (let i = 0; i < 74; i++) {
      const k = random.between(-1, 1),
        high = r * random.between(0.6, 1.15) * (1 - 0.35 * Math.abs(k));
      g.strokeStyle = `rgb(${clamp255(40 + i * 1.7 + k * 40 + random() * 60)},255,0)`;
      g.lineWidth = Math.max(0.6, r * 0.022);
      g.beginPath();
      g.moveTo(cx + k * r * 0.14, cy);
      g.quadraticCurveTo(
        cx + k * r * 0.45,
        cy - high * 1.05,
        cx + k * r * 1.05,
        cy - high * (0.72 - 0.4 * Math.abs(k))
      );
      g.stroke();
    }
  };

  return { bark, grow, old, limb, strand, bush, rock, tuft };
}
