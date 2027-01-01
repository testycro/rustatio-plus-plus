/**
 * Painted sceneries, for the Crazy themes whose picture is a landscape. What is costly is done only
 * once per window size, then kept by the browser, see crazyCache.js: mountains are computed in 3D by
 * a shader (`relief`), trees are drawn stroke by stroke on canvases (`layers`). Each frame then only
 * has to light, mist and mirror them.
 *
 * These pictures hold no color, so that the settings can change it at any time:
 * - relief: red is the light received, green the slope, blue the distance (1 is the sky), alpha what
 *   the theme wants
 * - layers: red is the light received, green and blue what the theme wants
 */
import { keep, recall } from './crazyCache.js';
import { glProgram } from './crazyKit.js';

/** Random numbers that are the same each time: a scenery painted again does not change. */
export function seeded(seed) {
  let a = seed;
  const random = () => {
    a = (a + 0x6d2b79f5) | 0;
    let v = Math.imul(a ^ (a >>> 15), 1 | a);
    v = (v + Math.imul(v ^ (v >>> 7), 61 | v)) ^ v;
    return ((v ^ (v >>> 14)) >>> 0) / 4294967296;
  };
  random.between = (from, to) => from + random() * (to - from);
  return random;
}

export function blank(width, height) {
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(width));
  canvas.height = Math.max(1, Math.round(height));
  return [canvas, canvas.getContext('2d')];
}

/** Layers are a little wider than the window, to slide behind one another. */
const MARGIN = 1.08;

/** Added before the fragment of the theme. */
const SCENE = `
uniform sampler2D grain, mists, relief, layer0, layer1, layer2, layer3;
uniform float ready;
float soft(vec2 p) {
  vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f);
  return texture2D(grain, (i + f + .5) / 256.).r;
}
// Several noises on top of one another, computed once
float cloudy(vec2 p) { return texture2D(mists, p / 16.).r; }
// A layer painted between two heights: light, two values of the theme, and what it covers
vec4 painted(sampler2D layer, vec2 p, vec2 span, float slide) {
  vec2 at = vec2((p.x * res.y / res.x - .5 + slide) / ${MARGIN} + .5, (p.y - span.x) / (span.y - span.x));
  if (at.y < 0. || at.y > 1.) return vec4(0.);
  vec4 v = texture2D(layer, at);
  return vec4(v.rgb / max(v.a, .004), v.a * ready);
}
// The relief under a point, and how much of the pixel it covers: its edges are smooth
vec4 carved(vec2 at, out float cover) {
  vec4 rock = texture2D(relief, at), inner = texture2D(relief, at - vec2(0., .0045));
  cover = ready * step(rock.b, .985);
  if (rock.b > inner.b + .03) { cover = ready * clamp((1. - rock.b) / (1. - inner.b), 0., 1.); rock = inner; }
  return rock;
}
// Hides the steps of the dark gradients
vec3 dither(vec3 c) { return c + (texture2D(grain, gl_FragCoord.xy / 256.).g - .5) / 170.; }
`;

/** The picture read by cloudy(): it repeats every 16 units. */
const MISTS = `
precision highp float;
uniform vec2 res;
float hash(vec2 p) { p = fract(p * vec2(.1031, .1030)); p += dot(p, p.yx + 33.33); return fract((p.x + p.y) * p.x); }
float noise(vec2 p, float around) {
  vec2 i = floor(p), f = fract(p); f = f * f * f * (f * (f * 6. - 15.) + 10.);
  vec4 c = mod(vec4(i, i + 1.), around);
  return mix(mix(hash(c.xy), hash(c.zy), f.x), mix(hash(c.xw), hash(c.zw), f.x), f.y);
}
void main() {
  vec2 p = gl_FragCoord.xy / res * 16.;
  float v = 0., a = .5, n = 1.;
  for (int i = 0; i < 5; i++) { v += a * noise(p * n + n * 3., 16. * n); n *= 2.; a *= .53; }
  gl_FragColor = vec4(vec3(v / 1.02), 1.);
}`;

