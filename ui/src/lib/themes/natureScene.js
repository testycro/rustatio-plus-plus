/**
 * The landscape of the Crazy Nature theme: waterfalls in a sunlit forest and their turquoise lagoon,
 * under a great maple. Leaves turn one by one when autumn comes, the moon rises when night falls.
 * Painted once, then lit at every frame, see crazyScene.js.
 *
 * Leaves: green is their tint, blue when each of them turns (0 is wood).
 */
import { gardener, maple } from './crazyPlants.js';
import { blank, seeded } from './crazyScene.js';

/** Where the lagoon begins, in window heights. */
const SHORE = 0.74;
/** Waterfalls: from the middle in window heights, where they start and end, width, slant, seed. */
const FALLS = [
  [-0.6, 0.33, 0.74, 0.024, 0.01, 1],
  [-0.53, 0.34, 0.74, 0.015, -0.01, 2],
  [-0.2, 0.37, 0.745, 0.015, 0.01, 3],
  [-0.12, 0.36, 0.745, 0.03, 0, 4],
  [-0.045, 0.355, 0.745, 0.046, 0.01, 5],
  [0.05, 0.365, 0.745, 0.032, -0.02, 6],
  [0.13, 0.375, 0.74, 0.014, 0.02, 7],
  [0.45, 0.335, 0.735, 0.026, 0.03, 8],
  [0.54, 0.33, 0.735, 0.02, -0.045, 9],
];
const number = v => v.toFixed(4);

const CLIFF = `
float wall(vec2 p, float fine) {
  // Pillars and folds, crossed by a few ledges
  vec2 q = p + (vec2(noise(p * 5.), noise(p * 5. + 9.)) - .5) * .07;
  float v = noise(vec2(q.x * 7., q.y * 2.2)) * .5 + noise(vec2(q.x * 17., q.y * 5.) + 4.) * .26;
  v += abs(noise(vec2(q.x * 27., q.y * 9.) + 8.) - .5) * .26 + fine * (noise(q * vec2(74., 52.)) * .07 + noise(q * 150.) * .03);

  v += .16 * noise(vec2(q.x * 3.4, q.y * 11.) + 3.);
  // Hollow under the falls
  float cave = smoothstep(.34, .05, abs(p.x + .03)) * smoothstep(.4, .52, p.y) + .6 * smoothstep(.16, .03, abs(p.x + .5)) * smoothstep(.4, .55, p.y);
  return v - cave * .75;
}
void main() {
  vec2 p = vec2((gl_FragCoord.x - .5 * res.x) / res.y, .8 - gl_FragCoord.y / res.y);
  float top = .385 - .07 * smoothstep(.3, .8, abs(p.x)) + (noise(vec2(p.x * 6., 2.)) - .5) * .05 + (noise(vec2(p.x * 24., 5.)) - .5) * .02;
  if (p.y < top) { gl_FragColor = vec4(0., 0., 1., 0.); return; }
  float e = .0016, z = wall(p, 1.);
  vec3 n = normalize(vec3(wall(p - vec2(e, 0.), 1.) - wall(p + vec2(e, 0.), 1.), wall(p + vec2(0., e), 1.) - wall(p - vec2(0., e), 1.), .034));
  float lit = max(0., dot(n, normalize(vec3(.1, .72, .55))));
  // Hollows are darker
  float open = 0.;
  for (int i = 0; i < 8; i++) {
    float a = float(i) * .785;
    open += clamp(.5 + (z - wall(p + vec2(cos(a), sin(a)) * .022, 0.)) * 1.7, 0., 1.) / 8.;
  }
  float moss = smoothstep(.42, .62, noise(p * 9.) * .5 + noise(p * 27.) * .25 + n.y * .3 + .2 * smoothstep(.55, .36, p.y));
  float cave = smoothstep(.3, .08, abs(p.x + .03)) * smoothstep(.42, .56, p.y);
  gl_FragColor = vec4(lit * open * open * 2.6, moss, .4, cave);
}`;

