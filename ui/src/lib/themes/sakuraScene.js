/**
 * The landscape of the Crazy Sakura theme: a garden under a vault of cherry blossoms, its pond, a
 * bridge and a pagoda, before Mount Fuji. Painted once, then lit by the hour of the day, see crazyScene.js.
 *
 * Layers: green is what belongs to the blossoms, blue what is lacquered in red (half) or lit from
 * the inside (full). In the near blossoms, blue is when each of them opens.
 */
import { gardener } from './crazyPlants.js';
import { blank, seeded } from './crazyScene.js';

const FUJI = `
const vec2 PEAK = vec2(-1.2, 30.);
// Height, and how deep in a ravine
vec2 volcano(vec2 p, int octaves) {
  vec2 d = p - PEAK; float r = length(d), turn = atan(d.x, -d.y);
  float body = 9.1 * exp(-max(0., r - .95) / 7.6);
  float wide = smoothstep(.9, 6., r);
  float cut = 0., a = .5, n = 7.;
  for (int i = 0; i < 6; i++) {
    if (i >= octaves - 2) break;
    cut += a * abs(noise(vec2(turn * n + 40., r * .32 + float(i) * 9.)) * 2. - 1.);
    n *= 2.1; a *= .52;
  }
  float rough = eroded(p * .9 + 5., octaves) - .5;
  float crater = -.38 * smoothstep(.95, .3, r) + .2 * (noise(d * 3.4 + 2.) - .5) * smoothstep(1.7, .7, r);
  return vec2(body + crater - (1. - cut) * .62 * wide * smoothstep(-1., 7., body) + rough * .3 * wide, cut);
}
float ground(vec2 p, int octaves) {
  float hills = eroded(p * .42 + 3.7, octaves) * 1.5 * smoothstep(5., 11., p.y) * (.35 + .65 * smoothstep(1., 7., abs(p.x + 1.))) - .55;
  return max(hills, p.y > 12. ? volcano(p, octaves).x - .9 : -9.);
}
void main() {
  vec2 at = vec2((gl_FragCoord.x - .5 * res.x) / res.y, .74 - (.8 - gl_FragCoord.y / res.y));
  vec3 ro = vec3(0., .5, 0.), rd = normalize(vec3(at, 1.62));
  float t = 5., last = 5.; bool hit = false;
  for (int i = 0; i < 300; i++) {
    vec3 p = ro + rd * t;
    float h = p.y - ground(p.xz, 6);
    if (h < .001 * t) { hit = true; break; }
    if (t > 46. || p.y > 10.) break;
    last = t; t += max(.01, h * .3);
  }
  if (!hit) { gl_FragColor = vec4(0., 0., 1., 0.); return; }
  for (int i = 0; i < 6; i++) {
    float m = .5 * (last + t); vec3 p = ro + rd * m;
    if (p.y < ground(p.xz, 6)) t = m; else last = m;
  }
  vec3 p = ro + rd * t;
  float e = .0011 * t;
  vec3 n = normalize(vec3(ground(p.xz - vec2(e, 0.), 9) - ground(p.xz + vec2(e, 0.), 9), 2. * e,
    ground(p.xz - vec2(0., e), 9) - ground(p.xz + vec2(0., e), 9)));
  vec3 sun = normalize(vec3(.8, .42, -.5));
  float lit = max(0., dot(n, sun)), shade = 1., d = .06;
  for (int i = 0; i < 20; i++) {
    vec3 q = p + sun * d; float h = q.y - ground(q.xz, 5);
    shade = min(shade, 8. * h / d); d += clamp(h * .6, .04, .6);
    if (shade < .01) break;
  }
  // The snow goes lower in the ravines
  float cut = volcano(p.xz, 8).y, far = step(18., p.z);
  float line = p.y + (.5 - cut) * 3.4 + (noise(p.xz * 2.3) - .5) * .9;
  float snow = smoothstep(3.6, 4.5, line) * far * smoothstep(.12, .42, n.y);
  gl_FragColor = vec4(lit * clamp(shade, 0., 1.), n.y, t / 48., snow);
}`;

/** Where the lake begins, in window heights. */
const SHORE = 0.76;