/** Tools of the shaders that compute a relief. */
const RELIEF = `
precision highp float;
uniform vec2 res;
float hash(vec2 p) { p = fract(p * vec2(.1031, .1030)); p += dot(p, p.yx + 33.33); return fract((p.x + p.y) * p.x); }
// Noise and its slope
vec3 slopes(vec2 x) {
  vec2 i = floor(x), f = fract(x);
  vec2 u = f * f * f * (f * (f * 6. - 15.) + 10.), du = 30. * f * f * (f * (f - 2.) + 1.);
  float a = hash(i), b = hash(i + vec2(1., 0.)), c = hash(i + vec2(0., 1.)), d = hash(i + 1.);
  return vec3(a + (b - a) * u.x + (c - a) * u.y + (a - b - c + d) * u.x * u.y,
    du * (vec2(b - a, c - a) + (a - b - c + d) * u.yx));
}
float noise(vec2 p) { return slopes(p).x; }
// Eroded mountains: steep places receive fewer details
float eroded(vec2 p, int octaves) {
  float a = 0., b = 1.; vec2 d = vec2(0.);
  for (int i = 0; i < 10; i++) {
    if (i >= octaves) break;
    vec3 n = slopes(p); d += n.yz;
    a += b * n.x / (1. + dot(d, d)); b *= .5;
    p = mat2(1.6, 1.2, -1.2, 1.6) * p;
  }
  return a;
}
`;

const STRIPS = 48;
const later = action =>
  globalThis.requestIdleCallback
    ? requestIdleCallback(action, { timeout: 600 })
    : setTimeout(action, 60);

/**
 * @param {HTMLCanvasElement} canvas
 * @param {object} source
 * @param {string} source.vertex
 * @param {string} source.common
 * @param {string} source.fragment
 * @param {object} source.scenery
 * @param {string} source.scenery.theme
 * @param {string} source.scenery.version address of the module that paints: it holds a hash of its
 *   content, so that a new version of the theme is painted again
 * @param {number[][]} [source.scenery.crowns] filled by the layers, kept with them
 * @param {string} source.scenery.relief a shader writing the relief, in the upper part of the window
 * @param {number} source.scenery.below height where the relief stops
 * @param {{ span: number[], sharp: number, paint: Function }[]} source.scenery.layers paint(g, w, h,
 *   unit): `unit` is the height of the window in pixels of this layer
 */