export const CLEARING = `
uniform float mist, rays, moon, drift, breeze, season, night, falls, dye, gust, gustAt;
const float SHORE = ${number(SHORE)};
vec3 key, fill, haze, above, below;
vec2 star;
vec3 when(vec3 summer, vec3 autumn, vec3 dark) { return mix(mix(summer, autumn, season), dark, night); }
vec3 dyed(vec3 c) {
  // Turns the hue around the greys
  vec3 k = vec3(.57735); float s = sin(dye), o = cos(dye);
  return max(vec3(0.), c * o + cross(k, c) * s + k * dot(k, c) * (1. - o));
}
vec3 leafy(float light, float tint, float late) {
  vec3 green = mix(mix(vec3(.012, .07, .03), vec3(.15, .40, .05), smoothstep(.04, .5, light)), vec3(.76, .93, .30), smoothstep(.42, 1., light));
  green *= mix(vec3(1.), vec3(.55, .84, 1.15), tint * .7);
  vec3 gold = mix(vec3(.15, .028, .012), mix(vec3(.92, .36, .03), vec3(.76, .10, .025), tint), smoothstep(.04, .5, light));
  gold = mix(gold, mix(vec3(1., .82, .26), vec3(1., .50, .13), tint), smoothstep(.42, 1., light));
  float turned = smoothstep(late - .2, late + .2, season * 1.44 - .2);
  // Yellow for a while, between both
  return dyed(mix(green, gold, turned) + vec3(.34, .24, 0.) * turned * (1. - turned) * light * 3.);
}
float wind(float x, float late) {
  float d = (x - gustAt + late * .3) * 2.6;
  return breeze * ((cloudy(vec2(x * .5 - t * .1 - late, 3.)) - .5) * 2.4 + .5 * sin(t * .75 - x * 2. - late * 4.)) + gust * exp(-d * d) * 3.5;
}
// A waterfall: what it covers, and how white it is
vec2 pour(vec2 q, float x, float top, float foot, float wide, float slant, float seed) {
  float fall = clamp((q.y - top) / (foot - top), 0., 1.);
  float d = (q.x - x - slant * fall - (soft(vec2(q.y * 9., seed)) - .5) * .016) / (wide * (.55 + .75 * fall) * (.55 + .45 * min(falls, 1.6)));
  if (abs(d) > 1. || q.y < top - .012 || q.y > foot + .008) return vec2(0.);
  // Water gathers speed: it stretches on the way down
  float run = sqrt(fall + .03) * 6.5 - t * 1.35;
  float thin = soft(vec2(d * 5. + seed * 9., run * 1.3)), fine = soft(vec2(d * 15. + seed * 5., run * 3.7)), drops = soft(vec2(d * 34. + seed, run * 9.));
  float body = thin * .46 + fine * .34 + drops * .2, much = min(falls, 1.7);
  // Dense in the middle, in threads on its edges and lower down
  float dense = 1. - d * d * .9 - fall * .16;
  float cover = clamp((body - .5 + (dense - .55) * .75 + (much - 1.) * .3) * 2.1 + .32, 0., 1.);
  cover *= smoothstep(1., .55, abs(d)) * smoothstep(top - .012, top + .02, q.y) * (1. - .45 * smoothstep(.75, 1., fall));
  return vec2(cover, .32 + body * .95);
}
vec3 landscape(vec2 q, float wide) {
  vec2 m = q - star;
  float far = length(m), up = clamp(1. - q.y / .5, 0., 1.);
  float middle = q.x - wide * .5;
  vec3 c = mix(below, above, up);
  if (night > .01) {
    vec2 g = q * 40., cell = floor(g), o = hash2(cell), f = fract(g) - .15 - .7 * o;
    c += exp(-dot(f, f) * 190.) * step(.82, hash(cell + 3.3)) * (.15 + pow(hash(cell + 9.1), 4.)) * night * (.75 + .25 * sin(t * (.6 + o.y * 1.6) + o.x * 60.));
    float r = .05 * moon;
    vec3 face = vec3(1.02, .99, .9) * (1.1 - .4 * smoothstep(.42, .64, cloudy(m / max(r, .001) * 1.5 + 13.)));
    c = mix(c, face, smoothstep(r + .0015, r - .0015, far) * night * step(.01, moon));
  }
  float blaze = mix(1., .3 * min(1., moon), night);
  c += key * (exp(-far * 3.4) * .5 + exp(-far * 11.) * .5) * blaze;

  // The forest above the cliff, against the light
  float stir = wind(q.x, .3) * .0035;
  vec4 v = painted(layer0, q + vec2(stir * smoothstep(.45, .1, q.y), 0.), vec2(0., .56), drift * .008);
  float through = exp(-far * 2.5) * blaze;
  if (v.a > .003) {
    float leaf = smoothstep(.05, .16, v.b);
    vec3 tone = mix(vec3(.05, .04, .035) + v.r * vec3(.34, .28, .2), leafy(v.r * .8 + through * .55, v.g, v.b), leaf);
    tone *= key * (.25 + .85 * v.r + through * 1.3) + fill * .8;
    tone = mix(tone, haze, clamp(.05 + .26 * mist + through * .5, 0., .85));
    c = mix(c, tone, v.a);
  }

  // The cliff
  if (q.y < .8) {
    float cover; vec4 rock = carved(vec2((q.x / wide - .5 + drift * .004) * .99 + .5, 1. - q.y / .8), cover);
    float shine = rock.r * (1. - rock.a * .62);
    vec3 stone = mix(vec3(.045, .036, .035), mix(vec3(.60, .47, .32), vec3(.48, .47, .44), soft(vec2(q.x * 5., q.y * 3.))), shine);
    vec3 green = leafy(shine * .85, .5, .75);
    stone = mix(stone, green, rock.g * (1. - rock.a * .8) * .85);
    vec3 tone = stone * (key * (.05 + 1.5 * shine) + fill * (.3 + .4 * shine));
    tone = mix(tone, haze, (.07 + .12 * mist) * (1. - rock.a * .6) + through * .22);
    c = mix(c, tone, cover);
  }
  // The falls, brighter where the sun reaches them
  vec2 water = vec2(0.);
  if (falls > .01 && q.y > .3) {
    vec2 at = vec2(middle + drift * .006, q.y), one;
${FALLS.map(fall => `    one = pour(at, ${fall.map(number).join(', ')}); water = one.x > water.x ? one : water;`).join('\n')}
    vec3 foam = mix(vec3(.66, .80, .82), vec3(1.), smoothstep(.5, .95, water.y)) * (key * (.5 + .55 * water.y + through * .5) + fill * .55);
    c = mix(c, foam, water.x * .9);
  }

  // What grows on the cliff and along the water
  stir = wind(q.x, .1) * .0045 + (cloudy(q * 8. + t * .12) - .5) * .004 * breeze;
  v = painted(layer1, q + vec2(stir * smoothstep(SHORE + .01, SHORE - .06, q.y), 0.), vec2(.2, .8), drift * .016);
  if (v.a > .003) {
    float leaf = smoothstep(.05, .16, v.b);
    vec3 tone = mix(vec3(.05, .04, .04) + v.r * vec3(.5, .42, .32), leafy(v.r + through * .2, v.g, v.b), leaf);
    tone *= key * (.12 + 1.05 * v.r + through * .5) + fill * (.5 + .3 * v.r);
    c = mix(c, mix(tone, haze, .05 + .1 * mist + through * .15), v.a);
  }

  // Spray at the foot of the falls, mist among the trees
  float spray = 0.;
${FALLS.filter(([, , , wide]) => wide > 0.012)
  .map(
    ([x, , foot, wide]) =>
      `  { vec2 d = (vec2(middle, q.y) - vec2(${number(x)}, ${number(foot - 0.012)})) / vec2(${number(wide * 2.4 + 0.02)}, .05); spray += exp(-dot(d, d)); }`
  )
  .join('\n')}
  float puff = cloudy(vec2(q.x * 3.4 + t * .015, q.y * 6. + t * .07));
  c = mix(c, haze * .5 + key * .5, clamp(spray * (.25 + puff * .75) * (.35 + .5 * mist) * min(1., falls * 1.4), 0., .82));
  float d = (q.y - .4) / .13;
  c = mix(c, haze, clamp(cloudy(vec2(q.x * 1.6 - t * .012, q.y * 5.)) * 2. - .75, 0., 1.) * exp(-d * d) * mist * .5);

  // Rays through the leaves
  float turn = atan(m.x, m.y + .16);
  float beam = soft(vec2(turn * 6. + t * .03, 1.)) * .55 + soft(vec2(turn * 15. - t * .04, 5.)) * .45;
  c += key * smoothstep(.34, .8, beam) * exp(-far * 1.7) * smoothstep(-.02, .22, m.y) * rays * mix(1.5, .28 * min(1., moon), night);
  return c;
}
vec3 picture(vec2 s, vec2 p, float shock, float near) {
  float wide = res.x / res.y;
  key = when(vec3(1., .97, .80), vec3(1., .86, .62), vec3(.46, .58, .74));
  fill = when(vec3(.25, .40, .34), vec3(.36, .34, .42), vec3(.09, .155, .235));
  haze = when(vec3(.70, .86, .62), vec3(.94, .76, .52), vec3(.15, .27, .33));
  above = when(vec3(.46, .74, .80), vec3(.20, .46, .84), vec3(.02, .055, .13));
  below = when(vec3(.86, .96, .82), vec3(.72, .84, .96), vec3(.08, .19, .29));
  star = vec2(wide * .5 - .13 - drift * .008, .13);

  float depth = p.y - SHORE;
  vec3 c;
  if (depth < 0.) c = landscape(p, wide);
  else {
    float lie = 1. / (depth + .035);
    vec2 w = vec2(p.x * lie * .9, lie * 2.4);
    float a = cloudy(w * vec2(1.1, 3.2) + vec2(t * .04, t * .2)) - .5, b = soft(w * vec2(4., 11.) - vec2(t * .1, t * .5)) - .5;
    // Rings spread from the falls
    vec2 ring = vec2(p.x - wide * .5 + .05, depth * 3.4);
    float round = length(ring), rings = sin(round * 95. - t * 5.) * exp(-round * 5.) * min(1.5, falls);
    float wave = (a + b * .5) * (.3 + breeze * .22) + rings * .16;
    vec2 q = vec2(p.x + wave * (.012 + depth * .17) + shock * .01, SHORE - depth * 1.25 - abs(wave) * depth * .5 - .004);
    vec3 mirror = landscape(q, wide);
    // Clear water: the light dances on the bottom
    vec2 bed = vec2(p.x * lie, lie * 1.6) * .8 + shock * .12;
    float net = abs(cloudy(bed * 1.7 + vec2(t * .035, t * .02)) - cloudy(bed * 1.7 + vec2(5. - t * .03, 3. + t * .028)));
    net = pow(max(0., 1. - net * 7.), 3.);
    float stones = cloudy(bed * vec2(1.1, 1.5) + 7.);
    vec3 deep = when(vec3(.0, .30, .27), vec3(.02, .19, .42), vec3(.005, .07, .11));
    vec3 shallow = when(vec3(.10, .84, .70), vec3(.18, .56, .90), vec3(.03, .24, .30));
    vec3 body = mix(deep, shallow, smoothstep(.25, .72, stones) * .75 + .12) * (key * .8 + fill * .7);
    body += shallow * key * net * (.45 + .5 * stones);
    float glance = mix(.66, .2, smoothstep(0., .22, depth));
    c = mix(body, mirror, glance);
    float path = exp(-pow((p.x - star.x) / (.04 + depth * .6), 2.));
    c += key * path * smoothstep(.2, .46, a + b * .7 + rings * .1) * mix(.35, .5 * min(1., moon), night);
    c += (key * .6 + .2) * abs(shock) * .09;
    c = mix(c, haze * .5 + key * .5, exp(-depth * 42.) * (.12 + .3 * mist * exp(-abs(p.x - wide * .5 + .04) * 5.) * min(1., falls)));
    // Dead leaves adrift
    vec2 g = vec2(p.x * lie * 6. + t * .03, lie * 5.) + (vec2(cloudy(w * .7), cloudy(w * .7 + 4.)) - .5) * 5. + shock * .6;
    vec2 cell = floor(g), o = hash2(cell), f = fract(g) - .3 - .4 * o;
    float raft = smoothstep(.36, .24, length(f * vec2(1., 1.3)) + .14 * sin(atan(f.y, f.x) * 5. + o.x * 6.)) * step(1. - smoothstep(.4, .66, cloudy(vec2(w.x * .55 + t * .006, w.y * .42))) * (.12 + .8 * season), hash(cell + 7.7));
    c = mix(c, leafy(.35 + .5 * o.y, o.x, .3 + .3 * o.y) * (key * .8 + fill * .5), raft * smoothstep(.02, .07, depth) * .92);
  }

  // The great maple, close to the eye: the farther from the trunk, the more it bends
  float side = min(p.x, wide - p.x), free = smoothstep(.02, .62, side) * smoothstep(1., .5, p.y);
  float bend = wind(p.x, p.y * .8) * .012 * free;
  vec2 at = p - vec2(bend, abs(bend) * .4);
  vec4 wood = painted(layer2, at, vec2(0., 1.), drift * .05);
  vec2 quiver = (vec2(cloudy(p * 10. + t * .26), cloudy(p * 10. + 9. - t * .23)) - .5) * .011 * min(2.5, breeze + gust);
  vec4 leaves = painted(layer3, at - quiver, vec2(0., 1.), drift * .05);
  float behind = exp(-length(p - star) * 2.1) * mix(1., .35, night);
  vec3 light = key * (.3 + .95 * wood.r + behind * .3) + fill * (.75 + .4 * wood.r);
  vec3 bark = mix(vec3(.075, .055, .045), vec3(.72, .58, .45), wood.r);
  vec3 ground = mix(bark, leafy(.12 + wood.r * .95, .4, .7), wood.g);
  ground = mix(ground, mix(vec3(.25, .05, .12), vec3(1., .72, .84), wood.r), wood.b);
  c = mix(c, ground * light, wood.a);
  // Sunlight goes through the leaves
  float shine = clamp(wind(p.x, p.y * .8 + .1), 0., 3.) * .06 * cloudy(p * 20. - t * .3);
  float bright = clamp(leaves.r * (.86 + behind * .75) + shine + behind * .1, 0., 1.);
  light = key * (.2 + .9 * bright + behind * .75) + fill * (.55 + .3 * bright);
  c = mix(c, leafy(bright, leaves.g, max(.2, leaves.b)) * light, leaves.a);

  c += (c2 * .5 + fill * .4) * near * (.04 + .06 * awake);
  vec2 off = vec2(p.x / wide, p.y) - .5;
  c *= 1. - dot(off, off) * .5;
  c *= .12 + light_() * .98 + awake * .05;
  c = mix(c, c * c * (3. - 2. * min(c, 1.)), .25);
  c = c / (1. + max(vec3(0.), c - .72) * .75);
  return dither(c);
}`
  // `light` is a setting, hidden in picture() by the light of the leaves
  .replace('vec3 key, fill', 'float light_() { return light; }\nvec3 key, fill');

