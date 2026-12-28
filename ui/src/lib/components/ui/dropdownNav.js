// Moves in the list of a dropdown: options are { label, disabled }.

/** Next enabled option from `from`, `step` at a time (negative: upwards); stays put at the ends. */
export function nextEnabled(options, from, step) {
  const direction = step < 0 ? -1 : 1;
  let found = from;
  let index = from;
  let remaining = Math.abs(step);
  while (remaining > 0) {
    index += direction;
    if (index < 0 || index >= options.length) break;
    if (!options[index].disabled) {
      found = index;
      remaining -= 1;
    }
  }
  return found;
}

export function firstEnabled(options) {
  return options.findIndex(option => !option.disabled);
}

export function lastEnabled(options) {
  for (let index = options.length - 1; index >= 0; index -= 1) {
    if (!options[index].disabled) return index;
  }
  return -1;
}

/**
 * The option a typed text goes to: the next one whose label starts with it, searching from the
 * current one when the text grows (still the same word), after it otherwise.
 */
export function typeaheadMatch(options, from, text) {
  const wanted = text.toLowerCase();
  if (!wanted) return -1;
  const count = options.length;
  const start = wanted.length > 1 ? Math.max(from, 0) : from + 1;
  for (let offset = 0; offset < count; offset += 1) {
    const index = (((start + offset) % count) + count) % count;
    const option = options[index];
    if (!option.disabled && option.label.toLowerCase().startsWith(wanted)) return index;
  }
  return -1;
}