export const HANAMI = `
uniform float clouds, mist, petals, drift, breeze, lanterns, bloom, gust, gustAt, supple;
uniform vec2 push;
const float SHORE = ${SHORE.toFixed(3)};
vec3 high, mid, low, key, fill, haze;
vec2 star;
float night, dusk;
// One of four values, from dawn to night
vec3 hour(vec3 a, vec3 b, vec3 c, vec3 d) {
  float v = view * 3.;
  return mix(mix(a, b, smoothstep(0., 1., v)), mix(c, d, smoothstep(2., 3., v)), smoothstep(1., 2., v));
}
float veil(vec2 q, float y, float thick, float pace) {
  float n = cloudy(vec2(q.x * 1.5 - t * .009 * pace * (.5 + breeze), q.y * 6. + pace * 9. + t * .004));
  float d = (q.y - y) / thick;
  return clamp(n * 2.2 - .55, 0., 1.) * exp(-d * d) * mist;
}
// Gusts cross the picture from left to right
float wind(float x, float late) {
  float d = (x - gustAt + late * .3) * 2.6;
  return supple * (breeze * ((cloudy(vec2(x * .5 - t * .11 - late, 3.)) - .5) * 2.6 + .5 * sin(t * .8 - x * 2. - late * 4.)) + gust * exp(-d * d) * 5.);
}
vec3 landscape(vec2 q, float wide) {
  vec2 m = q - star;
  float far = length(m);
  float up = clamp((.66 - q.y) / .66, 0., 1.);
  vec3 c = mix(low, mid, smoothstep(0., .42, up));
  c = mix(c, high, smoothstep(.3, 1., up));

  if (night > .01) {
    vec2 g = q * 44., cell = floor(g), o = hash2(cell);
    vec2 f = fract(g) - .15 - .7 * o;
    c += exp(-dot(f, f) * 190.) * step(.8, hash(cell + 3.3)) * (.15 + pow(hash(cell + 9.1), 4.)) * night * smoothstep(.2, .7, up)
      * (.75 + .25 * sin(t * (.6 + o.y * 1.6) + o.x * 60.));
  }
  // The sun, then the moon
  float r = mix(.042, .034, night);
  c += key * (exp(-far * 2.4) * .2 + exp(-far * 9.) * .26) * (1. - night * .45);
  float disc = smoothstep(r + .0015, r - .0015, far);
  c = mix(c, mix(key * 1.35, vec3(1.05, 1., .92) * (.86 + .2 * cloudy(m / r * 2. + 3.)), night), disc);

  // High clouds, lit from below at both ends of the day
  float n = cloudy(vec2(q.x * .9 - t * .005 * (.4 + breeze), q.y * 4.2 + q.x * .35));
  float cloud = smoothstep(.78 - clouds * .34, .95 - clouds * .16, n) * smoothstep(.6, .32, q.y);
  float edge = clamp((n - cloudy(vec2(q.x * .9 - t * .005 * (.4 + breeze) + .05, q.y * 4.2 + q.x * .35 + .12))) * 5. + .5, 0., 1.);
  c = mix(c, mix(mid * .8 + fill * .1, key * .8 + low * .35, edge), cloud * .72);

  // Mount Fuji and its foothills
  if (q.y < .8) {
    float cover; vec4 rock = carved(vec2((q.x / wide - .5 + drift * .003) * .99 + .5, 1. - q.y / .8), cover);
    float mountain = smoothstep(.36, .42, rock.b);
    vec3 stone = mix(mix(vec3(.07, .10, .085), c1 * .12, .25), vec3(.15, .14, .21), mountain);
    stone = mix(stone, vec3(.93, .95, 1.), rock.a);
    vec3 tone = stone * (key * rock.r * 1.35 + fill * (.28 + .5 * rock.g));
    float air = clamp(1. - exp(-rock.b * mix(1.1, .62, mountain)), 0., 1.);
    air = clamp(air + smoothstep(.44, .7, q.y) * .55 * mountain, 0., 1.);
    c = mix(c, mix(tone, haze, air * .85), cover);
  }
  // The sea of clouds at its feet
  float sea = veil(q, .585, .055, 1.);
  c = mix(c, mix(haze, key, .22) * 1.04, sea * .85);
  c = mix(c, haze * 1.04, veil(q, .67, .05, 2.3) * .7);

  // The other shore: cherry trees, pagoda, torii
  for (int i = 0; i < 2; i++) {
    vec2 span = i == 0 ? vec2(.56, .8) : vec2(.3, .8);
    // The crowns of the trees wave, the pagoda and the bridge stay still
    float blow = wind(q.x, .3) * (i == 0 ? .0022 : .005) * smoothstep(SHORE + .005, SHORE - .06, q.y);
    vec2 stir = q + blow * vec2(1., .35)
      + (vec2(cloudy(q * 9. + t * .16), cloudy(q * 9. + 5. - t * .13)) - .5) * (.004 + .004 * float(i)) * min(2., breeze) * supple * smoothstep(SHORE, SHORE - .04, q.y);
    vec4 v = i == 0 ? painted(layer0, q, span, drift * .012) : painted(layer1, q, span, drift * .028);
    vec4 moved = i == 0 ? painted(layer0, stir, span, drift * .012) : painted(layer1, stir, span, drift * .028);
    v = mix(v, moved, smoothstep(.2, .6, max(v.g * v.a, moved.g * moved.a)));
    float n = float(i);
    vec3 blossom = mix(mix(c1, vec3(.62, .40, .66), .68), vec3(1., .88, .95), v.r * .95);
    vec3 wood = mix(vec3(.055, .05, .10), vec3(.60, .55, .56), v.r);
    vec3 lacquer = vec3(.86, .16, .08) * (.35 + v.r);
    vec3 own = mix(mix(wood, lacquer, smoothstep(.1, .5, v.b)), blossom, v.g);
    vec3 tone = own * (mix(key, vec3(dot(key, vec3(.33))), v.g * .45) * (.2 + .95 * v.r) + fill * (.34 + .3 * v.r));
    float lamp = smoothstep(.6, 1., v.b);
    // Spotlights at their feet when the night comes
    float spot = (.35 + .65 * exp(-(SHORE - q.y) * 7.)) * (.55 + .75 * smoothstep(.35, .75, cloudy(vec2(q.x * 2.6 + n * 5., 1.))));
    tone = mix(tone, haze, (i == 0 ? .34 : .1) * (.5 + mist * .6));
    tone += (vec3(1., .62, .25) * lamp * 1.1 + own * mix(vec3(1., .74, .92), vec3(1., .72, .42), smoothstep(.62, .8, cloudy(vec2(q.x * 1.7, 6.)))) * (v.g * 1.25 + .25) * spot * (.35 + v.r) * lanterns) * dusk;
    c = mix(c, tone, v.a);
    if (i == 0) c = mix(c, haze * 1.03, veil(q, .735, .02, 3.) * .75);
  }
  // Lanterns along the shore, lit at dusk
  for (int i = 0; i < 6; i++) {
    float n = float(i);
    vec2 d = q - vec2(wide * (.06 + n * .175 + .03 * sin(n * 5.)), SHORE - .014);
    float l = length(d);
    c += vec3(1., .55, .2) * (exp(-l * 260.) * 1.6 + exp(-l * 34.) * .3) * lanterns
      * smoothstep(.45, .9, view) * (.85 + .15 * sin(t * 3. + n * 9.)) * step(.001, lanterns);
  }
  return c;
}
vec3 picture(vec2 s, vec2 p, float shock, float near) {
  float wide = res.x / res.y;
  night = smoothstep(.7, 1., view);
  dusk = smoothstep(.5, 1., view);
  vec3 pink = mix(vec3(1.), c1, .3), rose = mix(vec3(1.), c1, .55), gold = mix(vec3(1., .86, .66), c2, .3);
  high = hour(vec3(.36, .34, .72), vec3(.24, .46, .84), vec3(.26, .16, .50), vec3(.014, .065, .15));
  mid = hour(mix(vec3(.74, .60, .92), pink, .35), vec3(.55, .73, .95), mix(vec3(.80, .38, .62), rose, .4), vec3(.035, .16, .30));
  low = hour(mix(vec3(1., .93, .97), pink, .3), mix(vec3(.90, .93, 1.), pink, .4), mix(gold, c2, .3), mix(vec3(.09, .27, .43), c1 * .4, .16));
  key = hour(mix(vec3(1., .88, .98), pink, .4), vec3(1., .96, .94), mix(gold, pink, .5), vec3(.36, .42, .70));
  fill = hour(vec3(.50, .42, .86), vec3(.54, .60, .95), vec3(.50, .32, .72), vec3(.10, .13, .34));
  haze = hour(mix(vec3(.86, .74, .98), pink, .45), mix(vec3(.80, .85, .98), pink, .3), mix(vec3(.90, .56, .68), gold, .25), mix(vec3(.10, .17, .33), c1 * .3, .25));
  star = vec2(wide * .73, .3) + hour(vec3(0., .17, 0.), vec3(.02, -.16, 0.), vec3(.03, .15, 0.), vec3(0., -.13, 0.)).xy;

  float depth = p.y - SHORE;
  vec3 c;
  if (depth < 0.) c = landscape(p, wide);
  else {
    float lie = 1. / (depth + .035);
    vec2 w = vec2(p.x * lie * .9, lie * 2.4);
    float a = cloudy(w * vec2(1.1, 3.2) + vec2(t * .04, t * .18)) - .5, b = soft(w * vec2(4., 11.) - vec2(t * .1, t * .45)) - .5;
    float wave = (a + b * .5) * (.2 + breeze * .26);
    vec2 q = vec2(p.x + wave * (.01 + depth * .15) + shock * .008, SHORE - depth * 1.2 - abs(wave) * depth * .5 - .004);
    vec3 mirror = landscape(q, wide);
    float glance = mix(.94, .66, smoothstep(0., .24, depth));
    c = mix(high * .22 + vec3(.02, .02, .07), mirror * vec3(.88, .86, 1.), glance);
    float path = exp(-pow((p.x - star.x) / (.03 + depth * .4), 2.));
    c += key * path * smoothstep(.15, .42, a + b * .7) * .42;
    // Rafts of petals, drifting slowly; the ripples push them away
    float rafts = 0.;
    for (int i = 0; i < 2; i++) {
      float n = float(i);
      vec2 g = vec2(p.x * lie * (7. + n * 4.) + t * .035, lie * (5. + n * 3.)) + (vec2(cloudy(w * .7 + n), cloudy(w * .7 + 4.)) - .5) * 5. + shock * .6;
      vec2 cell = floor(g), o = hash2(cell + n * 40.), f = fract(g) - .3 - .4 * o;
      float crowd = cloudy(vec2(w.x * .55 + t * .008 + n * 3., w.y * .42));
      rafts = max(rafts, smoothstep(.42, .3, length(f * vec2(1., 1.25)) + .16 * o.x) * step(1. - smoothstep(.36, .62, crowd) * .95, hash(cell + 7.7 + n)));
    }
    rafts *= smoothstep(.012, .06, depth) * min(1., petals * 1.2);
    vec3 raft = mix(vec3(1., .82, .92), c1, .16) * (key * .55 + fill * .35 + vec3(1., .55, .85) * dusk * lanterns * .5);
    c = mix(c, raft, rafts * .86);
    c += key * abs(shock) * .07;
    c = mix(c, haze * 1.05, exp(-depth * 40.) * (.25 + .4 * mist));
  }
  // Cherry trees close to the eye: the farther from the trunk, the more they bend
  float side = min(p.x, wide - p.x), free = smoothstep(.02, .62, side) * smoothstep(1., .5, p.y);
  float bend = wind(p.x, p.y * .8) * .016 * free;
  // The strands of the weeping cherry swing one after the other
  float hung = smoothstep(.1, .55, p.y) * smoothstep(.7, .5, p.y) * smoothstep(.04, .2, side);
  bend += hung * breeze * supple * .011 * (sin(t * 1.25 + p.x * 21.) + .5 * sin(t * 2.1 - p.x * 34.));
  vec2 away = (p - ptr / res.y) * 5.;
  vec2 pushed = push * exp(-dot(away, away)) * (.3 + free);
  vec2 at = p - vec2(bend, abs(bend) * .35) - pushed;
  vec4 wood = painted(layer2, at, vec2(0., 1.), drift * .06);
  // Blossoms quiver on their stems
  vec2 quiver = (vec2(cloudy(p * 13. + t * .33), cloudy(p * 13. + 9. - t * .29)) - .5) * .0085 * min(2.5, breeze + gust) * supple;
  vec4 v = painted(layer3, at - quiver, vec2(0., 1.), drift * .06);
  v.a *= smoothstep(v.b - .05, v.b + .05, bloom * 1.12 - .06);
  float behind = exp(-length(p - star) * 2.);
  vec3 grey = mix(key, vec3(dot(key, vec3(.33))), .45);
  // Wood, moss (green channel) and azaleas (blue channel)
  vec3 lit = grey * (.3 + .95 * wood.r + behind * .4) + fill * (.5 + .4 * wood.r);
  vec3 bark = mix(vec3(.075, .055, .10), vec3(.62, .48, .54), wood.r);
  vec3 moss = mix(vec3(.03, .085, .11), vec3(.52, .70, .34), wood.r);
  vec3 azalea = mix(vec3(.20, .03, .10), mix(vec3(1., .52, .26), c2, .3), wood.r);
  vec3 ground = mix(mix(bark, moss, wood.g), azalea, wood.b);
  float low_ = smoothstep(.45, .9, p.y);
  c = mix(c, ground * (lit + vec3(1., .62, .5) * dusk * lanterns * 1.1 * low_ * wood.r), wood.a);
  // A gust turns the petals over: they shine as it passes
  float shine = clamp(wind(p.x, p.y * .8 + .1), 0., 3.) * .07 * cloudy(p * 22. - t * .4);
  float bright = clamp(v.r + shine, 0., 1.);
  vec3 blossom = mix(mix(c1, vec3(.42, .24, .48), .68), mix(c1, vec3(1., .66, .82), .8), smoothstep(.12, .5, bright));
  blossom = mix(blossom, vec3(1., .95, .98), smoothstep(.42, .85, bright));
  lit = grey * (.3 + .8 * bright + behind * .45) + fill * (.3 + .25 * bright);
  // At night the vault is lit from the garden
  lit += mix(vec3(1., .70, .86), vec3(1., .74, .5), smoothstep(.5, .75, cloudy(p * 1.6 + 2.))) * dusk * lanterns * (.14 + 1.05 * bright * bright);
  c = mix(c, blossom * lit, v.a);

  c += (c1 * .4 + c2 * .3) * near * (.03 + .06 * awake);
  vec2 off = vec2(p.x / wide, p.y) - .5;
  c *= 1. - dot(off, off) * .4;
  c *= .15 + light * .95 + awake * .06;
  // Richer colors, deeper shadows
  float mean = dot(c, vec3(.3, .55, .15));
  c = max(vec3(0.), mix(vec3(mean), c, 1.04));
  c = mix(c, c * c * (3. - 2. * min(c, 1.)), .3);
  c = c / (1. + max(vec3(0.), c - .7) * .7);
  return dither(c);
}`;