const KINDS = 4,
  LIGHTS = 4,
  TURNS = 5;

/** Fills the green and blue channels of a picture painted in red. */
function mark(canvas, green, blue) {
  const g = canvas.getContext('2d');
  const dots = g.getImageData(0, 0, canvas.width, canvas.height);
  for (let i = 0; i < dots.data.length; i += 4) {
    dots.data[i + 1] = green;
    dots.data[i + 2] = blue;
  }
  g.putImageData(dots, 0, 0);
  return canvas;
}
const red = light => `rgb(${Math.max(0, Math.min(255, light)) | 0},0,0)`;

/** Maple leaves: every light, tint and time to turn. */
function mapleLeaves() {
  const all = [];
  for (let light = 0; light < LIGHTS; light++) {
    const [model, m] = blank(56, 56);
    const base = 30 + light * 56;
    m.translate(3, 28);
    const fill = m.createLinearGradient(6, 20, 34, -20);
    fill.addColorStop(0, red(base * 0.62));
    fill.addColorStop(1, red(base * 1.28));
    m.fillStyle = fill;
    maple(m, 50);
    m.fill();
    m.strokeStyle = red(base * 1.6);
    m.lineWidth = 0.9;
    m.beginPath();
    for (const [x, y] of [
      [47, 0],
      [21, 25],
      [21, -25],
      [6, 15],
      [6, -15],
    ]) {
      m.moveTo(0, 0);
      m.lineTo(x, y);
    }
    m.stroke();
    all.push(
      Array.from({ length: KINDS * TURNS }, (_, i) => {
        const [leaf, g] = blank(56, 56);
        g.drawImage(model, 0, 0);
        return mark(
          leaf,
          ((i % KINDS) / (KINDS - 1)) * 255,
          60 + (((i / KINDS) | 0) / (TURNS - 1)) * 190
        );
      })
    );
  }
  return all;
}