export function createScene(canvas, { vertex, common, fragment, scenery }) {
  const gl = canvas.getContext('webgl', { alpha: false, antialias: false, depth: false });
  if (!gl) return null;
  const show = glProgram(gl, vertex, common + SCENE + fragment);
  const carve = glProgram(gl, vertex, RELIEF + scenery.relief);
  const blur = glProgram(gl, vertex, MISTS);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);

  const texture = (unit, wrap) => {
    gl.activeTexture(gl.TEXTURE0 + unit);
    const made = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, made);
    for (const side of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T])
      gl.texParameteri(gl.TEXTURE_2D, side, wrap);
    for (const size of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER])
      gl.texParameteri(gl.TEXTURE_2D, size, gl.LINEAR);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    return made;
  };
  texture(0, gl.REPEAT);
  const random = seeded(7);
  const grain = Uint8Array.from({ length: 256 * 256 * 4 }, () => random() * 256);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 256, 256, 0, gl.RGBA, gl.UNSIGNED_BYTE, grain);
  const relief = texture(1, gl.CLAMP_TO_EDGE);
  const layers = scenery.layers.map((_, i) => texture(3 + i, gl.CLAMP_TO_EDGE));
  const buffer = gl.createFramebuffer();

  const use = program => {
    program.use();
    const place = program.attribute('a');
    gl.enableVertexAttribArray(place);
    gl.vertexAttribPointer(place, 2, gl.FLOAT, false, 0, 0);
  };
  const into = target => {
    gl.bindFramebuffer(gl.FRAMEBUFFER, buffer);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, target, 0);
  };
  const mists = texture(2, gl.REPEAT);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1024, 1024, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
  into(mists);
  gl.bindTexture(gl.TEXTURE_2D, null);
  use(blur);
  gl.viewport(0, 0, 1024, 1024);
  blur.set('res', 1024, 1024);
  gl.drawArrays(gl.TRIANGLES, 0, 3);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  gl.bindTexture(gl.TEXTURE_2D, mists);
  gl.generateMipmap(gl.TEXTURE_2D);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);

  use(show);
  show.sampler('grain', 0);
  show.sampler('mists', 2);
  show.sampler('relief', 1);
  layers.forEach((_, i) => show.sampler(`layer${i}`, 3 + i));

  let size = '',
    seen = '',
    since = 0,
    carved = null,
    ready = 0,
    waited = 1,
    queue = [],
    strips = 1,
    pictures = [],
    // Changes with each window size: what was asked for the previous one is dropped
    turn = 0,
    // The size being painted: the window may change meanwhile
    aim = null,
    remembered = false,
    stopped = false;
  const entry = () => ({
    key: `${scenery.version} ${aim.width} ${aim.height}`,
    theme: scenery.theme,
    version: scenery.version,
  });
  // The address of a module has no hash while developing
  const cached = !import.meta.env?.DEV;

  const placeRelief = (w, h, dots) => {
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, relief);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, dots);
  };
  const placeLayer = (i, picture) => {
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    gl.activeTexture(gl.TEXTURE3 + i);
    gl.bindTexture(gl.TEXTURE_2D, layers[i]);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, picture);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
  };
  const prepare = async () => {
    const asked = ++turn;
    aim = { width: canvas.width, height: canvas.height };
    queue = [];
    const found = cached ? await recall(entry().key) : null;
    if (stopped || asked !== turn) return;
    if (!found) {
      paint();
      return;
    }
    placeRelief(found.w, found.h, found.relief);
    found.layers.forEach((picture, i) => {
      placeLayer(i, picture);
      picture.close();
    });
    scenery.crowns?.splice(0, Infinity, ...found.crowns);
    carved = { w: found.w, h: found.h, strip: STRIPS };
    remembered = true;
    ready = 0;
  };
  const remember = () => {
    remembered = true;
    if (!cached) return;
    const { w, h } = carved;
    const dots = new Uint8Array(w * h * 4);
    into(relief);
    gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, dots);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    keep({ ...entry(), w, h, crowns: [...(scenery.crowns ?? [])] }, dots, pictures);
    pictures = [];
  };
  const paint = () => {
    const { width, height } = aim;
    // The relief is carved strip after strip, to never hold the computer
    const w = Math.round(Math.min(2200, width * 1.4)),
      h = Math.round((w / width) * height * scenery.below);
    placeRelief(w, h, null);
    carved = { w, h, strip: 0 };
    pictures = [];
    remembered = false;
    queue = [...scenery.layers.entries()];
    const painted = turn;
    later(() => paintLayer(painted));
    ready = 0;
  };
  // One layer at a time, when the page has nothing better to do: what it shows comes first
  const paintLayer = painted => {
    if (stopped || painted !== turn || !queue.length) return;
    const { width, height } = aim;
    const [i, layer] = queue.shift();
    const unit = height * layer.sharp;
    const [picture, g] = blank(
      width * layer.sharp * MARGIN,
      unit * (layer.span[1] - layer.span[0])
    );
    g.lineCap = g.lineJoin = 'round';
    layer.paint(g, picture.width, picture.height, unit);
    placeLayer(i, picture);
    pictures[i] = picture;
    later(() => paintLayer(painted));
  };
  const carveStrip = () => {
    const { w, h, strip } = carved;
    into(relief);
    // Not read while it is written
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, null);
    use(carve);
    gl.viewport(0, 0, w, h);
    const from = Math.floor((strip / STRIPS) * w);
    gl.enable(gl.SCISSOR_TEST);
    gl.scissor(from, 0, Math.floor(((strip + 1) / STRIPS) * w) - from, h);
    // `res.y` is a whole window, even if the relief is only its upper part
    carve.set('res', w, h / scenery.below);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.disable(gl.SCISSOR_TEST);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.bindTexture(gl.TEXTURE_2D, relief);
    use(show);
    carved.strip += 1;
  };

  return {
    draw(values, dt) {
      // Thirty pictures a second are enough for mist and water: half of the work for the graphics card
      waited += dt;
      if (waited < 0.026) return;
      dt = waited;
      waited = 0;
      const wanted = `${canvas.width} ${canvas.height}`;
      if (wanted !== seen) {
        seen = wanted;
        since = 0;
      }
      since += dt;
      // A window being resized is only painted again once it stops
      if (wanted !== size && (!size || since > 0.35)) {
        size = wanted;
        prepare();
      }
      if (carved?.strip < STRIPS) {
        // As many at once as the graphics card follows
        strips = dt < 0.045 ? Math.min(8, strips + 1) : Math.max(1, strips >> 1);
        for (let i = 0; i < strips && carved.strip < STRIPS; i++) carveStrip();
      } else if (carved && !queue.length) {
        ready = Math.min(1, ready + Math.max(dt, 0.016) * 2.5);
        if (ready === 1 && !remembered) remember();
      }
      gl.viewport(0, 0, canvas.width, canvas.height);
      show.set('ready', ready * ready * (3 - 2 * ready));
      for (const [name, value] of Object.entries(values))
        if (value.length === 20) show.set(`${name}[0]`, value);
        else show.set(name, ...[value].flat());
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    free() {
      stopped = true;
      gl.getExtension('WEBGL_lose_context')?.loseContext();
    },
  };
}