const ink = (light, blossom = 0, lacquer = 0) =>
  `rgb(${Math.max(0, Math.min(255, light)) | 0},${blossom},${lacquer})`;

const KINDS = 12,
  STEPS = 8;
/** Blossoms seen from any side: five notched petals, darker at the heart. Each opens in its time. */
function blossoms() {
  const random = seeded(5);
  const open = Array.from({ length: KINDS }, (_, kind) => {
    const [canvas, g] = blank(64, 64);
    const bright = 0.62 + (kind % 4) * 0.12;
    g.translate(32, 32);
    g.rotate(random() * 6.28);
    // Some are turned away
    g.scale(1, random.between(0.5, 1));
    for (let i = 0; i < 5; i++) {
      g.rotate(6.2832 / 5);
      const fill = g.createRadialGradient(0, 0, 2, 0, 0, 29);
      const own = bright * random.between(0.86, 1.08);
      fill.addColorStop(0, ink(70 * own, 255));
      fill.addColorStop(0.4, ink(190 * own, 255));
      fill.addColorStop(1, ink(250 * own, 255));
      g.fillStyle = fill;
      g.beginPath();
      g.moveTo(0, 0);
      g.bezierCurveTo(13, -7, 15, -24, 4.5, -29);
      g.lineTo(0, -24.5);
      g.lineTo(-4.5, -29);
      g.bezierCurveTo(-15, -24, -13, -7, 0, 0);
      g.fill();
      g.strokeStyle = ink(120 * own, 255);
      g.lineWidth = 0.7;
      g.stroke();
    }
    g.lineWidth = 0.9;
    for (let i = 0; i < 13; i++) {
      const a = random() * 6.28,
        r = random.between(6, 12);
      g.strokeStyle = ink(90, 235);
      g.beginPath();
      g.moveTo(0, 0);
      g.lineTo(Math.cos(a) * r, Math.sin(a) * r);
      g.stroke();
      g.fillStyle = ink(235, 120);
      g.fillRect(Math.cos(a) * r - 1, Math.sin(a) * r - 1, 2, 2);
    }
    return canvas;
  });
  return open.map(flower =>
    Array.from({ length: STEPS }, (_, step) => {
      const [canvas, g] = blank(64, 64);
      g.drawImage(flower, 0, 0);
      const dots = g.getImageData(0, 0, 64, 64);
      for (let i = 0; i < dots.data.length; i += 4) dots.data[i + 2] = ((step + 0.5) / STEPS) * 255;
      g.putImageData(dots, 0, 0);
      return canvas;
    })
  );
}