/** Tufts of small leaves for what is far: stamped by hundreds. */
function clumps(seed) {
  const random = seeded(seed);
  return Array.from({ length: 14 }, () => {
    const [canvas, g] = blank(150, 120);
    for (let i = 0; i < 190; i++) {
      const a = random() * 6.2832,
        d = random() ** 0.62;
      const x = Math.cos(a) * d,
        y = Math.sin(a) * d;
      g.fillStyle = red(96 - y * 88 + x * 26 + random.between(-54, 58));
      g.beginPath();
      g.ellipse(
        75 + x * 66,
        60 + y * 50,
        random.between(2, 6),
        random.between(1.4, 3.4),
        random() * 3.2,
        0,
        6.2832
      );
      g.fill();
    }
    return mark(canvas, random() * 255, random.between(70, 250));
  });
}

/** The top of the cliff, as in the relief. */
const edge = x => {
  const k = Math.min(1, Math.max(0, (Math.abs(x) - 0.3) / 0.5));
  return 0.385 - 0.07 * k * k * (3 - 2 * k);
};
/** 1 where a waterfall runs. */
const wet = x =>
  Math.max(...FALLS.map(([at, , , wide]) => Math.max(0, 1 - Math.abs(x - at) / (wide * 1.7))));

/** The forest above the cliff: trunks and leaves against the light, with a gap for the sun. */
function forest(g, w, h, unit) {
  const random = seeded(3);
  const tufts = clumps(31);
  const sunX = w / 2 - unit * 0.13,
    sunY = unit * 0.13;
  for (let row = 0; row < 3; row++) {
    for (let x = random.between(0, 40); x < w; x += unit * random.between(0.06, 0.2)) {
      const lean = random.between(-0.05, 0.05) * unit,
        thick = unit * random.between(0.0025, 0.0095) * (0.7 + row * 0.35);
      const bark = g.createLinearGradient(x - thick, 0, x + thick, 0);
      bark.addColorStop(0, red(16));
      bark.addColorStop(1, red(66));
      g.strokeStyle = bark;
      g.lineWidth = thick;
      g.beginPath();
      g.moveTo(x, h);
      g.quadraticCurveTo(x + lean * 0.2, h * 0.5, x + lean, -10);
      g.stroke();
    }
    const count = Math.round((w / unit) * 420);
    for (let i = 0; i < count; i++) {
      const x = random() * w,
        y = random.between(-0.02, 0.44) * unit;
      const gap = Math.hypot(x - sunX, (y - sunY) * 1.15) / unit;
      if (random() > (gap - 0.04) * 3.2 || random() < 0.08) continue;
      const size = unit * random.between(0.035, 0.085) * (0.8 + row * 0.2);
      g.save();
      g.translate(x, y);
      g.rotate(random.between(-0.5, 0.5));
      g.globalAlpha = random.between(0.75, 1);
      g.drawImage(tufts[(random() * tufts.length) | 0], -size / 2, -size * 0.4, size, size * 0.8);
      g.restore();
    }
  }
}

