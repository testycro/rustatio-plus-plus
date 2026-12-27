/**
 * Effects of the Crazy Fire theme. Lava flows behind the interface, a hearth burns at the bottom of
 * the window, and the pointer is a torch. The styles are in fire.css. Loaded by themeStore only
 * while the theme is selected.
 */
import { between, clamp, startElement } from './crazyElement.js';
import { hsl } from './crazyKit.js';

const LAVA = `
uniform float flow, crust;
vec3 ember(float h) {
  vec3 c = c1 * vec3(.55, .4, .4) * smoothstep(.0, .35, h);
  c = mix(c, c1 * 1.25, smoothstep(.25, .6, h));
  c = mix(c, c2 * 1.25, smoothstep(.55, .85, h));
  return mix(c, vec3(1., .97, .85), smoothstep(.85, 1.15, h));
}
vec3 picture(vec2 s, vec2 p, float shock, float near) {
  float time = t * .05 * flow;
  vec2 q = p * 2.3 + vec2(time * .5, view * 5. - time);
  vec2 bend = vec2(fbm(q + time), fbm(q + 5.2 - time * .7));
  float plate = fbm(q * 1.5 + bend * 1.7);
  float vein = 1. - abs(plate * 2. - 1.);
  vein = pow(vein, mix(4., 26., crust));
  float detail = fbm(p * 17. + bend * 3.);
  float heat = vein * (.75 + .5 * detail) * (.45 + light * .75);
  heat += near * (.2 + vein * .6) + shock * (.3 + vein) + awake * vein * .25;
  heat += smoothstep(.55, 1.1, p.y) * .22 * (.5 + detail) + view * vein * .25;
  vec3 rock = c1 * .055 * (.4 + detail) + vec3(.012, .008, .01);
  return rock + ember(heat);
}`;

const CELL = 5; // Size of a point of the hearth, in pixels
const PARTS = 460;

