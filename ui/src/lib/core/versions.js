// Comparison of release versions such as "1.4.0" or "v1.4.0-beta.2".

/**
 * The numbers and pre-release tag of a version, or null when it is not one.
 * @param {string} version
 * @returns {{numbers: number[], pre: string}|null}
 */
export function parseVersion(version) {
  const match = /^v?(\d+(?:\.\d+)*)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$/.exec(
    String(version ?? '').trim()
  );
  if (!match) return null;
  return { numbers: match[1].split('.').map(Number), pre: match[2] ?? '' };
}

function comparePre(a, b) {
  // A release comes after its pre-releases
  if (a === b) return 0;
  if (!a) return 1;
  if (!b) return -1;
  const left = a.split('.');
  const right = b.split('.');
  for (let i = 0; i < Math.max(left.length, right.length); i++) {
    if (left[i] === undefined) return -1;
    if (right[i] === undefined) return 1;
    const numeric = /^\d+$/.test(left[i]) && /^\d+$/.test(right[i]);
    const order = numeric
      ? Number(left[i]) - Number(right[i])
      : left[i].localeCompare(right[i], 'en');
    if (order !== 0) return Math.sign(order);
  }
  return 0;
}

/**
 * True when `candidate` is a newer version than `current`. False when either is not a version,
 * so that nothing is offered on a doubt.
 */
export function isNewerVersion(candidate, current) {
  const next = parseVersion(candidate);
  const installed = parseVersion(current);
  if (!next || !installed) return false;
  for (let i = 0; i < Math.max(next.numbers.length, installed.numbers.length); i++) {
    const diff = (next.numbers[i] ?? 0) - (installed.numbers[i] ?? 0);
    if (diff !== 0) return diff > 0;
  }
  return comparePre(next.pre, installed.pre) > 0;
}