/** Where the blossoms of the near trees are, in shares of the window: petals fall from there. */
export const crowns = [];
let tufts = [];

/** The wood of the near trees, whose branches meet above the pond, and the banks at their feet. */
function nearTrees(g, w, h, unit) {
  const random = seeded(23);
  tufts = [];
  const { old, limb, strand, bush, rock, tuft } = gardener(g, unit, random, tufts);
  old(unit * 0.09, 1, [
    [10, 0.12, 0.26, 0.018],
    [13, 3.6, 0.2, 0.018],
    [16, -0.3, 0.44, 0.028],
    [19, -0.6, 0.4, 0.02],
    [21, -0.06, 0.6, 0.024],
  ]);
  old(w - unit * 0.1, -1, [
    [11, 0.16, 0.42, 0.022],
    [14, 3.5, 0.2, 0.016],
    [17, -0.24, 0.5, 0.028],
    [20, 0.2, 0.55, 0.022],
    [22, -0.5, 0.4, 0.02],
  ]);
  // The vault closes above the pond
  for (let i = 0; i < 7; i++) {
    const k = (i + random.between(0.2, 0.8)) / 7;
    limb(
      w * k,
      -0.05 * unit,
      1.57 + (0.5 - k) * 1.5 + random.between(-0.5, 0.5),
      0.12 + 0.34 * Math.abs(k - 0.5),
      0.009
    );
  }
  for (let i = 0; i < 12; i++) {
    const k = random();
    strand(
      i % 2 ? w - unit * 0.62 * k : unit * 0.62 * k,
      unit * random.between(-0.04, 0.1),
      unit * random.between(0.2, 0.42)
    );
  }

  // The banks
  for (const side of [1, -1]) {
    const at = x => (side > 0 ? x * unit : w - x * unit);
    // From the far end of the bank to the eye
    for (const [x, y, r, kind] of [
      [0.03, 0.8, 0.075, 'bush'],
      [0.24, 0.815, 0.05, side > 0 ? 'azalea' : 'bush'],
      [0.33, 0.825, 0.04, 'rock'],
      [0.17, 0.835, 0.06, 'bush'],
      [0.28, 0.85, 0.045, 'bush'],
      [0.38, 0.86, 0.034, 'rock'],
      [0.1, 0.87, 0.07, side > 0 ? 'bush' : 'azalea'],
      [0.24, 0.89, 0.065, 'rock'],
      [0.32, 0.9, 0.04, 'rock'],
      [0.03, 0.93, 0.09, 'bush'],
      [0.16, 0.95, 0.085, 'tuft'],
      [0.24, 0.965, 0.06, 'rock'],
      [0.07, 1, 0.1, 'bush'],
      [0.17, 1.02, 0.07, 'rock'],
      [0.24, 1.0, 0.075, 'tuft'],
    ]) {
      const cx = at(x + random.between(-0.012, 0.012)),
        cy = y * unit;
      if (kind === 'rock') rock(cx, cy, r * unit);
      else if (kind === 'tuft') tuft(cx, cy, r * unit);
      else bush(cx, cy + r * unit * 0.2, r * unit, kind === 'azalea');
    }
  }
  // Stones in the pond
  rock(w * 0.6, unit * 0.865, unit * 0.034);
  rock(w * 0.635, unit * 0.872, unit * 0.018);
  rock(w * 0.42, unit * 0.9, unit * 0.013);
  crowns.length = 0;
  for (const [tx, ty] of tufts)
    if (random() < 0.25 && tx > 0 && tx < w && ty > 0)
      crowns.push([(tx / w - 0.5) * 1.08 + 0.5, ty / unit]);
}

