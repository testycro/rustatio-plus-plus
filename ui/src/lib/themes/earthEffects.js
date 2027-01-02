/**
 * Effects of the Crazy Earth theme. The interface is buried: a cross-section of the ground lies
 * behind it, lit by the pointer, and each view is dug at its own depth. Clicks are earthquakes.
 * The styles are in earth.css. Loaded by themeStore only while the theme is selected.
 */
import { groundLevel } from './crazyBars.js';
import { glProgram, hsl, startKit } from './crazyKit.js';

const DEPTH = 3.2; // Height of the ground, in screens
const random = Math.random;
const between = (a, b) => a + random() * (b - a);

/** The shadows of a rough rock on a transparent ground, as an image for the stylesheet. */
const texture = grain => {
  const svg = `<svg xmlns='http://www.w3.org/2000/svg' width='300' height='300'><filter id='r' x='0' y='0' width='100%' height='100%'><feTurbulence type='fractalNoise' baseFrequency='.035 .05' numOctaves='5' seed='8' stitchTiles='stitch'/><feDiffuseLighting surfaceScale='3.2' lighting-color='#fff'><feDistantLight azimuth='235' elevation='52'/></feDiffuseLighting><feColorMatrix values='0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 ${-grain * 1.6} 0 0 0 ${grain * 1.4}'/></filter><rect width='300' height='300' filter='url(#r)'/></svg>`;
  return `url("data:image/svg+xml,${encodeURIComponent(svg)}")`;
};