/** @param {object} settings see crazySettings/fire.js, read at every frame */
export function startFireEffects(settings) {
  return startElement(settings, kit => {
    // ----- Colors of the flames, from the smoke to the white heart -----
    let painted = '',
      ramp = new Uint8ClampedArray(37 * 4),
      glows = [];
    const paintColors = () => {
      const key = `${settings.hue}/${settings.hue2}`;
      if (key === painted) return;
      painted = key;
      const color = k => {
        const a = hsl(settings.hue - 8 * (1 - k), 0.95, 0.12 + k * 0.6),
          b = hsl(settings.hue2, 1, 0.3 + k * 0.42),
          mix = clamp(k * 1.7 - 0.6);
        const white = clamp((k - 0.86) * 5);
        return a.map((v, i) => 255 * (1 - white) * (v * (1 - mix) + b[i] * mix) + 255 * white);
      };
      for (let i = 0; i < 37; i++)
        ramp.set([...color(i / 36), 255 * clamp((i / 36) * 1.7 - 0.12) ** 1.1], i * 4);
      glows = [0.2, 0.42, 0.62, 0.8, 0.95].map(k => {
        const canvas = document.createElement('canvas');
        canvas.width = canvas.height = 48;
        const g = canvas.getContext('2d'),
          fill = g.createRadialGradient(24, 24, 0, 24, 24, 24),
          rgb = color(k).map(Math.round).join();
        fill.addColorStop(0, `rgba(${rgb},0.75)`);
        fill.addColorStop(0.45, `rgba(${rgb},0.32)`);
        fill.addColorStop(1, `rgba(${rgb},0)`);
        g.fillStyle = fill;
        g.fillRect(0, 0, 48, 48);
        return canvas;
      });
    };
    const glow = life => glows[Math.min(4, Math.max(0, Math.floor(life * 5)))];
    const blaze = (l, a = 1) => `hsl(${settings.hue2} 100% ${l}% / ${a})`;

    // ----- Flames, sparks and scorch marks -----
    const parts = [],
      sparks = [],
      scorches = [],
      sweeps = [];
    const flame = (x, y, r, extra = {}) => {
      if (parts.length < PARTS)
        parts.push({
          x,
          y,
          r,
          vx: between(-14, 14),
          vy: between(-95, -35),
          life: 1,
          decay: between(1.5, 2.8),
          ...extra,
        });
    };
    const spark = (x, y, vx, vy, extra = {}) => {
      if (sparks.length < 300)
        sparks.push({
          x,
          y,
          vx,
          vy,
          life: 1,
          decay: between(0.5, 1.2),
          fall: 520,
          r: between(0.7, 1.8),
          ...extra,
        });
    };
    const blast = (x, y, power = 1) => {
      power *= settings.click;
      if (!power) return;
      kit.wave(x, y, power);
      scorches.push({ x, y, age: 0, size: 46 * Math.sqrt(power), seed: Math.random() * 99 });
      if (scorches.length > 8) scorches.shift();
      for (let i = 0; i < 26 * power; i++) {
        const a = Math.random() * 6.283,
          v = between(30, 230) * Math.sqrt(power);
        flame(x, y, between(12, 30), { vx: Math.cos(a) * v, vy: Math.sin(a) * v - 50 });
      }
      for (let i = 0; i < 26 * power; i++) {
        const a = Math.random() * 6.283,
          v = between(120, 520) * Math.sqrt(power);
        spark(x, y, Math.cos(a) * v, Math.sin(a) * v - 90);
      }
    };

    // ----- The hearth: each point takes the heat of the one below, and loses some -----
    let cols = 1,
      rows = 1,
      heat = new Uint8Array(1),
      image = null,
      tick = 0;
    const hearth = document.createElement('canvas'),
      hg = hearth.getContext('2d');
    const light = () => {
      const r = Math.max(4, Math.ceil(settings.flames / CELL) + 3);
      const c = Math.ceil(kit.w / CELL);
      if (r === rows && c === cols) return;
      rows = r;
      cols = c;
      heat = new Uint8Array(rows * cols);
      hearth.width = cols;
      hearth.height = rows;
      image = hg.createImageData(cols, rows);
    };
    const burn = (g, dt, t) => {
      if (settings.flames < 6) return;
      light();
      tick += dt;
      while (tick > 0.028) {
        tick -= 0.028;
        const cooling = 36 / rows;
        for (let x = 0; x < cols; x++) {
          const gust = 0.72 + 0.28 * Math.sin(x * 0.11 + t * 1.3) * Math.sin(x * 0.037 - t * 0.7);
          heat[(rows - 1) * cols + x] = 36 * clamp(gust + kit.rate * 0.3);
          const near = kit.pointer ? Math.abs(x * CELL - kit.pointer.x) : 999;
          const wind = near < 90 ? Math.sign(x * CELL - kit.pointer.x) * 2 : 0;
          for (let y = 1; y < rows; y++) {
            const from = y * cols + x,
              roll = Math.random();
            const to = clamp(x + ((roll * 3) | 0) - 1 + wind, 0, cols - 1);
            heat[(y - 1) * cols + to] = Math.max(0, heat[from] - roll * cooling * 1.9);
          }
        }
      }
      for (let i = 0; i < heat.length; i++) {
        const c = heat[i] * 4;
        image.data[i * 4] = ramp[c];
        image.data[i * 4 + 1] = ramp[c + 1];
        image.data[i * 4 + 2] = ramp[c + 2];
        image.data[i * 4 + 3] = ramp[c + 3];
      }
      hg.putImageData(image, 0, 0);
      g.globalAlpha = 0.9 * kit.dim;
      g.drawImage(hearth, 0, kit.floor - rows * CELL + 2, cols * CELL, rows * CELL);
      g.globalAlpha = 1;
    };

    // ----- The marshmallow -----
    const sweet = { x: 0, cooked: 0, fire: 0, gone: 0 };
    const drawSweet = (g, dt, t) => {
      const size = settings.sweet;
      if (!size) return;
      const x = kit.w * 0.72 + Math.sin(t * 0.5) * 26,
        y = kit.floor - Math.max(26, settings.flames * 0.75) + Math.sin(t * 1.1) * 4;
      sweet.x = x;
      sweet.y = y;
      if (sweet.gone > 0) {
        sweet.gone -= dt;
        if (sweet.gone <= 0) Object.assign(sweet, { cooked: 0, fire: 0 });
      } else sweet.cooked += dt / (sweet.fire ? 2.4 : 45);
      if (sweet.cooked > 0.92 && !sweet.fire) sweet.fire = 1;
      if (sweet.fire && !sweet.gone) {
        for (let i = 0; i < 2; i++)
          flame(x + between(-10, 10) * size, y + between(-8, 6) * size, between(9, 17) * size);
        if (sweet.cooked > 1.6) {
          sweet.gone = 2.5;
          blast(x, y, 0.8);
        }
      }
      g.save();
      g.globalAlpha = kit.dim;
      g.strokeStyle = '#7a5232';
      g.lineWidth = 3 * Math.sqrt(size);
      g.beginPath();
      g.moveTo(x, y);
      g.quadraticCurveTo(x + 90, y + 4, kit.w + 10, y - 70);
      g.stroke();
      if (sweet.gone <= 0) {
        g.translate(x, y);
        g.rotate(-0.12 + Math.sin(t * 0.9) * 0.14);
        g.scale(size, size);
        const c = clamp(sweet.cooked);
        g.fillStyle = `hsl(${34 - c * 12} ${20 + c * 55}% ${95 - c * 80}%)`;
        g.beginPath();
        g.roundRect(-11, -9, 22, 18, 6);
        g.fill();
        g.fillStyle = `hsl(28 70% 40% / ${0.55 * c})`;
        g.beginPath();
        g.roundRect(-11, 2, 22, 7, 5);
        g.fill();
        // It feels warmer and warmer
        g.fillStyle = c > 0.8 ? '#fff' : '#3a2118';
        const blink = Math.sin(t * 1.3) > 0.985 ? 0.2 : 1;
        for (const side of [-1, 1]) {
          g.beginPath();
          g.ellipse(side * 4, -2, 1.4 + c * 0.7, (1.6 + c * 0.9) * blink, 0, 0, 6.283);
          g.fill();
        }
        g.strokeStyle = g.fillStyle;
        g.lineWidth = 1.2;
        g.beginPath();
        if (sweet.fire) g.ellipse(0, 4, 2.4, 2.8, 0, 0, 6.283);
        else g.arc(0, 1.2 + c * 4, 2.6, c > 0.55 ? 3.4 : 0.3, c > 0.55 ? 6 : 2.84);
        g.stroke();
      }
      g.restore();
    };

    // ----- The whole interface goes up in flames, then comes back from its ashes -----
    let fire = null;
    const ignite = () => {
      if (!fire) fire = { age: 0 };
    };
    const spread = dt => {
      if (!fire) return;
      fire.age += dt;
      const a = fire.age,
        back = a > 2.5;
      const k = back ? 1 - (a - 2.5) / 1.4 : (a / 1.8) ** 1.5;
      const line = kit.h * (1 - clamp(k) * 1.12);
      if (a > 3.9) {
        fire = null;
        kit.app.style.maskImage = '';
        return;
      }
      const mask = `linear-gradient(#000 ${line - 26}px, #0009 ${line - 8}px, transparent ${line}px)`;
      kit.app.style.maskImage = mask;
      if (k > 0 && k < 1)
        for (let i = 0; i < 12; i++) {
          const x = Math.random() * kit.w;
          flame(x, line + between(-6, 10), between(16, 44), { vy: between(-150, -40) });
          if (i < 4)
            spark(x, line, between(-60, 60), between(-260, -60), {
              fall: -30,
              decay: between(0.3, 0.7),
            });
        }
    };

    let walked = null;
    return {
      fragment: LAVA,
      scale: 0.5,
      uniforms: () => ({ flow: settings.flow, crust: settings.crust }),
      onPress(x, y, target) {
        if (settings.sweet && Math.hypot(x - sweet.x, y - sweet.y) < 26 * settings.sweet)
          sweet.fire = 1;
        blast(x, y, target.closest?.('button') ? 1 : 0.7);
      },
      onMove(x, y) {
        const from = walked ?? { x, y };
        walked = { x, y };
        const far = Math.min(6, Math.hypot(x - from.x, y - from.y) / 9) * settings.torch;
        for (let i = 0; i < far; i++) {
          const k = i / far;
          flame(from.x + (x - from.x) * k, from.y + (y - from.y) * k + 8, between(7, 15));
        }
      },
      onType(box) {
        for (let i = 0; i < 9 * settings.click; i++)
          spark(
            box.left + Math.random() * box.width,
            box.top + box.height / 2,
            between(-120, 120),
            between(-240, -40)
          );
      },
      onWhole(box) {
        const x = box.x + box.width / 2,
          y = box.y + box.height / 2;
        blast(x, y, 1.3);
        for (let i = 0; i < 26; i++)
          kit.after(i * 30, () => {
            flame(x + between(-8, 8), y, between(16, 34), { vy: between(-520, -300), decay: 1.4 });
            spark(x, y, between(-110, 110), between(-700, -380));
          });
      },
      onUpload(box, rate) {
        if (Math.random() < settings.traffic * clamp(0.06 + rate / 4000, 0, 0.45))
          spark(
            box.x + Math.random() * box.width,
            box.y + box.height / 2,
            between(-20, 20),
            between(-90, -40),
            { fall: -45, decay: between(0.25, 0.55), r: between(1, 2.4), sway: 1 }
          );
      },
      onView: () => settings.click && sweeps.push({ x: 0 }),
      onLogo: ignite,
      button(g, w, h, t, age) {
        g.fillStyle = `hsl(${settings.hue - 6} 90% 7%)`;
        g.fillRect(0, 0, w, h);
        g.globalCompositeOperation = 'lighter';
        const up = Math.min(1, age * 3.5) * settings.fill,
          n = Math.round(6 + w / 6);
        for (let i = 0; i < n; i++) {
          const seed = i * 0.618,
            k = (t * (0.9 + (i % 4) * 0.22) + seed) % 1;
          const r = (h * 0.62 + 5) * (1.15 - k) * (0.7 + (i % 3) * 0.22);
          const x = ((i + 0.5) / n) * w + Math.sin(t * 4 + i * 2) * 4 * k,
            y = h * 1.12 - k * h * 1.25 * up;
          g.globalAlpha = up * (1 - k * 0.6);
          g.drawImage(glow(1 - k * 0.9), x - r, y - r, r * 2, r * 2);
        }
        g.globalCompositeOperation = 'source-over';
      },
      paint(g, dt, t) {
        paintColors();
        spread(dt);

        // ----- Burn marks: a hole eaten away by its glowing edge -----
        for (let i = scorches.length - 1; i >= 0; i--) {
          const s = scorches[i];
          s.age += dt;
          if (s.age > 1.9) {
            scorches.splice(i, 1);
            continue;
          }
          const grown = 1 - Math.exp(-s.age * 5),
            left = clamp((1.9 - s.age) / 0.9);
          g.beginPath();
          for (let a = 0; a < 6.3; a += 0.22) {
            const r =
              s.size *
              grown *
              (0.72 +
                0.09 * Math.sin(a * 3 + s.seed) +
                0.08 * Math.sin(a * 7 + s.seed * 2) +
                0.06 * Math.sin(a * 13));
            g.lineTo(s.x + Math.cos(a) * r, s.y + Math.sin(a) * r);
          }
          g.closePath();
          g.fillStyle = `rgba(8,3,2,${0.6 * left})`;
          g.fill();
          g.strokeStyle = `hsl(${settings.hue} 100% 52% / ${left})`;
          g.lineWidth = 5 * left + 1;
          g.stroke();
          g.strokeStyle = blaze(80, left);
          g.lineWidth = 1.6;
          g.stroke();
        }

        burn(g, dt, t);
        drawSweet(g, dt, t);

        // ----- Sources of flames -----
        const row = kit.rowBox();
        if (row && settings.row)
          for (let i = 0; i < 5 * settings.row * clamp(row.w / 900, 0.3, 1); i++) {
            const [x, y] = row.at(row.x + Math.random() * row.w, row.y + 2);
            flame(x, y, between(8, 15) * Math.min(1.5, settings.row), {
              vy: between(-48, -18),
              decay: between(2.4, 4),
            });
          }
        if (
          kit.pointer &&
          settings.torch &&
          kit.dim === 1 &&
          Math.random() < dt * 26 * settings.torch
        )
          flame(kit.pointer.x + between(-3, 3), kit.pointer.y + 6, between(6, 12));
        if (Math.random() < dt * 9 * settings.embers && kit.dim === 1)
          spark(Math.random() * kit.w, kit.floor - 8, between(-20, 20), between(-150, -60), {
            fall: -22,
            decay: between(0.14, 0.4),
            r: between(0.7, 2),
            sway: 1,
          });
        for (let i = sweeps.length - 1; i >= 0; i--) {
          sweeps[i].x += dt * kit.w * 1.7;
          for (let j = 0; j < 14; j++)
            flame(sweeps[i].x + between(-30, 10), Math.random() * kit.floor, between(24, 60), {
              vx: between(60, 260),
              decay: between(2, 3.4),
            });
          if (sweeps[i].x > kit.w + 60) sweeps.splice(i, 1);
        }

        g.globalCompositeOperation = 'lighter';
        for (let i = parts.length - 1; i >= 0; i--) {
          const p = parts[i];
          p.life -= p.decay * dt;
          if (p.life <= 0) {
            parts.splice(i, 1);
            continue;
          }
          p.vy -= 60 * dt;
          p.vx *= 1 - 1.6 * dt;
          p.x += (p.vx + Math.sin(t * 9 + p.y * 0.05) * 12) * dt;
          p.y += p.vy * dt;
          const r = p.r * (0.35 + p.life * 0.65);
          g.globalAlpha = Math.min(1, p.life * 1.7) * kit.dim;
          g.drawImage(glow(p.life), p.x - r, p.y - r * 1.25, r * 2, r * 2.5);
        }
        for (let i = sparks.length - 1; i >= 0; i--) {
          const p = sparks[i];
          p.life -= p.decay * dt;
          if (p.life <= 0) {
            sparks.splice(i, 1);
            continue;
          }
          p.vy += p.fall * dt;
          if (p.sway) p.vx += Math.sin(t * 2.4 + p.y * 0.03) * 40 * dt;
          p.x += p.vx * dt;
          p.y += p.vy * dt;
          if (p.fall > 0 && p.y > kit.floor) {
            p.y = kit.floor;
            p.vy *= -0.45;
            p.vx *= 0.7;
          }
          g.globalAlpha = Math.min(1, p.life * 2) * (0.7 + 0.3 * Math.sin(t * 30 + i)) * kit.dim;
          g.strokeStyle = blaze(56 + p.life * 34);
          g.lineWidth = p.r * 1.7;
          g.beginPath();
          g.moveTo(p.x, p.y);
          g.lineTo(p.x - p.vx * 0.022 - 0.1, p.y - p.vy * 0.022);
          g.stroke();
        }
        g.globalAlpha = 1;
        g.globalCompositeOperation = 'source-over';
      },
      stop: () => (kit.app.style.maskImage = ''),
      actions: {
        ignite,
        volcano() {
          for (let i = 0; i < 46; i++)
            kit.after(i * 45, () => {
              const x = kit.w * 0.42 + between(-30, 30);
              flame(x, kit.floor, between(26, 60), { vy: between(-760, -380), decay: 1.1 });
              for (let j = 0; j < 4; j++)
                spark(x, kit.floor, between(-330, 330), between(-1050, -500), {
                  r: between(1.4, 3.4),
                  decay: between(0.3, 0.6),
                });
            });
          kit.wave(kit.w * 0.42, kit.floor, 2.4);
        },
        toast: () => (sweet.fire = 1),
      },
    };
  });
}