function nearBlossoms(g, w, h, unit) {
  const random = seeded(29);
  const flowers = blossoms();
  // Behind first, in the shade; then the ones that catch the light
  for (const pass of [0, 1, 2])
    for (const [x, y, depth, big] of tufts) {
      const alone = big < 1;
      if (random() < (alone ? 0.2 : depth < 2 ? 0.5 : 0.16)) continue;
      for (let i = 0; i < (alone ? 1 : 2 + depth); i++) {
        const spread = unit * 0.021 * (1.25 - pass * 0.2) * (alone ? 0.3 : 1),
          size = unit * random.between(0.012, 0.021) * big;
        const kind = (random() * 4 + pass * 2.6) | 0;
        g.save();
        g.translate(
          x + random.between(-1, 1) * spread,
          y + random.between(-1, 1) * spread - pass * unit * 0.003
        );
        g.rotate(random() * 6.28);
        g.drawImage(flowers[kind][(random() * STEPS) | 0], -size / 2, -size / 2, size, size);
        g.restore();
      }
    }
}

/** A cherry tree of the garden: thousands of dabs around branches that can still be seen. */
function cherry(seed) {
  const random = seeded(seed);
  const [canvas, g] = blank(640, 500);
  g.lineCap = 'round';
  const puffs = [],
    twigs = [];
  const grow = (x, y, a, long, thick, depth) => {
    const nx = x + Math.cos(a) * long,
      ny = y + Math.sin(a) * long * 0.86;
    const twig = [
      x,
      y,
      (x + nx) / 2 + random.between(-16, 16),
      (y + ny) / 2 + random.between(-8, 8),
      nx,
      ny,
      thick,
    ];
    twigs.push(twig);
    if (depth > 1) puffs.push([nx, ny, random.between(22, 46)]);
    if (depth > 2) puffs.push([twig[2], twig[3], random.between(16, 30)]);
    if (depth < 5)
      for (let i = 0; i < (depth < 1 ? 3 : 2); i++)
        grow(
          nx,
          ny,
          a + (i - (depth < 1 ? 1 : 0.5)) * random.between(0.6, 1.1) + random.between(-0.2, 0.2),
          long * random.between(0.66, 0.92),
          thick * 0.62,
          depth + 1
        );
  };
  grow(320, 494, -1.57 + random.between(-0.16, 0.16), 96, 21, 0);
  const wood = list => {
    for (const [x, y, mx, my, nx, ny, thick] of list) {
      g.strokeStyle = ink(18);
      g.lineWidth = thick;
      g.beginPath();
      g.moveTo(x, y);
      g.quadraticCurveTo(mx, my, nx, ny);
      g.stroke();
    }
  };
  wood(twigs);
  puffs.sort((a, b) => b[1] - a[1]);
  puffs.forEach(([x, y, r], n) => {
    for (let i = 0; i < 74; i++) {
      const a = random() * 6.28,
        d = random() ** 0.6 * r * 1.15,
        dx = Math.cos(a) * d * 1.2,
        dy = Math.sin(a) * d * 0.62;
      const light = 112 + (dx * 0.4 - dy * 1.3) * (92 / r) + random.between(-58, 58);
      g.fillStyle = ink(light, 255);
      g.globalAlpha = random.between(0.55, 1);
      g.beginPath();
      g.ellipse(
        x + dx,
        y + dy + r * 0.1,
        random.between(1.1, 3),
        random.between(0.9, 2.2),
        random() * 3,
        0,
        6.2832
      );
      g.fill();
    }
    g.globalAlpha = 1;
    // Branches run through the blossoms
    if (n % 7 === 0) wood(twigs.filter(twig => twig[6] > 2.4 && twig[6] < 14 && random() < 0.16));
  });
  return canvas;
}