/** What grows on the cliff: hanging moss, bushes on its edge and sides, reeds along the water. */
function cliffside(g, w, h, unit) {
  const random = seeded(8);
  const from = 0.2 * unit;
  const tufts = clumps(57);
  const stamp = (x, y, size) => {
    g.save();
    g.translate(x, y - from);
    g.rotate(random.between(-0.4, 0.4));
    g.drawImage(tufts[(random() * tufts.length) | 0], -size / 2, -size * 0.4, size, size * 0.8);
    g.restore();
  };
  const at = x => w / 2 + x * unit;
  const half = w / unit / 2;
  for (let i = 0; i < 2600; i++) {
    const x = random.between(-half, half);
    const dry = 1 - wet(x);
    if (random() > dry * (0.25 + 0.75 * Math.abs(Math.sin(x * 9 + 1)))) continue;
    const top =
        edge(x) + random.between(-0.01, 0.05) + (random() < 0.2 ? random.between(0.05, 0.2) : 0),
      long = random.between(0.02, 0.15) * (0.4 + 0.6 * Math.abs(Math.sin(x * 9 + 1)));
    const light = random.between(30, 175) * (1 - Math.min(0.6, (top - 0.33) * 2.4));
    g.strokeStyle = `rgb(${light | 0},${random.between(40, 180) | 0},${random.between(120, 250) | 0})`;
    g.lineWidth = unit * random.between(0.0012, 0.0032);
    g.beginPath();
    g.moveTo(at(x), top * unit - from);
    g.quadraticCurveTo(
      at(x + random.between(-0.006, 0.006)),
      (top + long * 0.5) * unit - from,
      at(x + random.between(-0.01, 0.01)),
      (top + long) * unit - from
    );
    g.stroke();
  }
  // The edge, open where the water passes
  for (let x = -half; x < half; x += random.between(0.004, 0.014)) {
    if (random() < wet(x) * 1.6) continue;
    stamp(
      at(x),
      (edge(x) + random.between(-0.035, 0.022)) * unit,
      unit * random.between(0.04, 0.085)
    );
  }
  // Both sides are covered down to the water
  for (let i = 0; i < 1300; i++) {
    const side = random() < 0.5 ? -1 : 1,
      k = random() ** 1.5;
    const x = side * (half - k * (half - 0.2)),
      y = random.between(0.32, 0.75);
    // Bushes thin out towards the middle, and hold on in patches
    const hold = 0.9 - k * 1.5 + 0.5 * Math.sin(x * 13 + y * 9) * Math.sin(y * 17 + x * 4);
    if (random() > hold || wet(x) > 0) continue;
    stamp(at(x), y * unit, unit * random.between(0.05, 0.12));
  }
  const { rock } = gardener(g, unit, random, []);
  for (let i = 0; i < 46; i++) {
    const x = random.between(-half, half);
    rock(
      at(x),
      (SHORE + random.between(-0.004, 0.006)) * unit - from,
      unit * random.between(0.008, 0.024)
    );
  }
  // Reeds and ferns
  for (let i = 0; i < 210; i++) {
    const x = random.between(-half, half);
    if (random() < wet(x) || Math.abs(x + 0.03) < 0.1) continue;
    const r = unit * random.between(0.02, 0.055);
    for (let n = 0; n < 16; n++) {
      const k = random.between(-1, 1);
      g.strokeStyle = `rgb(${random.between(40, 215) | 0},${random.between(0, 130) | 0},${random.between(110, 240) | 0})`;
      g.lineWidth = Math.max(0.7, unit * 0.0016);
      g.beginPath();
      g.moveTo(at(x) + k * r * 0.2, SHORE * unit - from);
      g.quadraticCurveTo(
        at(x) + k * r * 0.25,
        SHORE * unit - from - r * 0.6,
        at(x) + k * r * 0.6,
        SHORE * unit - from - r * random.between(0.6, 1.2) * (1 - 0.35 * k * k)
      );
      g.stroke();
    }
  }
  g.clearRect(0, (SHORE + 0.004) * unit - from, w, h);
}