/** Broken crystal, to lay over any color: a sheet of triangles, each with its own light. */
const FACETS = (() => {
  const COLS = 10,
    LINES = 6,
    SIZE = 18;
  const spots = Array.from({ length: COLS * LINES }, () => [
    between(-0.4, 0.4),
    between(-0.4, 0.4),
  ]);
  // The sheet repeats: its edges meet
  const at = (i, j) => {
    const [x, y] = spots[(j % LINES) * COLS + (i % COLS)];
    return `${((i + x) * SIZE).toFixed(1)} ${((j + y) * SIZE).toFixed(1)}`;
  };
  let paths = '';
  const facet = (...corners) => {
    const v = random();
    const fill =
      v < 0.5
        ? `%23000' fill-opacity='${(0.5 - v).toFixed(2)}`
        : `%23fff' fill-opacity='${((v - 0.5) * 0.62).toFixed(2)}`;
    paths += `<path fill='${fill}' d='M${corners.join('L')}Z'/>`;
  };
  for (let j = 0; j < LINES; j++)
    for (let i = 0; i < COLS; i++) {
      facet(at(i, j), at(i + 1, j), at(i, j + 1));
      facet(at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
    }
  return `url("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='${COLS * SIZE}' height='${LINES * SIZE}'><g stroke='%23fff' stroke-opacity='.16' stroke-width='.5'>${paths}</g></svg>")`;
})();

const SCREEN = `
attribute vec2 a;
void main() { gl_Position = vec4(a, 0., 1.); }`;

// Painted once: color and height of the ground, or the light of its crystals
const GROUND = `
precision highp float;
uniform vec2 size;
uniform float screen, glowing, layers, stones, gems, fossils;
uniform vec3 clay, moss, gem;
float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
vec2 hash2(vec2 p) { return vec2(hash(p), hash(p + 17.7)); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f);
  return mix(mix(hash(i), hash(i + vec2(1., 0.)), f.x), mix(hash(i + vec2(0., 1.)), hash(i + 1.), f.x), f.y);
}
float fbm(vec2 p) {
  float v = 0., a = .5;
  for (int i = 0; i < 5; i++) { v += a * noise(p); p = p * 2.03 + 7.1; a *= .5; }
  return v;
}
mat2 turn(float a) { float c = cos(a), s = sin(a); return mat2(c, -s, s, c); }
void main() {
  vec2 p = gl_FragCoord.xy / screen;
  float depth = p.y;
  float fold = depth + (fbm(p * vec2(1.1, 1.6)) - .5) * .5;
  float n = fold * layers, layer = floor(n), inLayer = fract(n);
  float kind = hash(vec2(layer, 3.7));
  float fine = fbm(p * 26.), rough = fbm(p * 7.);
  // Soil: dark humus at the top, clays and sands below, cold rock at the bottom
  vec3 soil = clay * mix(.34, .8, kind);
  soil = mix(soil, vec3(dot(soil, vec3(.4))) * vec3(1.05, 1., .94), .25 + .4 * hash(vec2(layer, 9.)));
  soil = mix(clay * .26, soil, smoothstep(.0, .55, fold));
  soil = mix(soil, vec3(.16, .15, .17), smoothstep(DEPTH_ * .55, DEPTH_ * .95, fold) * .75);
  float bands = sin(fold * (90. + kind * 160.) + rough * 9.);
  float height = rough * .32 + fine * .2 + bands * .035 * kind;
  vec3 color = soil * (.62 + fine * .7) * (1. + bands * .09);
  float edge = smoothstep(.0, .05, inLayer) * smoothstep(1., .93, inLayer);
  color *= mix(.45, 1., edge);
  height -= (1. - edge) * .25;
  // Roots under the surface
  for (int i = 0; i < 3; i++) {
    float f = float(i);
    float x = p.x * (2.3 + f) + f * 3.7 + (noise(vec2(p.y * 5., f)) - .5) * .9;
    float id = floor(x), len = .16 + .4 * hash(vec2(id, f));
    float w = (.035 - f * .008) * (1. - p.y / len);
    float d = abs(fract(x) - .5) / (2.3 + f);
    float root = smoothstep(w, w * .3, d) * step(p.y, len);
    color = mix(color, clay * .85 + .1, root * .8);
    height += root * .3;
  }
  // Stones
  for (int s = 0; s < 2; s++) {
    float scale = s == 0 ? 7. : 17.;
    vec2 q = p * scale + (vec2(fine, rough) - .5) * .5, cell = floor(q);
    float best = 9.; vec2 at = vec2(0.), who = vec2(0.);
    for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) {
      vec2 c = cell + vec2(float(x), float(y));
      vec2 d = q - c - .2 - .6 * hash2(c);
      d *= turn(hash(c) * 6.); d.y *= 1. + hash(c + 5.) * .7;
      float r = .16 + .3 * hash(c + 2.);
      float v = length(d) / r;
      if (hash(c + float(s) * 31.) < stones * (.35 + .75 * hash(vec2(layer, 21.))) && v < best) { best = v; at = d / r; who = c; }
    }
    float in_ = smoothstep(1., .88, best);
    vec3 tone = mix(vec3(.4, .37, .35), clay * .95 + .06, hash(who + 8.)) * (.55 + .6 * hash(who + 4.));
    color = mix(color * (1. - .45 * smoothstep(1.35, 1., best)), tone * (.75 + fine * .5), in_);
    height = mix(height, .35 + .55 * sqrt(max(0., 1. - best * best)) + fine * .12, in_);
  }
  // Fossils: ammonites, and the plus signs of a lost civilization
  {
    vec2 q = p * 4.3, c = floor(q), d = q - c - .3 - .4 * hash2(c + 60.);
    if (hash(c + 71.) < fossils * .55 && p.y > .2) {
      d *= turn(hash(c + 3.) * 6.) / (.13 + .07 * hash(c + 6.));
      float shape;
      if (hash(c + 12.) < .5) shape = step(min(abs(d.x), abs(d.y)), .3) * step(max(abs(d.x), abs(d.y)), .95);
      else {
        float r = length(d), a = atan(d.y, d.x);
        float turns = fract(log(r + .001) * 1.35 - a / 6.283);
        float ribs = .8 + .2 * sin(a * 26.);
        shape = smoothstep(1., .92, r) * smoothstep(.0, .25, turns) * smoothstep(1., .7, turns) * ribs;
      }
      color = mix(color, clay * .55 + vec3(.36, .33, .27), shape * .8);
      height += shape * .45;
    }
  }
  // Crystals, in clusters: six-sided prisms seen through, lit from their root
  vec3 light = vec3(0.);
  float glass = 0.;
  {
    vec2 q = p * 2.7, cell = floor(q);
    for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) {
      vec2 c = cell + vec2(float(x), float(y));
      float deep = smoothstep(.25, 2.4, c.y / 2.7);
      if (hash(c + 40.) > gems * (.2 + .75 * deep)) continue;
      vec2 o = q - c - .25 - .5 * hash2(c + 41.);
      float base = hash(c + 42.) * 6.28;
      vec3 tint = mix(gem, moss, .3 * hash(c + 47.));
      // The rock around it takes its light
      float far = dot(o, o);
      light += tint * (.2 * exp(-far * 9.) + .3 * exp(-far * 55.)) * (.5 + height);
      for (int k = 0; k < 8; k++) {
        float f = float(k), h = hash(c + f * 3.1 + 50.);
        // The long ones in the middle, behind; the short ones around, in front
        float side = (mod(f, 2.) < .5 ? 1. : -1.) * floor((f + 1.) * .5);
        vec2 d = turn(base + side * .27 + (h - .5) * .22) * (o - (hash2(c + f + 60.) - .5) * .05);
        float len = (.46 - .045 * f) * (.75 + .5 * h), wide = .034 + .026 * hash(c + f + 9.);
        float tip = wide * (1.5 + h), body = len - tip;
        float slant = (h - .5) * wide;
        // Pointed end, a little off its axis
        float w = d.y < body ? wide * (.82 + .18 * d.y / body) : wide * (len - d.y) / tip;
        float x_ = d.x - slant * smoothstep(body, len, d.y);
        float in_ = smoothstep(0., .005, w - abs(x_)) * smoothstep(-.02, .01, d.y);
        if (in_ <= 0.) continue;
        float u = x_ / max(w, .001), up = clamp(d.y / len, 0., 1.);
        // Three visible faces, cut again at the point
        float face = u < -.38 ? .3 : u < .3 ? .72 : 1.;
        if (d.y > body) face = u < -.1 ? .55 : 1.15;
        float ridge = smoothstep(.1, 0., abs(u + .38)) + smoothstep(.1, 0., abs(u - .3));
        ridge *= step(d.y, body);
        float cut = smoothstep(.007, 0., abs(d.y - body + abs(u) * wide * .5));
        float rim = smoothstep(.72, 1., abs(u));
        // What is inside: veils, growth lines, and the light that climbs from the root
        float veil = fbm(vec2(d.x * 38., d.y * 9.) + c * 5. + f);
        float lines = .5 + .5 * sin(d.y * 210. + veil * 9.);
        float core = exp(-u * u * 2.6) * (1.25 - up);
        vec3 pale = mix(tint, vec3(1.), .55);
        vec3 inner = tint * (.16 + .5 * face * (.45 + .75 * veil)) + tint * core * .55 + tint * lines * .05;
        vec3 edge_ = pale * (rim * .5 + ridge * .4 + cut * .55 + smoothstep(.8, 1., up) * .35);
        // The rock and the crystals behind stay visible through it
        float solid = in_ * (.34 + .26 * (1. - up) + .25 * rim);
        color = mix(color, inner * .75 + edge_ * .6, solid);
        light = mix(light, light * .5 + inner * .42 + edge_ * .5, in_);
        height = mix(height, .62 + u * .3 + .1 * face, in_);
        glass = max(glass, in_ * (.55 + .45 * face));
      }
    }
  }
  if (glowing > .5) gl_FragColor = vec4(light, glass);
  else gl_FragColor = vec4(color, clamp(height, 0., 1.));
}`.replaceAll('DEPTH_', DEPTH.toFixed(1));

const LIGHT = `
precision highp float;
uniform vec2 res, tex, ptr;
uniform sampler2D ground, glow;
uniform float scroll, screen, dpr, t, day, lamp, lampSize, relief, awake, fluo;
uniform vec4 waves[5]; // x, y, age, power
void main() {
  vec2 s = vec2(gl_FragCoord.x, res.y - gl_FragCoord.y);
  vec2 q = s;
  float lit = 0.;
  for (int i = 0; i < 5; i++) {
    vec2 d = s - waves[i].xy;
    float l = length(d) + .01, g = (l - waves[i].z * 900. * dpr) / (80. * dpr);
    float w = exp(-g * g) * max(0., 1. - waves[i].z / 1.5) * waves[i].w;
    q -= d / l * w * 26. * dpr * sin(g * 2.2);
    lit += w;
  }
  vec2 uv = vec2(q.x / res.x, (q.y / screen + scroll) / ${DEPTH.toFixed(1)});
  vec4 here = texture2D(ground, uv);
  vec2 e = 1.4 / tex;
  float dx = texture2D(ground, uv + vec2(e.x, 0.)).a - texture2D(ground, uv - vec2(e.x, 0.)).a;
  float dy = texture2D(ground, uv + vec2(0., e.y)).a - texture2D(ground, uv - vec2(0., e.y)).a;
  vec3 n = normalize(vec3(-dx * 5. * relief, -dy * 5. * relief, 1.));
  vec3 sun = normalize(vec3(-.45, -.75, .6));
  vec3 d = vec3(ptr - s, 95. * dpr);
  float far = length(d.xy) / (lampSize * dpr);
  vec3 toLamp = normalize(d);
  float flame = lamp * exp(-far * far * 1.6) * (1. + .05 * sin(t * 11.) + .04 * sin(t * 17.3));
  float torch = max(0., dot(n, toLamp)) * flame;
  float shine = pow(max(0., dot(reflect(-toLamp, n), vec3(0., 0., 1.))), 22.) * flame;
  vec3 c = here.rgb * (max(0., dot(n, sun)) * (.25 + day * 1.5) + .1 + day * .25);
  c += here.rgb * vec3(1.35, 1.08, .78) * torch * 1.9 + vec3(1., .85, .6) * shine * .16 * here.a;
  vec4 crystal = texture2D(glow, uv);
  if (crystal.a > .01) {
    // Seen through: the ground behind is bent by the faces, with a slight split of its colors
    vec2 bend = n.xy * vec2(1., res.x / screen / 3.2) * .02;
    vec3 behind = vec3(texture2D(ground, uv + bend).r, texture2D(ground, uv + bend * 1.25).g, texture2D(ground, uv + bend * 1.5).b);
    c = mix(c, c * .6 + behind * crystal.rgb * 1.6, crystal.a * .6);
    // A reflection slides along the faces with the lamp
    float glint = pow(max(0., sin(dot(s - ptr, vec2(.011, .017)) / dpr + n.x * 5. + t * .5)), 18.);
    c += mix(crystal.rgb, vec3(1.), .5) * glint * crystal.a * (.1 + flame * .5);
  }
  // Fluorescent: they shine on their own, brighter near the lamp
  float pulse = .78 + .22 * sin(t * 1.4 + uv.x * 23. + uv.y * 31.);
  c += crystal.rgb * (.8 + .5 * awake + flame * .5 + lit * 1.4) * pulse * fluo;
  // Too bright, a color would turn into another one: keep its hue
  float top = max(c.r, max(c.g, c.b));
  if (top > .75) c = mix(c * (1. - .25 * exp((.75 - top) * 2.2)) / top, vec3(1.), min(.35, (top - .75) * .1));
  c *= 1. - .35 * smoothstep(.35, 1.1, length(s / res - .5) * 1.25);
  gl_FragColor = vec4(c, 1.);
}`;

function createGround(canvas) {
  const gl = canvas.getContext('webgl', { alpha: false, antialias: false, depth: false });
  if (!gl) return null;
  const paint = glProgram(gl, SCREEN, GROUND),
    show = glProgram(gl, SCREEN, LIGHT);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  const layers = [0, 1].map(unit => {
    const texture = gl.createTexture();
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, texture);
    for (const [name, value] of [
      ['WRAP_S', 'CLAMP_TO_EDGE'],
      ['WRAP_T', 'CLAMP_TO_EDGE'],
      ['MIN_FILTER', 'LINEAR'],
      ['MAG_FILTER', 'LINEAR'],
    ])
      gl.texParameteri(gl.TEXTURE_2D, gl[`TEXTURE_${name}`], gl[value]);
    return { unit, texture, frame: gl.createFramebuffer() };
  });
  const limit = Math.min(4096, gl.getParameter(gl.MAX_TEXTURE_SIZE));
  let painted = '',
    size = [1, 1];

  return {
    draw(s) {
      if (s.key !== painted) {
        painted = s.key;
        const scale = Math.min(1, limit / canvas.width, limit / (canvas.height * DEPTH));
        size = [canvas.width, canvas.height * DEPTH].map(v => Math.floor(v * scale));
        paint.use();
        for (const [name, value] of Object.entries(s.paint)) paint.set(name, ...[value].flat());
        paint.set('size', ...size);
        paint.set('screen', canvas.height * scale);
        for (const { unit, texture, frame } of layers) {
          gl.activeTexture(gl.TEXTURE0 + unit);
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, ...size, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
          gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
          gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
          gl.viewport(0, 0, ...size);
          paint.set('glowing', unit);
          gl.drawArrays(gl.TRIANGLES, 0, 3);
        }
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      }
      gl.viewport(0, 0, canvas.width, canvas.height);
      show.use();
      show.sampler('ground', 0);
      show.sampler('glow', 1);
      show.set('res', canvas.width, canvas.height);
      show.set('screen', canvas.height);
      show.set('tex', ...size);
      for (const [name, value] of Object.entries(s.light))
        if (value.length === 20) show.set(`${name}[0]`, value);
        else show.set(name, ...[value].flat());
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    free: () => gl.getExtension('WEBGL_lose_context')?.loseContext(),
  };
}

/**
 * @param {object} settings see crazySettings/earth.js, read at every frame
 * @returns {() => void} removes everything that was added
 */
export function startEarthEffects(settings) {
  const clay = (l, a = 1, s = 45) => `hsl(${settings.clay} ${s}% ${l}% / ${a})`;
  const moss = (l, a = 1) => `hsl(${settings.moss} 62% ${l}% / ${a})`;
  const gem = (l, a = 1) => `hsl(${settings.gem} 85% ${l}% / ${a})`;

  const waves = [],
    bits = [],
    cracks = [],
    dust = [],
    sprouts = [];
  let ground = null,
    shake = 0,
    awake = 0,
    boost = 0,
    scroll = 0,
    speed = 0,
    lampAt = null;

  // ----- The heap of soil at the bottom of the window -----
  const STEP = 5;
  let heap = new Float32Array(1),
    plants = [],
    floor = 0;
  const soilAt = x => heap[Math.max(0, Math.min(heap.length - 1, Math.round(x / STEP)))];
  const pour = (x, amount) => {
    const i = Math.round(x / STEP);
    if (!settings.heap || i < 1 || i > heap.length - 2) return;
    heap[i] += amount;
    heap[i - 1] += amount * 0.6;
    heap[i + 1] += amount * 0.6;
    if (random() < 0.05 * settings.plants && plants.length < 90) grow(x);
  };
  const grow = x =>
    plants.push({
      x,
      age: 0,
      life: between(14, 40),
      kind: (random() * 4) | 0,
      s: between(0.7, 1.3),
      lean: between(-0.3, 0.3),
    });

  // ----- Stones, clods and gems -----
  const stone = (x, y, vx, vy, extra = {}) => {
    if (bits.length > 340) return;
    const n = 5 + ((random() * 3) | 0),
      isGem = extra.gem ?? random() < 0.12;
    bits.push({
      x,
      y,
      vx,
      vy,
      a: random() * 6.28,
      spin: between(-9, 9),
      r: between(2, 6.5),
      hits: 0,
      points: Array.from({ length: n }, (_, i) => [
        (i / n) * 6.283 + between(-0.25, 0.25),
        between(0.7, 1.15),
      ]),
      isGem,
      color: isGem ? gem(between(48, 66), 0.62) : clay(between(22, 48), 1, between(18, 50)),
      light: isGem ? gem(88) : clay(62, 1, 35),
      ...extra,
    });
  };
  const puff = (x, y, n, power = 1) => {
    for (let i = 0; i < n && dust.length < 160; i++)
      dust.push({
        x,
        y,
        vx: between(-70, 70) * power,
        vy: between(-55, 5) * power,
        r: between(5, 13),
        life: 1,
        decay: between(0.8, 1.6),
      });
  };
  const crack = (x, y, power) => {
    const lines = [];
    const run = (px, py, angle, length, width) => {
      const line = { width, points: [[px, py]] };
      lines.push(line);
      while (length > 0) {
        const step = between(6, 17);
        angle += between(-0.65, 0.65);
        px += Math.cos(angle) * step;
        py += Math.sin(angle) * step;
        line.points.push([px, py]);
        length -= step;
        if (width > 1.2 && random() < 0.22)
          run(
            px,
            py,
            angle + (random() < 0.5 ? 1 : -1) * between(0.5, 1.1),
            length * 0.55,
            width * 0.55
          );
      }
    };
    const n = 5 + ((random() * 3) | 0),
      from = random() * 6.28;
    for (let i = 0; i < n; i++)
      run(
        x,
        y,
        from + (i / n) * 6.283 + between(-0.3, 0.3),
        between(55, 130) * Math.sqrt(power),
        3.4
      );
    cracks.push({ age: 0, lines });
    if (cracks.length > 9) cracks.shift();
  };
  const quake = (x, y, power = 1) => {
    const strength = power * settings.quake;
    waves.push({ x, y, age: 0, power: Math.min(2.2, strength) });
    if (waves.length > 5) waves.shift();
    shake = Math.min(16, shake + strength * 6);
    boost = Math.min(1, boost + 0.5 * power);
    if (settings.cracks) crack(x, y, power * settings.cracks);
    const n = Math.round(16 * power * settings.debris);
    for (let i = 0; i < n; i++) {
      const a = between(-2.9, -0.24),
        v = between(130, 460) * Math.sqrt(power);
      stone(x, y, Math.cos(a) * v, Math.sin(a) * v);
    }
    puff(x, y, Math.round(9 * power * settings.debris));
  };

  // ----- The mole -----
  const mole = { state: 'away', wait: 4, x: 0, up: 0, hit: 0 };
  const moveMole = (dt, t) => {
    if (!settings.mole || !settings.heap) {
      mole.up = 0;
      return;
    }
    mole.wait -= dt * (mole.state === 'away' ? settings.mole : 1);
    mole.hit = Math.max(0, mole.hit - dt);
    if (mole.state === 'away' && mole.wait < 0) {
      do mole.x = between(60, kit.w - 60);
      while (kit.pointer && kit.w > 500 && Math.abs(kit.pointer.x - mole.x) < 90);
      mole.state = 'here';
      mole.wait = between(3.5, 8);
      for (let i = 0; i < 9; i++)
        stone(
          mole.x + between(-14, 14),
          floor - soilAt(mole.x) - 3,
          between(-110, 110),
          between(-260, -90),
          { gem: false, r: between(1.5, 4) }
        );
      puff(mole.x, floor - 8, 6, 0.6);
    } else if (mole.state === 'here' && mole.wait < 0) {
      mole.state = 'away';
      mole.wait = between(7, 15);
    }
    mole.up +=
      ((mole.state === 'here' ? 1 : 0) - mole.up) *
      Math.min(1, dt * (mole.state === 'here' ? 9 : 14));
    if (mole.up < 0.02) return;
    const { g } = kit;
    const y = floor - soilAt(mole.x) + 26 - mole.up * 38 + Math.sin(t * 3) * 0.8;
    const look = kit.pointer
      ? Math.max(-1, Math.min(1, (kit.pointer.x - mole.x) / 260))
      : Math.sin(t);
    g.save();
    g.beginPath();
    g.rect(mole.x - 50, 0, 100, floor - soilAt(mole.x) + 5);
    g.clip();
    g.translate(mole.x, y);
    g.scale(1 + mole.hit * 0.5, 1 - mole.hit * 0.5);
    g.fillStyle = '#3a2f33';
    g.beginPath();
    g.ellipse(0, 12, 17, 26, 0, 0, 6.283);
    g.fill();
    g.fillStyle = '#54464a';
    g.beginPath();
    g.ellipse(look * 3, 8, 11, 15, 0, 0, 6.283);
    g.fill();
    // Paws
    g.fillStyle = '#e9a0a0';
    for (const side of [-1, 1]) {
      g.beginPath();
      g.ellipse(side * 16, 14 + Math.sin(t * 7 + side) * 1.5, 6, 4.4, side * 0.5, 0, 6.283);
      g.fill();
    }
    // Glasses, since it cannot see a thing
    g.strokeStyle = '#ffd98a';
    g.lineWidth = 1.4;
    g.fillStyle = '#fff9';
    for (const side of [-1, 1]) {
      g.beginPath();
      g.arc(look * 4 + side * 5.4, -2, 4.4, 0, 6.283);
      g.fill();
      g.stroke();
      g.save();
      g.fillStyle = '#1b1414';
      g.beginPath();
      if (mole.hit > 0) g.rect(look * 4 + side * 5.4 - 3, -2.6, 6, 1.4);
      else g.arc(look * 6 + side * 5.4, -1.6, 1.7, 0, 6.283);
      g.fill();
      g.restore();
    }
    g.fillStyle = '#ff9d9d';
    g.beginPath();
    g.ellipse(look * 7, 5, 4, 3, 0, 0, 6.283);
    g.fill();
    g.strokeStyle = '#fff6';
    g.lineWidth = 0.8;
    g.beginPath();
    for (const side of [-1, 1])
      for (const dy of [-1.5, 1, 3.5]) {
        g.moveTo(look * 7 + side * 5, 6);
        g.lineTo(look * 7 + side * 15, 5 + dy * 1.7);
      }
    g.stroke();
    g.restore();
  };

  // ----- Everything collapses, then grows back -----
  let falling = false;
  const collapse = () => {
    if (falling) return;
    falling = true;
    quake(kit.w / 2, kit.h / 3, 2.4);
    const pieces = document.querySelectorAll(
      '#app header, #app footer, #app .app-rail nav button, #app .app-rail > *:not(nav), #app tbody tr.group, #app thead, #app main .bg-card'
    );
    let longest = 0;
    for (const piece of pieces) {
      const delay = between(0, 650),
        spin = between(-40, 40),
        drop = kit.h * 1.25;
      longest = Math.max(longest, delay);
      piece.animate(
        [
          { transform: 'none', easing: 'cubic-bezier(.6,0,1,.6)' },
          {
            transform: `translate(${between(-60, 60)}px, ${drop}px) rotate(${spin}deg)`,
            offset: 0.34,
          },
          {
            transform: `translate(0, ${drop}px)`,
            offset: 0.6,
            easing: 'cubic-bezier(.15,1.25,.35,1)',
          },
          { transform: 'none' },
        ],
        { duration: 3400, delay, fill: 'backwards' }
      );
    }
    for (const at of [500, 900, 1300])
      setTimeout(() => {
        if (kit.stopped) return;
        shake = 14;
        for (let i = 0; i < 26; i++)
          stone(random() * kit.w, -20, between(-40, 40), between(0, 260));
        puff(random() * kit.w, floor, 14, 2);
      }, at);
    setTimeout(() => (falling = false), 3500 + longest);
  };

  // The button is a geode: its two halves of rock slide apart and show the stone cut in slices.
  // From the edge to the heart: crust, bands of agate, then crystals around a hollow full of light
  const geode = button => {
    const box = document.createElement('span');
    box.className = 'ce-geode';
    const w = button.offsetWidth,
      h = button.offsetHeight,
      scale = Math.min(2, devicePixelRatio || 1);
    const hue = button.classList.contains('bg-destructive') ? 352 : settings.gem;
    const tint = (l, a = 1, s = 85, shift = 0) => `hsl(${hue + shift} ${s}% ${l}% / ${a})`;
    const canvas = document.createElement('canvas');
    canvas.width = w * scale;
    canvas.height = h * scale;
    const g = canvas.getContext('2d');
    g.scale(scale, scale);
    g.lineJoin = 'round';

    // A wobbly outline, always further inside: thicker at both ends, like a cut stone
    const waves = Array.from({ length: 4 }, (_, i) => [
      between(0.4, 1) / (i + 1),
      2 + i * 2 + ((random() * 2) | 0),
      random() * 6.28,
    ]);
    const shut = 1 - settings.open * 2,
      thin = Math.min(w, h) / 2;
    const ring = (depth, rough = 1) => {
      const points = [];
      for (let i = 0; i < 72; i++) {
        const a = (i / 72) * 6.283,
          c = Math.cos(a),
          s = Math.sin(a),
          wave = waves.reduce((sum, [size, n, from]) => sum + size * Math.sin(a * n + from), 0);
        const inset = depth * thin + wave * rough * thin * 0.07;
        const rx = Math.max(
            1,
            w / 2 - inset - Math.min(w * 0.16, thin) * shut * Math.min(1, depth * 5)
          ),
          ry = Math.max(1, h / 2 - inset);
        points.push([
          w / 2 + Math.sign(c) * Math.abs(c) ** 0.4 * rx,
          h / 2 + Math.sign(s) * Math.abs(s) ** 0.4 * ry,
        ]);
      }
      return points;
    };
    const trace = points => {
      g.beginPath();
      for (const point of points) g.lineTo(...point);
      g.closePath();
    };

    // Crust, then agate: thin bands, milky or deep, seen through
    const crust = 0.05 + shut * 0.12;
    const bands = [
      [0, clay(12)],
      [crust * 0.5, clay(34, 1, 30)],
      [crust, tint(90, 1, 45)],
      [crust + 0.05, tint(40, 1, 70)],
      [crust + 0.11, tint(74, 1, 65, 12)],
      [crust + 0.15, tint(26, 1, 80)],
      [crust + 0.2, tint(94, 1, 50)],
      [crust + 0.23, tint(18, 1, 90)],
    ];
    for (const [depth, color] of bands) {
      trace(depth ? ring(depth) : ring(-0.4, 0));
      g.fillStyle = color;
      g.fill();
    }
    const heart = ring(crust + 0.23);
    g.save();
    trace(heart);
    g.clip();
    const light = g.createRadialGradient(0, 0, 0, 0, 0, 1);
    light.addColorStop(0, tint(48, 0.95, 100));
    light.addColorStop(0.55, tint(28, 0.9, 95));
    light.addColorStop(1, tint(9, 1, 90));
    g.save();
    g.translate(w / 2, h / 2);
    g.scale(w / 2, h / 2);
    g.fillStyle = light;
    g.fillRect(-1, -1, 2, 2);
    g.restore();

    // Crystals grow from the wall to the hollow, the longest first
    const wall = ring(crust + 0.2);
    const around = [];
    let total = 0;
    for (let i = 0; i < wall.length; i++) {
      const [x, y] = wall[i],
        [nx, ny] = wall[(i + 1) % wall.length];
      around.push([total, x, y, nx, ny]);
      total += Math.hypot(nx - x, ny - y);
    }
    const n = Math.round(settings.facets * Math.min(3, Math.max(0.45, total / 190)));
    const points = Array.from({ length: n }, (_, i) => {
      const at = ((i + random() * 0.8) / n) * total,
        [from, x0, y0, x1, y1] = around.findLast(([start]) => start <= at),
        side = Math.hypot(x1 - x0, y1 - y0) || 1,
        k = (at - from) / side;
      return {
        x: x0 + (x1 - x0) * k,
        y: y0 + (y1 - y0) * k,
        long: thin * between(0.3, 0.85),
        wide: Math.min(4.6, thin * between(0.1, 0.24)) + 0.8,
      };
    }).sort((p, q) => q.long - p.long);
    const tips = [];
    for (const p of points) {
      const { long, wide } = p,
        neck = long - wide * 1.7,
        l = between(24, 42);
      g.save();
      g.translate(p.x, p.y);
      // Along x: toward the middle line of the hollow
      const goal = Math.max(thin, Math.min(w - thin, p.x));
      g.rotate(Math.atan2(h / 2 - p.y, goal - p.x) + between(-0.5, 0.5));
      const shine = (a, b) => {
        const color = g.createLinearGradient(0, 0, long, 0);
        color.addColorStop(0, a);
        color.addColorStop(1, b);
        return color;
      };
      const facet = (fill, ...corners) => {
        g.beginPath();
        for (const corner of corners) g.lineTo(...corner);
        g.closePath();
        g.fillStyle = fill;
        g.fill();
      };
      const off = wide * 0.25;
      facet(
        shine(tint(l - 26, 0.9), tint(l - 6, 0.55)),
        [0, -wide],
        [neck, -wide],
        [long, off],
        [neck, -off],
        [0, -off]
      );
      facet(
        shine(tint(l - 8, 0.85), tint(l + 20, 0.5)),
        [0, -off],
        [neck, -off],
        [long, off],
        [neck, wide * 0.6],
        [0, wide * 0.6]
      );
      facet(
        shine(tint(l + 6, 0.9), tint(l + 34, 0.7)),
        [0, wide * 0.6],
        [neck, wide * 0.6],
        [long, off],
        [neck, wide],
        [0, wide]
      );
      g.strokeStyle = tint(90, 0.75);
      g.lineWidth = 0.5;
      g.beginPath();
      g.moveTo(0, -off);
      g.lineTo(neck, -off);
      g.lineTo(long, off);
      g.lineTo(neck, wide * 0.6);
      g.lineTo(0, wide * 0.6);
      g.stroke();
      const m = g.getTransform();
      tips.push([(m.a * long + m.e) / scale, (m.b * long + m.f) / scale]);
      g.restore();
    }
    g.restore();
    // The hollow is darker where the text is
    const hollow = g.createRadialGradient(0, 0, 0, 0, 0, 1);
    hollow.addColorStop(0, tint(10, 0.62, 90));
    hollow.addColorStop(0.6, tint(10, 0.4, 90));
    hollow.addColorStop(1, tint(10, 0, 90));
    g.save();
    g.translate(w / 2, h / 2);
    g.scale(w * 0.52, thin * 0.8);
    g.fillStyle = hollow;
    g.fillRect(-1, -1, 2, 2);
    g.restore();
    // Polished: one reflection across the whole slice
    const polish = g.createLinearGradient(0, 0, w * 0.4, h);
    polish.addColorStop(0, '#fff5');
    polish.addColorStop(0.45, '#fff0');
    g.fillStyle = polish;
    g.fillRect(0, 0, w, h);

    const stars = Array.from({ length: Math.min(7, 2 + Math.round(w / 34)) }, () => {
      const [x, y] = tips[(random() * tips.length) | 0];
      return `<i style="left:${x.toFixed(1)}px;top:${y.toFixed(1)}px;animation-delay:${between(-1.8, 0).toFixed(2)}s"></i>`;
    });
    const jag = Array.from({ length: 9 }, () => between(-5, 5));
    const cut = (shift, from) =>
      jag.map((v, i) => `calc(${from} + ${v + shift}px) ${(i / 8) * 100}%`);
    box.innerHTML = `${stars.join('')}<b style="clip-path:polygon(0 0,${cut(-5, '100%').join()},0 100%)"></b><b style="clip-path:polygon(100% 0,100% 100%,${cut(5, '0px').reverse().join()})"></b>`;
    box.prepend(canvas);
    return box;
  };

  // ----- Fireflies: they wander, blink, come to look at the pointer and flee the clicks -----
  const flies = [];
  const halos = new Map();
  /** A small light, painted once for each hue. */
  const halo = hue => {
    if (halos.has(hue)) return halos.get(hue);
    if (halos.size > 8) halos.clear();
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 64;
    const brush = canvas.getContext('2d'),
      glow = brush.createRadialGradient(32, 32, 0, 32, 32, 32);
    glow.addColorStop(0, `hsl(${hue} 100% 94%)`);
    glow.addColorStop(0.09, `hsl(${hue} 100% 78%)`);
    glow.addColorStop(0.2, `hsl(${hue} 100% 58% / 0.42)`);
    glow.addColorStop(0.5, `hsl(${hue} 100% 50% / 0.1)`);
    glow.addColorStop(1, `hsl(${hue} 100% 50% / 0)`);
    brush.fillStyle = glow;
    brush.fillRect(0, 0, 64, 64);
    halos.set(hue, canvas);
    return canvas;
  };
  const drawFlies = (dt, t, dim) => {
    const { g, w, pointer } = kit;
    while (flies.length < settings.flies)
      flies.push({
        x: random() * w,
        y: random() * floor,
        vx: 0,
        vy: 0,
        a: random() * 6.28,
        seed: random() * 60,
        size: between(0.65, 1.35),
      });
    flies.length = settings.flies;
    if (!flies.length) return;
    const light = halo(settings.flyHue);
    g.save();
    g.globalCompositeOperation = 'lighter';
    for (const p of flies) {
      p.a += (Math.sin(t * 0.9 + p.seed) + Math.sin(t * 2.3 + p.seed * 3)) * 1.7 * dt;
      p.vx += (Math.cos(p.a) * 34 - p.vx) * Math.min(1, dt * 1.8);
      p.vy += (Math.sin(p.a) * 24 - p.vy) * Math.min(1, dt * 1.8);
      if (pointer) {
        const dx = pointer.x - p.x,
          dy = pointer.y - p.y,
          d = Math.hypot(dx, dy) + 1;
        // Curious, but not too close: the text under the pointer stays readable
        const pull = d < 70 ? -260 : d < 260 ? 46 : 0;
        p.vx += (dx / d) * pull * dt;
        p.vy += (dy / d) * pull * dt;
      }
      for (const v of waves) {
        const dx = p.x - v.x,
          dy = p.y - v.y,
          d = Math.hypot(dx, dy) + 1;
        if (v.age < 0.3 && d < 320) {
          p.vx += (dx / d) * 2600 * dt * v.power;
          p.vy += (dy / d) * 2600 * dt * v.power;
        }
      }
      p.x += p.vx * dt;
      if (p.x < -20) p.x = w + 20;
      if (p.x > w + 20) p.x = -20;
      p.y += p.vy * dt;
      if (p.y < 20) p.a = 1.57;
      if (p.y > floor - 16) p.a = -1.57;
      p.y = Math.max(-10, Math.min(floor, p.y));
      // Each at its own pace, with a dark pause
      const beat = Math.max(0, Math.sin(t * (0.9 + (p.seed % 1)) + p.seed)) ** 0.7;
      const size = 46 * p.size * settings.flyGlow;
      g.globalAlpha = dim * (0.12 + 0.88 * beat);
      g.drawImage(light, p.x - size / 2, p.y - size / 2, size, size);
    }
    g.restore();
  };

  let walked = null;
  const kit = startKit({
    id: 'ce',
    lean: () => settings.lean,
    inside: geode,
    onPress(x, y, target) {
      if (mole.up > 0.5 && Math.abs(x - mole.x) < 34 && y > floor - 90) {
        mole.hit = 0.6;
        mole.wait = 0.45;
        for (let i = 0; i < 12; i++)
          stone(mole.x, floor - 40, between(-200, 200), between(-380, -160), { gem: true });
      }
      quake(x, y, target.closest?.('button') ? 1 : 0.6);
    },
    onMove(x, y) {
      if (!settings.sprouts) return;
      if (walked && Math.hypot(x - walked.x, y - walked.y) < 42 / settings.sprouts) return;
      walked = { x, y };
      if (sprouts.length < 60)
        sprouts.push({
          x: x + between(-7, 7),
          y: y + 15,
          age: 0,
          s: between(0.7, 1.25),
          lean: between(-0.5, 0.5),
          bloom: random() < 0.25,
        });
    },
    onType(box) {
      for (let i = 0; i < 4 * settings.debris; i++)
        stone(box.left + random() * box.width, box.bottom, between(-60, 60), between(-150, -30), {
          r: between(1.5, 3.5),
        });
    },
    onWhole(box) {
      const x = box.x + box.width / 2,
        y = box.y + box.height / 2;
      quake(x, y, 1.3);
      for (let i = 0; i < 34; i++)
        stone(x, y, between(-240, 240), between(-620, -200), { gem: true });
    },
    onUpload(box, rate) {
      if (random() < settings.traffic * Math.min(0.22, 0.03 + rate / 7000))
        stone(box.x + random() * box.width, box.bottom - 4, between(-50, 50), between(-90, 0), {
          r: between(1.8, 4.2),
          gem: random() < 0.35,
        });
    },
    onLogo: collapse,
    onView() {
      shake = Math.min(16, shake + 9 * settings.quake);
      for (let i = 0; i < 34 * settings.debris; i++)
        stone(random() * kit.w, 34, between(-30, 30), between(0, 220), { r: between(2, 7) });
      for (let i = 0; i < 8; i++) puff(random() * kit.w, 40, 3);
    },
    onResize() {
      heap = new Float32Array(Math.ceil(kit.w / STEP) + 1);
      plants = [];
      // Some soil and a few plants to begin with
      for (let i = 0; i < heap.length; i++)
        heap[i] =
          settings.heap * (0.24 + 0.1 * Math.sin(i * 0.045) + 0.08 * Math.sin(i * 0.11 + 2)) +
          random();
      for (let x = 30; settings.plants && x < kit.w; x += between(40, 190)) grow(x);
    },
    draw(k, dt, t) {
      const { g, w, h, dpr } = k;
      k.styles({
        clay: settings.clay,
        moss: settings.moss,
        gem: settings.gem,
        panel: `${settings.panel}%`,
        texture: texture(settings.grain),
        facets: FACETS,
        block: `${settings.block}px`,
        grow: settings.grow,
      });
      const still = k.still();
      floor = k.floor = groundLevel() ?? h;
      if (falling || shake > 0.2) floor = Math.min(h - 28, Math.max(h - 60, floor));
      const dim = k.dialog() ? 0.25 : 1;

      // ----- The ground behind -----
      const goal = (Math.min(3, k.view) / 3) * (DEPTH - 1);
      if (still) scroll = goal;
      else {
        speed += ((goal - scroll) * 26 - speed * 8.5) * dt;
        scroll = Math.max(0, Math.min(DEPTH - 1, scroll + speed * dt));
      }
      boost = Math.max(0, boost - dt * 0.7);
      awake +=
        (Math.min(1, (k.lit ? 0.7 : 0) + k.rate * 0.4 + boost) - awake) * Math.min(1, dt * 6);
      const aim = k.pointer ?? {
        x: w * (0.5 + 0.3 * Math.sin(t * 0.3)),
        y: h * (0.5 + 0.3 * Math.cos(t * 0.23)),
      };
      lampAt ??= { ...aim };
      lampAt.x += (aim.x - lampAt.x) * Math.min(1, dt * 9);
      lampAt.y += (aim.y - lampAt.y) * Math.min(1, dt * 9);
      const list = new Float32Array(20);
      for (let i = 0; i < 5; i++) list.set([0, 0, 9, 0], i * 4);
      waves.forEach((v, i) => {
        v.age += dt;
        list.set([v.x * dpr, v.y * dpr, v.age, v.power], i * 4);
      });
      while (waves[0]?.age > 1.5) waves.shift();
      const paint = {
        layers: settings.layers,
        stones: settings.stones,
        gems: settings.gems,
        fossils: settings.fossils,
        clay: hsl(settings.clay, 0.5, 0.46),
        moss: hsl(settings.moss, 0.7, 0.5),
        gem: hsl(settings.gem, 0.85, 0.5),
      };
      ground?.draw({
        key: JSON.stringify(paint) + k.back.width + k.back.height,
        paint,
        light: {
          scroll,
          t,
          dpr,
          awake,
          ptr: [lampAt.x * dpr, lampAt.y * dpr],
          day: settings.day,
          lamp: settings.lamp,
          lampSize: settings.lampSize,
          relief: settings.relief,
          fluo: settings.fluo,
          waves: list,
        },
      });

      // ----- The tremor -----
      shake = still ? 0 : Math.max(0, shake - dt * (6 + shake * 3.4));
      k.app.style.translate =
        shake > 0.15 ? `${between(-1, 1) * shake}px ${between(-1, 1) * shake}px` : '';
      if (still) return;

      // ----- Cracks -----
      g.lineCap = g.lineJoin = 'round';
      for (let i = cracks.length - 1; i >= 0; i--) {
        const c = cracks[i];
        c.age += dt;
        if (c.age > 1.9) {
          cracks.splice(i, 1);
          continue;
        }
        const grown = Math.min(1, c.age / 0.16),
          close = Math.min(1, (1.9 - c.age) / 0.9);
        for (const [color, scale, shift] of [
          [clay(62, 0.55), 1.5, 1.3],
          ['#0b0604', 1.25, 0],
          [gem(66, 0.95 * close), 0.42, 0],
        ]) {
          g.strokeStyle = color;
          for (const line of c.lines) {
            const n = Math.max(2, Math.ceil(line.points.length * grown));
            g.lineWidth = Math.max(0.1, line.width * scale * close);
            g.beginPath();
            for (let j = 0; j < n && j < line.points.length; j++)
              g[j ? 'lineTo' : 'moveTo'](line.points[j][0] + shift, line.points[j][1] + shift);
            g.stroke();
          }
        }
      }

      // ----- Grass on the row under the pointer -----
      const row = k.rowBox();
      if (row && settings.grass) {
        k.row.grown = Math.min(1, (k.row.grown ?? 0) + dt * 2.6);
        g.save();
        g.transform(...row.matrix);
        for (const shade of [0, 1, 2]) {
          g.strokeStyle = moss(28 + shade * 13);
          g.lineWidth = 1.7;
          g.beginPath();
          for (let x = row.x + shade * 2.2, i = shade; x < row.x + row.w; x += 6.6, i++) {
            const near = k.pointer ? x - k.pointer.x : 999,
              rnd = Math.abs(Math.sin(i * 12.9898 + shade * 4) * 43758.5) % 1;
            const start = Math.max(0, Math.min(1, k.row.grown * 2.4 - Math.abs(near) / 700));
            const tall = (4 + rnd * 5) * Math.min(1, row.h / 32) * settings.grass * start;
            const push =
              (Math.sign(near) * 8 * Math.exp((-near * near) / 5000) +
                Math.sin(t * 2.2 + x * 0.02) * 2.4) *
              start;
            g.moveTo(x, row.y + 1);
            g.quadraticCurveTo(x, row.y - tall * 0.6, x + push, row.y - tall);
          }
          g.stroke();
        }
        g.restore();
      }

      // ----- Plants in the footsteps of the pointer -----
      for (let i = sprouts.length - 1; i >= 0; i--) {
        const p = sprouts[i];
        p.age += dt;
        if (p.age > 2.4) {
          sprouts.splice(i, 1);
          continue;
        }
        const up = Math.min(1, p.age * 3.2),
          left = Math.min(1, (2.4 - p.age) / 0.7);
        g.globalAlpha = left * dim;
        const tall = 13 * p.s * up;
        const tipX = p.x + p.lean * tall * 0.7 + Math.sin(t * 3 + p.x) * 1.4,
          tipY = p.y - tall;
        g.strokeStyle = moss(46);
        g.lineWidth = 1.6;
        g.beginPath();
        g.moveTo(p.x, p.y);
        g.quadraticCurveTo(p.x, p.y - tall * 0.6, tipX, tipY);
        g.stroke();
        for (const side of [-1, 1])
          leaf(g, tipX, tipY, side * 0.95 + p.lean - 1.57, 6 * p.s * up, moss(side > 0 ? 58 : 48));
        if (p.bloom) flower(g, tipX, tipY - 2, 2.6 * up * p.s, p.x);
      }
      g.globalAlpha = 1;

      // ----- The heap -----
      const cap = settings.heap;
      let total = 0;
      if (cap) {
        for (let i = 1; i < heap.length - 1; i++) {
          // Slides down when it is too steep
          for (const j of [i - 1, i + 1]) {
            const d = heap[i] - heap[j];
            if (d > 3.2) {
              heap[i] -= (d - 3.2) * 0.3;
              heap[j] += (d - 3.2) * 0.3;
            }
          }
          if (heap[i] > cap) heap[i] -= (heap[i] - cap) * Math.min(1, dt * 3);
          if (heap[i] > cap * 0.35) heap[i] -= dt * 0.05;
          total += heap[i];
        }
        // The pointer digs through it
        if (k.pointer && k.pointer.y > floor - 46) {
          const c = k.pointer.x / STEP;
          for (let i = Math.max(1, Math.floor(c - 8)); i < Math.min(heap.length - 1, c + 8); i++) {
            const move = heap[i] * Math.min(1, dt * 7) * (1 - Math.abs(i - c) / 9),
              to = Math.round(i + Math.sign(i - c || 1) * 6);
            heap[i] -= move;
            if (heap[to] !== undefined) heap[to] += move;
          }
        }
      }
      g.globalAlpha = dim;
      moveMole(dt, t);
      drawFlies(dt, t, dim);
      if (total > 1) {
        for (let i = plants.length - 1; i >= 0; i--) {
          const p = plants[i];
          p.age += dt * settings.plants;
          const base = soilAt(p.x);
          if (p.age > p.life || base < 1.2) {
            plants.splice(i, 1);
            continue;
          }
          const up = Math.min(1, p.age / 2.5) * Math.min(1, (p.life - p.age) / 1.5);
          plant(g, p, floor - base + 2, up, t);
        }
        g.beginPath();
        g.moveTo(0, floor);
        for (let i = 0; i < heap.length; i++) g.lineTo(i * STEP, floor - heap[i]);
        g.lineTo(w, floor);
        g.closePath();
        const fill = g.createLinearGradient(0, floor - cap, 0, floor);
        fill.addColorStop(0, clay(34));
        fill.addColorStop(1, clay(15));
        g.fillStyle = fill;
        g.fill();
        g.strokeStyle = moss(40, 0.9);
        g.lineWidth = 2.2;
        g.beginPath();
        let pen = false;
        for (let i = 0; i < heap.length; i++) {
          if (heap[i] > 1.5) g[pen ? 'lineTo' : 'moveTo'](i * STEP, floor - heap[i]);
          pen = heap[i] > 1.5;
        }
        g.stroke();
      }
      g.globalAlpha = 1;

      // ----- Dust, then stones -----
      for (let i = dust.length - 1; i >= 0; i--) {
        const p = dust[i];
        p.life -= p.decay * dt;
        if (p.life <= 0) {
          dust.splice(i, 1);
          continue;
        }
        p.x += p.vx * dt;
        p.y += p.vy * dt;
        p.vx *= 1 - dt * 2;
        p.r += dt * 24;
        g.fillStyle = clay(52, 0.13 * p.life, 30);
        g.beginPath();
        g.arc(p.x, p.y, p.r, 0, 6.283);
        g.fill();
      }
      for (let i = bits.length - 1; i >= 0; i--) {
        const p = bits[i];
        p.vy += 1150 * dt;
        p.x += p.vx * dt;
        p.y += p.vy * dt;
        p.a += p.spin * dt;
        const soil = floor - soilAt(p.x);
        if (p.y > soil - p.r * 0.6 && p.vy > 0) {
          p.y = soil - p.r * 0.6;
          p.vy *= -0.34;
          p.vx *= 0.6;
          p.spin *= 0.5;
          if (++p.hits > 2 || Math.abs(p.vy) < 60) {
            pour(p.x, p.r * 0.34);
            bits.splice(i, 1);
            continue;
          }
        }
        if (p.x < -30 || p.x > w + 30) {
          bits.splice(i, 1);
          continue;
        }
        g.save();
        g.translate(p.x, p.y);
        // Gems shine on their own, and are seen through
        if (p.isGem && settings.fluo) {
          const size = p.r * 7;
          g.globalCompositeOperation = 'lighter';
          g.globalAlpha = Math.min(1, 0.55 * settings.fluo);
          g.drawImage(halo(settings.gem), -size / 2, -size / 2, size, size);
          g.globalCompositeOperation = 'source-over';
          g.globalAlpha = 1;
        }
        g.rotate(p.a);
        g.beginPath();
        p.points.forEach(([a, r], j) =>
          g[j ? 'lineTo' : 'moveTo'](Math.cos(a) * r * p.r, Math.sin(a) * r * p.r)
        );
        g.closePath();
        g.fillStyle = p.color;
        g.fill();
        // One lit face
        g.beginPath();
        for (const [a, r] of p.points.slice(0, 3))
          g.lineTo(Math.cos(a) * r * p.r, Math.sin(a) * r * p.r);
        g.lineTo(0, 0);
        g.fillStyle = p.light;
        g.globalAlpha = 0.55;
        g.fill();
        g.restore();
      }
    },
  });

  const leaf = (g, x, y, angle, size, color) => {
    g.save();
    g.translate(x, y);
    g.rotate(angle);
    g.fillStyle = color;
    g.beginPath();
    g.moveTo(0, 0);
    g.quadraticCurveTo(size * 0.5, -size * 0.5, size, 0);
    g.quadraticCurveTo(size * 0.5, size * 0.5, 0, 0);
    g.fill();
    g.restore();
  };
  const flower = (g, x, y, r, seed) => {
    g.fillStyle = `hsl(${(seed * 47) % 360} 85% 74%)`;
    for (let i = 0; i < 5; i++) {
      g.beginPath();
      g.arc(x + Math.cos(i * 1.257) * r, y + Math.sin(i * 1.257) * r, r * 0.72, 0, 6.283);
      g.fill();
    }
    g.fillStyle = '#ffe07a';
    g.beginPath();
    g.arc(x, y, r * 0.55, 0, 6.283);
    g.fill();
  };
  const plant = (g, p, y, up, t) => {
    const sway = Math.sin(t * 1.7 + p.x * 0.05) * 1.8,
      s = p.s * up;
    if (p.kind === 0) {
      // Mushroom
      const tall = 13 * s;
      g.fillStyle = '#eadfca';
      g.fillRect(p.x - 2 * s, y - tall, 4 * s, tall);
      g.fillStyle = `hsl(${settings.clay - 16} 74% 50%)`;
      g.beginPath();
      g.ellipse(p.x, y - tall, 9 * s, 7 * s, 0, Math.PI, 0);
      g.fill();
      g.fillStyle = '#fff3df';
      for (const [dx, dy] of [
        [-4, 2],
        [1, 4.5],
        [4.6, 1.8],
      ]) {
        g.beginPath();
        g.arc(p.x + dx * s, y - tall - dy * s, 1.2 * s, 0, 6.283);
        g.fill();
      }
      return;
    }
    const tall = (p.kind === 3 ? 26 : 19) * s,
      x = p.x + p.lean * tall + sway;
    g.strokeStyle = moss(38);
    g.lineWidth = 1.8 * Math.max(0.4, s);
    g.beginPath();
    g.moveTo(p.x, y);
    g.quadraticCurveTo(p.x, y - tall * 0.6, x, y - tall);
    g.stroke();
    if (p.kind === 3)
      for (let i = 1; i < 7; i++)
        for (const side of [-1, 1])
          leaf(
            g,
            p.x + (x - p.x) * (i / 7) ** 2,
            y - (tall * i) / 7,
            -1.57 + side * 1.1,
            (11 - i) * s,
            moss(34 + i * 4)
          );
    else {
      leaf(g, (p.x + x) / 2, y - tall * 0.5, -0.4, 8 * s, moss(50));
      flower(g, x, y - tall, 3.4 * s, p.x);
    }
  };

  try {
    ground = createGround(kit.back);
  } catch (error) {
    console.warn('Crazy Earth: the background could not start:', error);
  }
  kit.start();

  const stop = () => {
    kit.stopped = true;
    kit.stop();
    kit.app.style.translate = '';
    ground?.free();
  };
  // The buttons of the settings panel
  return Object.assign(stop, {
    quake: () => quake(kit.w * 0.45, kit.h * 0.45, 2.2),
    collapse,
    mole: () => (mole.wait = 0),
  });
}