/** A pagoda with five roofs, `tall` pixels high, standing at x, y. */
function pagoda(g, x, y, tall) {
  g.save();
  g.translate(x, y);
  g.scale(tall / 100, tall / 100);
  const roof = (top, wide, high) => {
    // The underside, with its rafters
    g.fillStyle = ink(30, 0, 60);
    g.beginPath();
    g.moveTo(-wide * 0.93, top + high);
    g.lineTo(wide * 0.93, top + high);
    g.lineTo(wide * 0.5, top + high + 2.6);
    g.lineTo(-wide * 0.5, top + high + 2.6);
    g.fill();
    const fill = g.createLinearGradient(-wide, 0, wide, 0);
    fill.addColorStop(0, ink(30));
    fill.addColorStop(0.6, ink(78));
    fill.addColorStop(1, ink(170));
    g.fillStyle = fill;
    g.beginPath();
    g.moveTo(-wide * 0.3, top);
    g.quadraticCurveTo(-wide * 0.5, top + high * 0.8, -wide * 1.04, top + high * 0.62);
    g.lineTo(-wide, top + high * 1.04);
    g.quadraticCurveTo(0, top + high * 1.26, wide, top + high * 1.04);
    g.lineTo(wide * 1.04, top + high * 0.62);
    g.quadraticCurveTo(wide * 0.5, top + high * 0.8, wide * 0.3, top);
    g.fill();
    g.strokeStyle = ink(16);
    g.lineWidth = 0.22;
    g.beginPath();
    for (let i = -7; i <= 7; i++) {
      g.moveTo((i / 7) * wide * 0.28, top + 0.3);
      g.quadraticCurveTo(
        (i / 7) * wide * 0.5,
        top + high * 0.8,
        (i / 7) * wide * 0.97,
        top + high * 1.02
      );
    }
    g.stroke();
    g.strokeStyle = ink(200);
    g.lineWidth = 0.4;
    g.beginPath();
    g.moveTo(-wide, top + high * 1.04);
    g.quadraticCurveTo(0, top + high * 1.26, wide, top + high * 1.04);
    g.stroke();
  };
  // Terrace
  g.fillStyle = ink(120);
  g.fillRect(-16, -4, 32, 5);
  for (let floor = 0; floor < 5; floor++) {
    const base = -4 - floor * 14.4,
      wide = 11 - floor * 1.15,
      wall = 8.6;
    const fill = g.createLinearGradient(-wide, 0, wide, 0);
    fill.addColorStop(0, ink(50, 0, 128));
    fill.addColorStop(1, ink(190, 0, 128));
    g.fillStyle = fill;
    g.fillRect(-wide, base - wall, wide * 2, wall);
    // White panels, lit windows, pillars
    for (let i = 0; i < 3; i++) {
      const left = -wide + 0.9 + (i * (wide * 2 - 0.9)) / 3,
        size = (wide * 2 - 0.9) / 3 - 0.9;
      g.fillStyle = i === 1 ? ink(150, 0, 255) : ink(225);
      g.fillRect(left, base - wall + 2.6, size, wall - 4.4);
      if (i !== 1) continue;
      g.strokeStyle = ink(40);
      g.lineWidth = 0.3;
      g.beginPath();
      for (let n = 1; n < 5; n++) {
        g.moveTo(left + (size * n) / 5, base - wall + 2.6);
        g.lineTo(left + (size * n) / 5, base - 1.8);
      }
      g.stroke();
    }
    // Balcony
    g.fillStyle = ink(130, 0, 128);
    g.fillRect(-wide - 1.6, base - 1.5, wide * 2 + 3.2, 0.7);
    roof(base - wall - 5.6, 19.5 - floor * 1.75, 5.2);
  }
  // Spire and its rings
  g.strokeStyle = ink(150);
  g.lineWidth = 0.8;
  g.beginPath();
  g.moveTo(0, -80);
  g.lineTo(0, -100);
  g.stroke();
  g.lineWidth = 0.6;
  for (let i = 0; i < 7; i++) {
    g.beginPath();
    g.ellipse(0, -84 - i * 1.7, 2.2 - i * 0.16, 0.5, 0, 0, 6.2832);
    g.stroke();
  }
  g.restore();
}

