/**
 * Keeps the painted sceneries of the Crazy themes in this browser (IndexedDB), to paint each of them
 * once per window size and not at every opening. Losing them costs nothing but painting them again:
 * every failure is silent.
 */
const NAME = 'rustatio-sceneries';
const STORE = 'pictures';
/** Window sizes kept for each theme, the latest used ones: a scenery weighs some megabytes. */
export const SIZES_KEPT = 2;

const answer = request =>
  new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });

function open() {
  const request = indexedDB.open(NAME, 1);
  request.onupgradeneeded = () => request.result.createObjectStore(STORE, { keyPath: 'key' });
  return answer(request);
}

async function using(mode, action) {
  const base = await open();
  try {
    return await action(base.transaction(STORE, mode).objectStore(STORE));
  } finally {
    base.close();
  }
}

/**
 * What to forget when `added` is kept: the pictures of another version of the theme, and its sizes
 * that were not used for the longest time.
 * @param {{ key: string, theme: string, version: string, used: number }[]} entries
 */
export function outdated(entries, added) {
  const same = entries.filter(({ key, theme }) => theme === added.theme && key !== added.key);
  const old = same.filter(({ version }) => version !== added.version);
  const sizes = same
    .filter(({ version }) => version === added.version)
    .sort((a, b) => b.used - a.used)
    .slice(SIZES_KEPT - 1);
  return [...old, ...sizes].map(({ key }) => key);
}

/** The scenery kept under this key, or null. */
export async function recall(key) {
  try {
    const found = await using('readonly', store => answer(store.get(key)));
    if (!found) return null;
    const [relief, ...layers] = await Promise.all([
      unpack(found.relief, found.packed),
      ...found.layers.map(picture =>
        // Exactly the pixels that were painted
        createImageBitmap(picture, {
          premultiplyAlpha: 'premultiply',
          colorSpaceConversion: 'none',
        })
      ),
    ]);
    // Written later: the page is waiting for its scenery
    touch(key);
    return { ...found, relief, layers };
  } catch {
    return null;
  }
}

function touch(key) {
  using('readwrite', async store => {
    const found = await answer(store.get(key));
    if (found) await answer(store.put({ ...found, used: Date.now() }));
  }).catch(() => {});
}

/**
 * @param {{ key: string, theme: string, version: string }} entry with what the scenery needs
 * @param {Uint8Array} relief
 * @param {HTMLCanvasElement[]} layers
 */
export async function keep(entry, relief, layers) {
  try {
    const packed = typeof CompressionStream === 'function';
    const pictures = await Promise.all(layers.map(toPicture));
    const record = {
      ...entry,
      used: Date.now(),
      packed,
      relief: packed ? await pack(relief) : new Blob([relief]),
      layers: pictures,
    };
    await using('readwrite', async store => {
      const all = await answer(store.getAll());
      for (const key of outdated(all, record)) store.delete(key);
      await answer(store.put(record));
    });
  } catch {
    // Private window, no room left...: painted again next time
  }
}

const toPicture = canvas =>
  new Promise((resolve, reject) =>
    canvas.toBlob(blob => (blob ? resolve(blob) : reject(new Error('no picture'))), 'image/png')
  );

const through = (blob, stream) => new Response(blob.stream().pipeThrough(stream));
const pack = bytes => through(new Blob([bytes]), new CompressionStream('gzip')).blob();
const unpack = async (blob, packed) =>
  new Uint8Array(
    await (packed ? through(blob, new DecompressionStream('gzip')) : blob).arrayBuffer()
  );
