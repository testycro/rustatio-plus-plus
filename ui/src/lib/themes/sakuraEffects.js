/**
 * Effects of the Crazy Sakura theme: cherry trees in blossom before Mount Fuji. Each view is another
 * hour, from dawn to night. Petals follow the wind stirred by the pointer, a lucky cat counts the
 * uploads. The landscape is in sakuraScene.js, the styles in sakura.css. Loaded by themeStore only
 * while the theme is selected.
 */
import { between, clamp, startElement } from './crazyElement.js';
import { HANAMI, crowns, hanami as scenery } from './sakuraScene.js';

const TAU = Math.PI * 2;
/** Slows down towards the end. */
const ease = v => 1 - (1 - clamp(v)) ** 3;

/** @param {object} settings see crazySettings/sakura.js, read at every frame */
export function startSakuraEffects(settings) {
  return startElement(settings, kit => {
    const { glow } = kit;
    const petals = [],
      strokes = [],
      lanterns = [],
      coins = [],
      rockets = [],
      sparks = [];
    let gust = 0,
      gustAt = -1,
      drift = 0,
      luck = 0,
      // Already in blossom when the theme opens, the last ones open then
      bloom = settings.bloom * 0.7,
      wilted = 0,
      stir = { x: 0, y: 0 };
    // The branches moved by the pointer: they swing back like springs
    const push = { x: 0, y: 0, vx: 0, vy: 0 };

    /** From dawn (0) to night (1): each view is later, and the setting makes them all start later. */
    const hour = () => settings.hour + kit.level * (1 - settings.hour);

    // ----- Petals: pictures of both faces, made again when the hue changes -----
    let faces = [],
      dyed = null;
    const dye = () => {
      // They darken with the evening, step by step
      const night = Math.round(clamp((hour() - 0.55) / 0.45) * 5) / 5,
        key = `${settings.hue} ${night}`;
      if (dyed === key) return;
      dyed = key;
      const shade = 1 - night * 0.2,
        rich = 1 - night * 0.45;
      faces = [
        [97, 86, 72],
        [95, 80, 64],
        [90, 72, 56],
      ].map(tones => {
        const [tip, middle, heart] = tones.map(tone => tone * shade);
        const face = document.createElement('canvas');
        face.width = face.height = 48;
        const g = face.getContext('2d');
        const fill = g.createLinearGradient(4, 0, 44, 0);
        fill.addColorStop(0, `hsl(${settings.hue} ${78 * rich}% ${heart}%)`);
        fill.addColorStop(0.45, `hsl(${settings.hue} ${85 * rich}% ${middle}%)`);
        fill.addColorStop(1, `hsl(${settings.hue} ${90 * rich}% ${tip}%)`);
        g.fillStyle = fill;
        g.beginPath();
        g.moveTo(4, 24);
        g.bezierCurveTo(12, 6, 32, 4, 44, 17);
        g.lineTo(38.5, 23);
        g.lineTo(45, 29);
        g.bezierCurveTo(32, 44, 12, 42, 4, 24);
        g.fill();
        g.strokeStyle = `hsl(${settings.hue} 70% ${heart}% / 0.35)`;
        g.lineWidth = 0.8;
        g.beginPath();
        for (const y of [15, 24, 33]) {
          g.moveTo(7, 24);
          g.quadraticCurveTo(20, y, 36, 24 + (y - 24) * 1.1);
        }
        g.stroke();
        return face;
      });
    };
    const drawPetal = (g, x, y, size, a, flip, alpha) => {
      const turned = Math.cos(flip);
      g.save();
      g.globalAlpha = alpha * kit.dim;
      g.translate(x, y);
      g.rotate(a);
      g.scale(1, Math.abs(turned) * 0.85 + 0.15);
      g.drawImage(
        faces[turned > 0.35 ? 0 : turned > -0.3 ? 1 : 2],
        -size / 2,
        -size / 2,
        size,
        size
      );
      g.restore();
    };
    const petal = (extra = {}) => ({
      x: Math.random() * kit.w,
      y: Math.random() * kit.floor,
      vx: 0,
      vy: 0,
      a: Math.random() * TAU,
      turn: between(-1.2, 1.2),
      flip: Math.random() * TAU,
      spin: between(1.2, 3),
      // A few are close to the eye
      size: Math.random() < 0.08 ? between(20, 30) : between(8, 15),
      born: 1,
      ...extra,
    });
    /** A petal that comes off one of the near trees. */
    const fallen = (extra = {}) => {
      const from = crowns[(Math.random() * crowns.length) | 0];
      if (!from) return petal({ y: -20, ...extra });
      return petal({ x: from[0] * kit.w, y: from[1] * kit.h, vx: 8, vy: 4, born: 0, ...extra });
    };
    /** Petals leave the trees all at once. */
    const shed = count => {
      for (let i = 0; i < count && petals.length < 520; i++)
        petals.push(fallen({ brief: between(4, 8) }));
    };
    /** The trees lose their blossoms, then bloom again. */
    const season = () => {
      if (wilted) return;
      wilted = 4.2;
      gust = Math.min(1.8, gust + 1);
      gustAt = -0.4;
      for (let i = 0; i < 9; i++) kit.after(i * 330, () => shed(38));
    };
    const scatterPetals = (x, y, count, force) => {
      for (let i = 0; i < count && petals.length < 520; i++) {
        const a = Math.random() * TAU,
          v = force * between(0.3, 1);
        petals.push(
          petal({
            x,
            y,
            vx: Math.cos(a) * v,
            vy: Math.sin(a) * v - force * 0.3,
            brief: between(1.6, 3.6),
          })
        );
      }
    };
    const wind = (x, y, t) => {
      const strong = settings.breeze * (1 + gust * 5);
      let vx =
          strong * (24 + 20 * Math.sin(y * 0.006 + t * 0.6) + 12 * Math.sin(x * 0.004 - t * 0.9)),
        vy = strong ** 0.5 * 12 * Math.sin(x * 0.009 + t * 1.2);
      if (kit.pointer) {
        const dx = x - kit.pointer.x,
          dy = y - kit.pointer.y,
          k = Math.exp(-(dx * dx + dy * dy) / 13000);
        vx += (stir.x * 0.6 - dy * 0.7) * k;
        vy += (stir.y * 0.6 + dx * 0.7) * k;
      }
      return [vx, vy];
    };
    const blow = (power = 1) => {
      gust = Math.min(1.8, gust + power);
      gustAt = -0.4;
      for (let i = 0; i < 4; i++) kit.after(300 + i * 350, () => shed(14 * power));
      for (let i = 0; i < 90 * power && petals.length < 520; i++)
        petals.push(petal({ x: between(-700, 0), vx: 200, brief: between(4, 7) }));
    };

    // ----- The carpet of petals above the lower edge -----
    let carpet = null,
      laid = '';
    const lay = () => {
      const key = `${kit.w} ${settings.carpet} ${dyed} ${kit.dpr}`;
      if (key === laid) return;
      laid = key;
      carpet = null;
      const high = settings.carpet;
      if (!high) return;
      carpet = document.createElement('canvas');
      carpet.width = Math.round(kit.w * kit.dpr);
      carpet.height = Math.round((high + 14) * kit.dpr);
      const g = carpet.getContext('2d');
      g.scale(kit.dpr, kit.dpr);
      const count = Math.min(4200, (kit.w * (high + 8)) / 24);
      const heap = x => 0.62 + 0.24 * Math.sin(x * 0.0061 + 1) + 0.14 * Math.sin(x * 0.019 + 4);
      for (let i = 0; i < count; i++) {
        const k = i / count,
          x = Math.random() * kit.w,
          y = high + 12 - high * heap(x) * (1 - k) * Math.random() ** 0.6;
        const size = between(8, 13);
        g.save();
        g.translate(x, y);
        g.rotate(Math.random() * TAU);
        g.scale(1, between(0.3, 0.8));
        g.drawImage(
          faces[Math.random() < 0.25 + k * 0.45 ? 0 : Math.random() < 0.6 ? 1 : 2],
          -size / 2,
          -size / 2,
          size,
          size
        );
        g.restore();
      }
    };

    /** A whole blossom, `open` from 0 to 1. */
    const blossom = (g, x, y, r, open, turn) => {
      if (open <= 0.02) return;
      g.save();
      g.translate(x, y);
      g.rotate(turn);
      for (let i = 0; i < 5; i++) {
        g.rotate(TAU / 5);
        g.drawImage(faces[i % 2], 0, -r * 0.5 * open, r * (0.5 + 0.5 * open), r * open);
      }
      g.strokeStyle = `hsl(${settings.hue} 75% 48%)`;
      g.fillStyle = '#ffe9a0';
      g.lineWidth = Math.max(0.4, r * 0.035);
      for (let i = 0; i < 9 && r > 5; i++) {
        const a = (i / 9) * TAU + 0.3,
          long = r * (0.26 + (i % 3) * 0.06) * open;
        g.beginPath();
        g.moveTo(0, 0);
        g.lineTo(Math.cos(a) * long, Math.sin(a) * long);
        g.stroke();
        g.fillRect(
          Math.cos(a) * long - r * 0.035,
          Math.sin(a) * long - r * 0.035,
          r * 0.07,
          r * 0.07
        );
      }
      g.restore();
    };

    // ----- Click: a circle in one brush stroke -----
    const brush = (x, y, power) => {
      strokes.push({
        x,
        y,
        r: 34 * power ** 0.7,
        age: 0,
        from: Math.random() * TAU,
        hairs: Array.from({ length: 15 }, (_, i) => ({
          off: (i / 14 - 0.5) * 2,
          dry: between(0.62, 1.02),
          ink: between(0.35, 0.95),
        })),
      });
      if (strokes.length > 14) strokes.shift();
      scatterPetals(x, y, 12 * power, 210);
      kit.wave(x, y, power * 0.7);
    };
    const drawStrokes = (g, dt) => {
      for (let i = strokes.length - 1; i >= 0; i--) {
        const s = strokes[i];
        s.age += dt;
        if (s.age > 1.7) {
          strokes.splice(i, 1);
          continue;
        }
        const drawn = ease(s.age / 0.55) * 5.75,
          fade = clamp((1.7 - s.age) / 0.8);
        for (const hair of s.hairs) {
          // The brush is wide at first, and dries on the way
          const end = Math.min(drawn, 5.75 * hair.dry);
          g.strokeStyle = `hsl(${settings.hue} 70% ${88 - Math.abs(hair.off) * 14}% / ${hair.ink * fade * kit.dim})`;
          g.lineWidth = s.r * 0.035;
          g.beginPath();
          for (let a = 0; a <= end; a += 0.16) {
            const wide = s.r * 0.17 * (1 - (a / 5.75) * 0.55),
              r = s.r + hair.off * wide + a * s.r * 0.018;
            g.lineTo(s.x + Math.cos(s.from + a) * r, s.y + Math.sin(s.from + a) * r);
          }
          g.stroke();
        }
        g.globalAlpha = fade * kit.dim;
        blossom(g, s.x, s.y, s.r * 0.62, ease(s.age / 0.8), s.from + s.age * 0.3);
        g.globalAlpha = kit.dim;
      }
    };

    // ----- Sky lanterns, for the uploads -----
    const drawLantern = (g, l, t) => {
      const flicker = 0.85 + 0.15 * Math.sin(t * 9 + l.seed * 7);
      glow(g, l.x, l.y + 3 * l.s, 34 * l.s, 28, 0.62 * l.alpha * flicker);
      g.save();
      g.globalAlpha = l.alpha * kit.dim;
      g.translate(l.x, l.y);
      g.rotate(Math.sin(t * 1.1 + l.seed) * 0.11);
      g.scale(l.s, l.s);
      const fill = g.createRadialGradient(0, 6, 1, 0, 2, 15);
      fill.addColorStop(0, '#fff3c4');
      fill.addColorStop(0.4, '#ffb95a');
      fill.addColorStop(1, '#d6561f');
      g.fillStyle = fill;
      g.beginPath();
      g.moveTo(-6, 9);
      g.bezierCurveTo(-9, 2, -10, -10, 0, -11);
      g.bezierCurveTo(10, -10, 9, 2, 6, 9);
      g.closePath();
      g.fill();
      g.strokeStyle = '#8a2f1266';
      g.lineWidth = 0.6;
      g.beginPath();
      for (const x of [-3.4, 0, 3.4]) {
        g.moveTo(x * 0.6, -10.8);
        g.quadraticCurveTo(x * 1.9, -2, x * 1.1, 9);
      }
      g.stroke();
      g.strokeStyle = '#7b2a12';
      g.lineWidth = 1.1;
      g.beginPath();
      g.moveTo(-6, 9);
      g.lineTo(6, 9);
      g.stroke();
      g.restore();
    };

    // ----- Fireworks over the lake -----
    const shoot = (
      x = between(kit.w * 0.12, kit.w * 0.88),
      top = between(kit.h * 0.14, kit.h * 0.45)
    ) => {
      if (rockets.length < 14)
        rockets.push({
          x,
          y: kit.floor,
          top,
          from: kit.floor,
          age: 0,
          hue: [settings.hue, settings.hue2 + 14, 200, 275, 130][(Math.random() * 5) | 0],
        });
    };
    const drawFireworks = (g, dt) => {
      for (let i = rockets.length - 1; i >= 0; i--) {
        const r = rockets[i];
        r.age += dt;
        const k = ease(r.age / 1.05);
        r.y = r.from + (r.top - r.from) * k;
        glow(g, r.x + Math.sin(r.age * 16) * 1.6, r.y, 8, 42, 0.9);
        if (r.age < 1.02) continue;
        rockets.splice(i, 1);
        kit.wave(r.x, r.y, 0.5);
        // Two spheres, one inside the other
        for (const [count, force, hue] of [
          [64, 250, r.hue],
          [28, 130, r.hue + 46],
        ])
          for (let n = 0; n < count && sparks.length < 900; n++) {
            const a = Math.random() * TAU,
              up = Math.acos(between(-1, 1)),
              v = force * between(0.92, 1.04);
            sparks.push({
              x: r.x,
              y: r.y,
              vx: Math.cos(a) * Math.sin(up) * v,
              vy: Math.cos(up) * v,
              hue,
              age: 0,
              long: between(1.3, 2.2),
            });
          }
      }
      g.globalCompositeOperation = 'lighter';
      for (let i = sparks.length - 1; i >= 0; i--) {
        const s = sparks[i];
        s.age += dt;
        if (s.age > s.long) {
          sparks.splice(i, 1);
          continue;
        }
        const slow = 1 - Math.min(1, dt * 1.7);
        s.vx *= slow;
        s.vy = s.vy * slow + 46 * dt;
        s.x += s.vx * dt;
        s.y += s.vy * dt;
        const k = 1 - s.age / s.long;
        g.strokeStyle = `hsl(${s.hue} 100% ${62 + k * 26}% / ${k * kit.dim * (s.age > 0.9 ? 0.55 + 0.45 * Math.sin(s.age * 40 + i) : 1)})`;
        g.lineWidth = 0.7 + k * 1.3;
        g.beginPath();
        g.moveTo(s.x, s.y);
        g.lineTo(s.x - s.vx * 0.075, s.y - s.vy * 0.075);
        g.stroke();
      }
      g.globalCompositeOperation = 'source-over';
    };

    // ----- The paper crane that flies around the pointer -----
    const crane = { x: 0, y: 0, vx: 0, vy: 0, side: 1, seen: false, beat: 0 };
    const facet = (g, light, points, hue = settings.hue2 - 20, colored = 72) => {
      g.fillStyle = `hsl(${hue} ${colored}% ${light}%)`;
      g.beginPath();
      points.forEach(([x, y]) => g.lineTo(x, y));
      g.closePath();
      g.fill();
    };
    const drawCrane = (g, dt, t) => {
      const size = settings.crane;
      if (!size || !kit.pointer || kit.dim < 1) {
        crane.seen = false;
        return;
      }
      const at = kit.pointer,
        side = at.x > kit.w - 110 ? -1 : 1;
      const goalX = at.x + side * (46 + 12 * size) + Math.cos(t * 0.8) * 24,
        goalY = Math.max(26, at.y - 34 - 12 * size + Math.sin(t * 1.25) * 12);
      if (!crane.seen) Object.assign(crane, { x: goalX, y: goalY, vx: 0, vy: 0, seen: true });
      crane.vx += ((goalX - crane.x) * 13 - crane.vx * 4.6) * dt;
      crane.vy += ((goalY - crane.y) * 13 - crane.vy * 4.6) * dt;
      crane.x += crane.vx * dt;
      crane.y += crane.vy * dt;
      if (Math.abs(crane.vx) > 14)
        crane.side += (Math.sign(crane.vx) - crane.side) * Math.min(1, dt * 7);
      crane.beat += dt * (4.5 + Math.min(11, Math.hypot(crane.vx, crane.vy) / 42));
      const wing = Math.sin(crane.beat),
        up = -15 * wing - 5;
      g.save();
      g.translate(crane.x, crane.y + wing * 2 * size);
      g.scale((Math.abs(crane.side) < 0.15 ? 0.15 : crane.side) * size, size);
      g.rotate(clamp(crane.vy / 700, -0.4, 0.4));
      g.shadowColor = '#0007';
      g.shadowBlur = 5;
      // Far wing, tail, neck and head, body, near wing
      facet(g, 40, [
        [-5, -1],
        [7, -2],
        [3, up * 1.12 - 3],
        [-4, up * 0.7],
      ]);
      g.shadowBlur = 0;
      facet(g, 52, [
        [-5, 0],
        [-23, -9],
        [-2, 5],
      ]);
      facet(g, 43, [
        [-5, 0],
        [-23, -9],
        [-7, -2],
      ]);
      facet(g, 58, [
        [5, 0],
        [19, -13],
        [2, 5],
      ]);
      facet(g, 48, [
        [5, 0],
        [19, -13],
        [8, -1],
      ]);
      facet(g, 66, [
        [19, -13],
        [25.5, -8.5],
        [16.5, -10.4],
      ]);
      facet(g, 57, [
        [-8, -1],
        [0, -4],
        [9, -1],
        [0, 7],
      ]);
      facet(g, 47, [
        [-8, -1],
        [0, 1],
        [0, 7],
      ]);
      facet(g, 64, [
        [-7, 0],
        [8, 0],
        [-1, up * 1.5],
      ]);
      facet(g, 54, [
        [-7, 0],
        [0.5, 0],
        [-1, up * 1.5],
      ]);
      // Gold flowers printed on the paper
      g.fillStyle = '#ffe2a0';
      for (const [k, x] of [
        [0.3, 1.4],
        [0.55, 0.4],
        [0.2, -3],
      ]) {
        g.beginPath();
        g.arc(x, up * 1.5 * k, 0.9, 0, TAU);
        g.fill();
      }
      g.restore();
    };

    // ----- The lucky cat, waving faster when more is uploaded -----
    const cat = { wave: 0, wink: 3 };
    const drawCat = (g, dt, t) => {
      const size = settings.cat * 0.92;
      if (!size) return;
      luck = Math.max(0, luck - dt);
      cat.wave += dt * (2.2 + kit.rate * 9 + (luck ? 13 : 0));
      cat.wink = cat.wink < 0 ? between(3, 8) : cat.wink - dt;
      const x = kit.w * 0.8,
        paw = Math.sin(cat.wave) * 0.42 - 0.12;
      g.save();
      g.globalAlpha = kit.dim;
      g.translate(x, kit.floor + 1);
      g.scale(size, size);
      const fur = (cx, cy, r) => {
        const fill = g.createRadialGradient(
          cx + r * 0.35,
          cy - r * 0.45,
          r * 0.1,
          cx,
          cy,
          r * 1.25
        );
        fill.addColorStop(0, '#ffffff');
        fill.addColorStop(0.6, '#f6ece8');
        fill.addColorStop(1, '#c9aeb4');
        return fill;
      };
      // Raised paw, behind the head
      g.save();
      g.translate(12, -25);
      g.rotate(paw);
      g.fillStyle = fur(3, -12, 9);
      g.beginPath();
      g.moveTo(-5, 3);
      g.quadraticCurveTo(-3, -12, -2.6, -18);
      g.arc(2.4, -19, 5.4, Math.PI, 0.6);
      g.quadraticCurveTo(7, -10, 6, 4);
      g.fill();
      g.fillStyle = '#ef8fa0';
      for (const [px, py] of [
        [-0.4, -20.6],
        [2.4, -22],
        [5.2, -20.6],
      ]) {
        g.beginPath();
        g.arc(px, py, 1, 0, TAU);
        g.fill();
      }
      g.restore();
      // Body and feet
      g.fillStyle = fur(0, -14, 17);
      g.beginPath();
      g.moveTo(-15, 0);
      g.bezierCurveTo(-21, -14, -14, -28, 0, -28);
      g.bezierCurveTo(14, -28, 21, -14, 15, 0);
      g.closePath();
      g.fill();
      for (const side of [-1, 1]) {
        g.fillStyle = fur(side * 9, -3, 7);
        g.beginPath();
        g.ellipse(side * 9, -2.6, 6.6, 3.6, 0, 0, TAU);
        g.fill();
      }
      // Head and ears
      for (const side of [-1, 1]) {
        g.fillStyle = side < 0 ? '#e6a45c' : '#f3e8e4';
        g.beginPath();
        g.moveTo(side * 14.5, -37);
        g.lineTo(side * 13.5, -54);
        g.lineTo(side * 3.5, -48);
        g.fill();
        g.fillStyle = '#e5677f';
        g.beginPath();
        g.moveTo(side * 12.2, -42);
        g.lineTo(side * 12, -50);
        g.lineTo(side * 6.4, -46.5);
        g.fill();
      }
      g.fillStyle = fur(0, -37, 16);
      g.beginPath();
      g.ellipse(0, -36.5, 16.4, 13, 0, 0, TAU);
      g.fill();
      // Patch, cheeks, eyes, muzzle
      g.fillStyle = '#e6a45c';
      g.beginPath();
      g.ellipse(-9.6, -45, 5.4, 3.6, -0.6, 0, TAU);
      g.fill();
      g.fillStyle = '#ff8fa566';
      for (const side of [-1, 1]) {
        g.beginPath();
        g.ellipse(side * 10.4, -32.6, 2.9, 1.8, 0, 0, TAU);
        g.fill();
      }
      g.strokeStyle = '#33222a';
      g.lineWidth = 1.25;
      g.beginPath();
      for (const side of [-1, 1]) {
        if (cat.wink < 0.16) {
          g.moveTo(side * 6.6 - 2.4, -38);
          g.lineTo(side * 6.6 + 2.4, -38);
        } else {
          g.moveTo(side * 6.6 + 2.7, -37);
          g.arc(side * 6.6, -37, 2.7, 0, Math.PI, true);
        }
      }
      g.moveTo(-3, -31.6);
      g.quadraticCurveTo(-1.4, -29.6, 0, -31.8);
      g.quadraticCurveTo(1.4, -29.6, 3, -31.6);
      g.stroke();
      g.lineWidth = 0.6;
      g.beginPath();
      for (const side of [-1, 1])
        for (const y of [-34.6, -32.6]) {
          g.moveTo(side * 12, y);
          g.lineTo(side * 19, y - 1 + (y + 34.6) * 0.8);
        }
      g.stroke();
      g.fillStyle = '#e5677f';
      g.beginPath();
      g.ellipse(0, -33, 1.5, 1.1, 0, 0, TAU);
      g.fill();
      // Collar and bell
      g.strokeStyle = '#d32638';
      g.lineWidth = 3;
      g.beginPath();
      g.moveTo(-11, -25.6);
      g.quadraticCurveTo(0, -20.4, 11, -25.6);
      g.stroke();
      const gold = g.createRadialGradient(1, -22.4, 0.3, 0, -21, 4);
      gold.addColorStop(0, '#fff6c8');
      gold.addColorStop(0.5, '#f4bf3a');
      gold.addColorStop(1, '#9a6410');
      g.fillStyle = gold;
      g.beginPath();
      g.arc(0, -20.6, 3, 0, TAU);
      g.fill();
      // Gold coin held against the belly, with the two "+" of the logo
      g.save();
      g.translate(-5, -11);
      g.rotate(-0.16);
      const shine = g.createLinearGradient(-6, -9, 6, 9);
      shine.addColorStop(0, '#fff0b0');
      shine.addColorStop(0.5, '#eeb42f');
      shine.addColorStop(1, '#b87a16');
      g.fillStyle = shine;
      g.beginPath();
      g.ellipse(0, 0, 5.6, 8.6, 0, 0, TAU);
      g.fill();
      g.strokeStyle = '#8c5a0e';
      g.lineWidth = 0.9;
      g.beginPath();
      for (const y of [-3.2, 3]) {
        g.moveTo(-1.9, y);
        g.lineTo(1.9, y);
        g.moveTo(0, y - 1.9);
        g.lineTo(0, y + 1.9);
      }
      g.stroke();
      g.restore();
      g.fillStyle = fur(-12, -10, 6);
      g.beginPath();
      g.ellipse(-11.6, -10, 4.4, 3.4, 0.5, 0, TAU);
      g.fill();
      g.restore();
      // A coin falls from time to time while something is uploaded
      if (luck && Math.random() < dt * 30) rain(1);
      else if (kit.rate > 0.02 && Math.sin(cat.wave) > 0.99 && Math.random() < kit.rate * 0.5)
        coins.push(coin(x + 14 * size, kit.floor - 46 * size, between(-50, 50), -170));
      if (t && luck) glow(g, x, kit.floor - 24 * size, 74 * size, 46, 0.4 * Math.min(1, luck));
    };
    const coin = (x, y, vx, vy) => ({
      x,
      y,
      vx,
      vy,
      flip: Math.random() * TAU,
      a: between(-0.5, 0.5),
      s: between(0.7, 1.1),
      age: 0,
      hops: 0,
    });
    const rain = count => {
      for (let i = 0; i < count && coins.length < 160; i++)
        coins.push(
          coin(Math.random() * kit.w, between(-90, -10), between(-20, 20), between(60, 200))
        );
    };
    const drawCoins = (g, dt) => {
      for (let i = coins.length - 1; i >= 0; i--) {
        const c = coins[i];
        c.age += dt;
        c.vy += 640 * dt;
        c.x += c.vx * dt;
        c.y += c.vy * dt;
        c.flip += dt * 9;
        if (c.y > kit.floor - 5 && c.vy > 0 && c.hops < 2) {
          c.y = kit.floor - 5;
          c.vy *= -0.42;
          c.hops += 1;
          c.age = Math.max(c.age, 6);
        }
        if (c.y > kit.floor + 24 || c.age > 7.5) {
          coins.splice(i, 1);
          continue;
        }
        const face = Math.cos(c.flip);
        g.save();
        g.globalAlpha = clamp((7.5 - c.age) * 1.5) * kit.dim;
        g.translate(c.x, c.y);
        g.rotate(c.a);
        g.scale(c.s * (Math.abs(face) * 0.9 + 0.1), c.s);
        g.fillStyle = `hsl(43 88% ${50 + face * 16}%)`;
        g.beginPath();
        g.ellipse(0, 0, 6, 9, 0, 0, TAU);
        g.fill();
        g.strokeStyle = '#97650f';
        g.lineWidth = 0.9;
        g.stroke();
        g.fillStyle = '#97650f';
        for (const y of [-3.4, 3.2]) {
          g.fillRect(-2, y - 0.5, 4, 1);
          g.fillRect(-0.5, y - 2, 1, 4);
        }
        g.restore();
      }
    };

    // ----- A branch blossoms along the hovered row -----
    let climbed = null,
      climb = 0;
    const drawRow = (g, dt, t) => {
      const row = kit.rowBox();
      if (kit.row !== climbed) {
        climbed = kit.row;
        climb = 0;
      }
      if (!row || !settings.row) return;
      climb = Math.min(row.w + 160, climb + dt * Math.max(560, row.w));
      const size = Math.min(1.7, settings.row ** 0.5),
        foot = row.y + row.h - 2.5;
      const line = x => foot + Math.sin(x * 0.023) * 1.7 + Math.sin(x * 0.061) * 0.8;
      const end = Math.min(row.w, climb);
      g.save();
      g.transform(...row.matrix);
      g.globalAlpha = 0.95;
      g.strokeStyle = '#4b3034';
      for (let x = 0; x < end; x += 12) {
        g.lineWidth = (2.6 - 1.7 * (x / row.w)) * size;
        g.beginPath();
        g.moveTo(row.x + x, line(x));
        g.lineTo(row.x + Math.min(end, x + 12), line(Math.min(end, x + 12)));
        g.stroke();
      }
      const gap = 31 / size;
      for (let i = 1; i * gap < climb && i * gap < row.w; i++) {
        const x = i * gap + Math.sin(i * 7.3) * 9,
          open = ease((climb - x) / 150),
          up = (0.5 + ((i * 0.618) % 1) * 3) * size;
        g.lineWidth = 0.9 * size;
        g.beginPath();
        g.moveTo(row.x + x - 5, line(x));
        g.lineTo(row.x + x, line(x) - up * open);
        g.stroke();
        blossom(
          g,
          row.x + x,
          line(x) - up * open,
          (i % 3 ? 4 : 5.4) * size,
          open * (i % 4 ? 1 : 0.55),
          i + Math.sin(t + i) * 0.1
        );
      }
      g.restore();
    };

    // ----- The interface leaves with the wind, then comes back -----
    let gone = false;
    const hanami = () => {
      if (gone) return;
      gone = true;
      blow(1.8);
      kit.after(500, () => blow(1.4));
      kit.scatter(
        i => {
          const x = kit.w * between(0.8, 1.3),
            y = between(-300, 120),
            a = between(200, 500) * (i % 2 ? 1 : -1);
          return [
            { transform: 'perspective(900px)', opacity: 1, easing: 'cubic-bezier(.5,0,.9,.6)' },
            {
              transform: `perspective(900px) translate(${x * 0.35}px, ${y - 60}px) rotate(${a / 3}deg) rotateY(${a / 2}deg) scale(.6)`,
              opacity: 1,
              offset: 0.22,
            },
            {
              transform: `perspective(900px) translate(${x}px, ${y}px) rotate(${a}deg) rotateY(${a}deg) scale(.12)`,
              opacity: 0,
              offset: 0.42,
            },
            {
              transform: 'perspective(900px) translateY(-46px) rotateX(-28deg) scale(1.03)',
              opacity: 0,
              offset: 0.6,
              easing: 'cubic-bezier(.2,.8,.3,1)',
            },
            { transform: 'perspective(900px)', opacity: 1 },
          ];
        },
        4200,
        600
      );
      kit.after(4900, () => (gone = false));
    };

    const catAt = (x, y) =>
      settings.cat &&
      Math.abs(x - kit.w * 0.8) < 22 * settings.cat &&
      y > kit.floor - 56 * settings.cat &&
      y < kit.floor + 4;

    let walked = null;
    return {
      fragment: HANAMI,
      scenery,
      uniforms: () => ({
        view: hour(),
        clouds: settings.clouds,
        mist: settings.mist,
        petals: settings.petals / 30,
        breeze: settings.breeze,
        supple: settings.branches,
        lanterns: settings.lanterns,
        drift,
        bloom: kit.still() ? settings.bloom : bloom,
        gust: kit.still() ? 0 : gust,
        gustAt,
        push: [push.x, push.y],
      }),
      styles: () => ({ sway: settings.sway }),
      onPress(x, y, target) {
        if (catAt(x, y)) {
          luck = Math.max(luck, 1.4);
          return;
        }
        const power = settings.click * (target.closest?.('button') ? 1 : 0.8);
        if (power) brush(x, y, power);
      },
      onMove(x, y) {
        const now = performance.now();
        if (walked) {
          const dt = Math.max(8, now - walked.now) / 1000;
          stir.x += (clamp((x - walked.x) / dt, -1200, 1200) - stir.x) * 0.3;
          stir.y += (clamp((y - walked.y) / dt, -1200, 1200) - stir.y) * 0.3;
        }
        walked = { x, y, now };
      },
      onType: box => scatterPetals(between(box.left, box.right), box.top, 3, 90),
      onWhole(box) {
        for (let i = 0; i < 3; i++)
          kit.after(i * 320, () => shoot(clamp(box.x + between(-160, 160), 60, kit.w - 60)));
        luck = Math.max(luck, 2.5);
        shed(24);
      },
      onUpload(box, rate) {
        if (
          lanterns.length < 24 &&
          Math.random() < settings.traffic * clamp(0.006 + rate / 40000, 0, 0.07)
        )
          lanterns.push({
            x: box.x + box.width * 0.4,
            y: box.y + box.height / 2,
            s: between(0.6, 1),
            seed: Math.random() * 9,
            age: 0,
            alpha: 0,
          });
      },
      onView: () => blow(0.8),
      onLogo: hanami,
      button(g, w, h, t, age) {
        const dawn = clamp(age * 0.8 * settings.fill);
        const fill = g.createLinearGradient(0, 0, 0, h);
        fill.addColorStop(0, `hsl(${settings.hue - 50} 38% ${26 + dawn * 10}%)`);
        fill.addColorStop(1, `hsl(${settings.hue + 6} 62% ${38 + dawn * 16}%)`);
        g.fillStyle = fill;
        g.fillRect(0, 0, w, h);
        // The sun comes up behind the waves
        const r = Math.min(h * 0.4, w * 0.4),
          y = h * (1.25 - 0.78 * ease(dawn));
        const halo = g.createRadialGradient(w / 2, y, r * 0.6, w / 2, y, r * 3);
        halo.addColorStop(0, `hsl(${settings.hue2} 100% 72% / 0.7)`);
        halo.addColorStop(1, `hsl(${settings.hue2} 100% 60% / 0)`);
        g.fillStyle = halo;
        g.fillRect(0, 0, w, h);
        g.fillStyle = '#d9283a';
        g.beginPath();
        g.arc(w / 2, y, r, 0, TAU);
        g.fill();
        const wide = Math.max(7, h * 0.3);
        for (let line = 0; line < 2; line++)
          for (
            let x = -wide + ((t * 5) % (wide * 2)) - line * wide;
            x < w + wide * 2;
            x += wide * 2
          )
            for (const [k, light] of [
              [1, 24],
              [0.72, 88],
              [0.56, 24],
              [0.3, 88],
            ]) {
              g.fillStyle = `hsl(${settings.hue - 100} ${light > 50 ? 60 : 45}% ${light}%)`;
              g.beginPath();
              g.arc(x, h * (0.98 + line * 0.13), wide * k, Math.PI, 0);
              g.fill();
            }
        for (let i = 0; i < 6; i++) {
          const k = (t * (0.24 + (i % 3) * 0.07) + i * 0.37) % 1;
          drawPetal(
            g,
            (((i * 0.618) % 1) + k * 0.25) * w,
            k * (h + 10) - 5,
            7,
            t + i,
            t * 2 + i,
            0.95 / kit.dim
          );
        }
      },
      paint(g, dt, t) {
        dye();
        gust = Math.max(0, gust - dt * 0.55);
        gustAt += dt * 0.85;
        wilted = Math.max(0, wilted - dt);
        // Blossoms open slowly, and fall faster
        const full = wilted ? 0 : settings.bloom;
        bloom += clamp(full - bloom, -dt * 0.32, dt * 0.17);
        for (const axis of ['x', 'y']) {
          const v = `v${axis}`;
          push[v] +=
            (clamp(stir[axis] * 0.00009 * settings.branches, -0.05, 0.05) * 60 -
              push[axis] * 60 -
              push[v] * 3.4) *
            dt;
          push[axis] += push[v] * dt;
        }
        stir.x *= 1 - Math.min(1, dt * 5);
        stir.y *= 1 - Math.min(1, dt * 5);
        const goal = kit.pointer ? kit.pointer.x / kit.w - 0.5 : 0;
        drift += (goal - drift) * Math.min(1, dt * 1.4);
        g.globalAlpha = kit.dim;

        drawFireworks(g, dt);
        drawRow(g, dt, t);
        lay();
        g.globalAlpha = kit.dim;
        if (carpet)
          g.drawImage(
            carpet,
            0,
            kit.floor + 1 - carpet.height / kit.dpr,
            carpet.width / kit.dpr,
            carpet.height / kit.dpr
          );
        drawCat(g, dt, t);

        for (let i = lanterns.length - 1; i >= 0; i--) {
          const l = lanterns[i];
          l.age += dt;
          l.x += (wind(l.x, l.y, t)[0] * 0.3 + Math.sin(l.age * 0.9 + l.seed) * 9) * dt;
          l.y -= (22 + Math.min(22, l.age * 6)) * dt;
          l.alpha = Math.min(1, l.age * 1.5, Math.max(0, (l.y + 10) / 80));
          if (l.y < -10 || l.age > 24) lanterns.splice(i, 1);
          else drawLantern(g, l, t);
        }

        // ----- Petals -----
        let steady = petals.filter(p => p.brief === undefined).length;
        for (; steady < settings.petals; steady++) petals.push(petal());
        for (let i = petals.length - 1; i >= 0; i--) {
          const p = petals[i],
            [vx, vy] = wind(p.x, p.y, t),
            near = p.size / 12;
          p.vx += (vx * near - p.vx) * Math.min(1, dt * 1.9);
          p.vy += (vy + (26 + 14 * Math.sin(p.flip)) * near - p.vy) * Math.min(1, dt * 1.9);
          p.born = Math.min(1, p.born + dt * 1.8);
          p.x += p.vx * dt;
          p.y += p.vy * dt;
          p.a += p.turn * dt * (1 + Math.abs(p.vx) / 150);
          p.flip += p.spin * dt * (1 + Math.abs(p.vx) / 220);
          const lasting = p.brief === undefined;
          if (!lasting) p.brief -= dt;
          else if (steady > settings.petals) {
            steady -= 1;
            petals.splice(i, 1);
            continue;
          }
          const out = p.x > kit.w + 40 || p.x < -760 || p.y > kit.floor;
          if (!lasting && (p.brief < 0 || out)) {
            petals.splice(i, 1);
            continue;
          }
          if (out)
            Object.assign(
              p,
              Math.random() < 0.75 * bloom
                ? fallen()
                : petal(Math.random() < 0.6 ? { y: -20 } : { x: -20 })
            );
          drawPetal(
            g,
            p.x,
            p.y,
            p.size,
            p.a,
            p.flip,
            Math.min(p.born, p.brief ?? 1, (kit.floor - p.y) / 24) * (p.size > 18 ? 0.8 : 0.95)
          );
        }
        g.globalAlpha = kit.dim;
        drawCoins(g, dt);
        drawStrokes(g, dt);
        drawCrane(g, dt, t);
      },
      actions: {
        fireworks() {
          for (let i = 0; i < 9; i++) kit.after(i * 330, () => shoot());
        },
        luck() {
          luck = 4.5;
          rain(24);
        },
        hanami,
        season,
      },
    };
  });
}