/** An arched bridge, `wide` pixels from one bank to the other. */
function bridge(g, x, y, wide) {
  g.save();
  g.translate(x, y);
  g.scale(wide / 200, wide / 200);
  const arch = (k, lift) => -34 * (1 - (k / 100) ** 2) - lift;
  const band = (lift, thick, light) => {
    const fill = g.createLinearGradient(-100, 0, 100, 0);
    fill.addColorStop(0, ink(light * 0.45, 0, 128));
    fill.addColorStop(1, ink(light, 0, 128));
    g.strokeStyle = fill;
    g.lineWidth = thick;
    g.beginPath();
    for (let k = -100; k <= 100; k += 5) g.lineTo(k, arch(k, lift));
    g.stroke();
  };
  // Piles in the water
  for (const k of [-58, -22, 22, 58]) {
    g.fillStyle = ink(34);
    g.fillRect(k - 1.6, arch(k, 0), 3.2, -arch(k, 0) + 2);
  }
  g.lineCap = 'butt';
  band(0.5, 6, 70);
  band(4, 2.4, 190);
  g.lineCap = 'round';
  band(12, 1.3, 170);
  band(17.5, 2.2, 225);
  for (let k = -96; k <= 96; k += 12) {
    const tall = k % 48 === 0;
    g.strokeStyle = ink(130 + k * 0.7, 0, 128);
    g.lineWidth = tall ? 2.6 : 1.4;
    g.beginPath();
    g.moveTo(k, arch(k, 4));
    g.lineTo(k, arch(k, tall ? 22 : 17));
    g.stroke();
    if (!tall) continue;
    g.fillStyle = ink(230, 0, 255);
    g.beginPath();
    g.arc(k, arch(k, 23.4), 1.8, 0, 6.2832);
    g.fill();
  }
  g.restore();
}