/** Where the leaves of the near trees are, in shares of the window: they fall from there. */
export const crowns = [];
let tufts = [];
let sprigs = [];

/** The great maple on the left, boughs from the right, and the banks. */
function nearTrees(g, w, h, unit) {
  const random = seeded(19);
  tufts = [];
  sprigs = [];
  const { old, limb, bush, rock, tuft } = gardener(g, unit, random, tufts);
  old(unit * 0.12, 1, [
    [15, -0.2, 0.2, 0.018],
    [18, -0.3, 0.42, 0.026],
    [20, -0.6, 0.4, 0.02],
    [22, -0.42, 0.6, 0.026],
    [23, -0.12, 0.42, 0.018],
  ]);
  limb(w + 0.03 * unit, unit * 0.08, Math.PI - 0.06, 0.48, 0.017);
  limb(w + 0.03 * unit, unit * 0.26, Math.PI - 0.2, 0.18, 0.009);
  for (const k of [0.5, 0.66, 0.8])
    limb(w * k, -0.05 * unit, 1.57 + random.between(-0.6, 0.6), 0.13 + 0.12 * (k - 0.5), 0.008);

  for (const [side, bank] of [
    [
      1,
      [
        [0.05, 0.82, 0.08, 'bush'],
        [0.2, 0.83, 0.045, 'rock'],
        [0.13, 0.855, 0.06, 'flowers'],
        [0.27, 0.86, 0.05, 'bush'],
        [0.35, 0.87, 0.03, 'rock'],
        [0.08, 0.9, 0.08, 'bush'],
        [0.22, 0.91, 0.06, 'rock'],
        [0.32, 0.93, 0.05, 'tuft'],
        [0.03, 0.97, 0.1, 'bush'],
        [0.17, 0.98, 0.09, 'tuft'],
        [0.27, 1, 0.07, 'rock'],
      ],
    ],
    [
      -1,
      [
        [0.03, 0.86, 0.07, 'bush'],
        [0.13, 0.88, 0.04, 'rock'],
        [0.08, 0.93, 0.07, 'flowers'],
        [0.19, 0.94, 0.05, 'rock'],
        [0.02, 1, 0.1, 'bush'],
        [0.14, 1, 0.09, 'tuft'],
        [0.25, 1.01, 0.055, 'rock'],
      ],
    ],
  ])
    for (const [x, y, r, kind] of bank) {
      const cx = side > 0 ? x * unit : w - x * unit,
        cy = y * unit;
      if (kind === 'rock') rock(cx, cy, r * unit);
      else if (kind === 'tuft') tuft(cx, cy, r * unit);
      else bush(cx, cy + r * unit * 0.2, r * unit, kind === 'flowers');
    }
  // Stones in the lagoon
  rock(w * 0.62, unit * 0.83, unit * 0.03);
  rock(w * 0.65, unit * 0.836, unit * 0.016);
  // Young shoots on the right, lit from behind
  for (const [x, y, a, long] of [
    [0.2, 1.04, -1.75, 0.34],
    [0.13, 1.04, -1.45, 0.44],
    [0.27, 1.04, -1.95, 0.22],
    [0.05, 1.04, -1.7, 0.3],
  ]) {
    let sx = w - x * unit,
      sy = y * unit,
      turn = a;
    g.strokeStyle = red(96);
    g.lineWidth = unit * 0.0035;
    for (let i = 0; i < 12; i++) {
      const nx = sx + (Math.cos(turn) * long * unit) / 12,
        ny = sy + (Math.sin(turn) * long * unit) / 12;
      g.beginPath();
      g.moveTo(sx, sy);
      g.lineTo(nx, ny);
      g.stroke();
      [sx, sy] = [nx, ny];
      turn += random.between(-0.07, 0.07);
      if (i > 2)
        for (const s of [-1, 1])
          sprigs.push([
            sx,
            sy,
            turn + s * random.between(0.7, 1.1),
            unit * random.between(0.026, 0.042),
          ]);
    }
  }
  crowns.length = 0;
  for (const [tx, ty] of tufts)
    if (random() < 0.25 && tx > 0 && tx < w && ty > 0)
      crowns.push([(tx / w - 0.5) * 1.08 + 0.5, ty / unit]);
}

function nearLeaves(g, w, h, unit) {
  const random = seeded(29);
  const leaves = mapleLeaves();
  const put = (x, y, a, size, light) => {
    g.save();
    g.translate(x, y);
    g.rotate(a);
    g.scale(1, random.between(0.45, 1));
    // Leaves of the same branch turn at about the same time
    const turn = Math.min(
      TURNS - 1,
      Math.max(
        0,
        (2.4 + 2 * Math.sin(x / unit / 0.13) * Math.cos(y / unit / 0.1) + random.between(-1, 1)) | 0
      )
    );
    g.drawImage(leaves[light][turn * KINDS + ((random() * KINDS) | 0)], 0, -size / 2, size, size);
    g.restore();
  };
  // Behind first, in the shade; then the ones that catch the light
  for (const pass of [0, 1, 2])
    for (const [x, y, depth] of tufts) {
      if (random() < (depth < 2 ? 0.6 : 0.3)) continue;
      // The falls stay in sight
      if (y > unit * 0.36 && Math.abs(x - w / 2 + unit * 0.03) < unit * 0.24) continue;
      for (let i = 0; i < 1 + depth * 0.7; i++) {
        const spread = unit * 0.03 * (1.2 - pass * 0.15);
        // They hang from their stem
        put(
          x + random.between(-1, 1) * spread,
          y + random.between(-1, 0.8) * spread,
          1.57 + random.between(-1.1, 1.1),
          unit * random.between(0.021, 0.036),
          Math.min(LIGHTS - 1, (pass * 1.1 + random() ** 1.6 * 2) | 0)
        );
      }
    }
  for (const [x, y, a, size] of sprigs) put(x, y, a, size, 2 + ((random() * 2) | 0));
}

export const clearing = {
  theme: 'nature',
  version: import.meta.url,
  crowns,
  relief: CLIFF,
  below: 0.8,
  layers: [
    { span: [0, 0.56], sharp: 1, paint: forest },
    { span: [0.2, 0.8], sharp: 1, paint: cliffside },
    { span: [0, 1], sharp: 1, paint: nearTrees },
    { span: [0, 1], sharp: 1, paint: nearLeaves },
  ],
};