const dark = (g, w, base, foot) => {
  g.beginPath();
  g.moveTo(0, foot);
  for (let x = 0; x <= w; x += 6) g.lineTo(x, base(x));
  g.lineTo(w, foot);
  g.fill();
};

/** The far shore: a long line of cherry trees among dark pines. */
function farShore(g, w, h, unit) {
  const random = seeded(61);
  const trees = [71, 72, 73, 74].map(cherry);
  const foot = h - unit * (0.8 - SHORE);
  for (let row = 0; row < 3; row++) {
    const base = x =>
      foot -
      unit *
        (0.05 - row * 0.024) *
        (0.5 + Math.abs(x / w - 0.5) * 1.5 + 0.3 * Math.sin(x / unit / 0.17 + row * 2));
    g.fillStyle = ink(46 + row * 6);
    dark(g, w, base, foot);
    for (let x = -10; x < w + 10; x += unit * random.between(0.004, 0.012)) {
      const high = unit * random.between(0.014, 0.034);
      g.fillStyle = ink(random.between(26, 74));
      g.beginPath();
      g.ellipse(x, base(x) - high * 0.35, high * 0.36, high * 0.6, 0, 0, 6.2832);
      g.fill();
    }
    for (let x = -10; x < w + 10; x += unit * random.between(0.022, 0.075)) {
      const wide = unit * random.between(0.075, 0.15);
      g.drawImage(trees[(random() * 4) | 0], x, base(x) - wide * 0.72, wide, wide * 0.81);
    }
  }
}

/** Nearer: a wooded slope on the left with the pagoda, a point on the right, the bridge. */
function nearShore(g, w, h, unit) {
  const random = seeded(87);
  const trees = [91, 92, 93, 94, 95].map(cherry);
  const foot = h - unit * (0.8 - SHORE);
  const slope = x => {
    const left = Math.max(0, 1 - x / (unit * 0.62)),
      right = Math.max(0, 1 - (w - x) / (unit * 0.62));
    return foot + unit * 0.006 - unit * (0.2 * left ** 1.25 + 0.12 * right ** 1.2);
  };
  const plant = (from, to, share, lift = 0) => {
    for (let x = from; x < to; x += unit * random.between(0.02, 0.05)) {
      if (slope(x) > foot || random() > share) continue;
      const wide = unit * random.between(0.19, 0.34);
      const y = slope(x) + unit * lift;
      g.drawImage(trees[(random() * 5) | 0], x - wide / 2, y - wide * 0.78, wide, wide * 0.81);
    }
  };
  const fill = g.createLinearGradient(0, foot - unit * 0.24, 0, foot);
  fill.addColorStop(0, ink(70));
  fill.addColorStop(1, ink(24));
  plant(-20, w + 20, 0.8, 0.004);
  g.fillStyle = fill;
  g.globalCompositeOperation = 'destination-over';
  dark(g, w, x => Math.min(foot, slope(x)), foot);
  g.globalCompositeOperation = 'source-over';
  const top = unit * 0.52;
  pagoda(g, top, slope(top) - unit * 0.035, unit * 0.27);
  for (const lift of [0.05, 0.085, 0.12, 0.155, 0.19, 0.225]) plant(-20, w + 20, 0.96, lift);
  // What went below the shore is under water
  g.clearRect(0, foot, w, h);
  g.fillStyle = ink(40);
  for (let x = 0; x < w; x += unit * 0.006) {
    if (slope(x) > foot - 1) continue;
    const size = unit * random.between(0.004, 0.011);
    g.fillStyle = ink(random.between(40, 130));
    g.beginPath();
    g.ellipse(x, foot - size * 0.4, size, size * 0.6, 0, 0, 6.2832);
    g.fill();
  }
  bridge(g, w * 0.53, foot + unit * 0.002, unit * 0.4);
}

export const hanami = {
  theme: 'sakura',
  version: import.meta.url,
  crowns,
  relief: FUJI,
  below: 0.8,
  layers: [
    { span: [0.56, 0.8], sharp: 1, paint: farShore },
    { span: [0.3, 0.8], sharp: 1, paint: nearShore },
    { span: [0, 1], sharp: 1, paint: nearTrees },
    { span: [0, 1], sharp: 1, paint: nearBlossoms },
  ],
};
