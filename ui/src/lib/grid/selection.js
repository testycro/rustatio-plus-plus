/** The selected ids that still exist: `selected` itself when nothing goes. */
export function keepExisting(selected, instances) {
  if (selected.size === 0) return selected;
  const existing = new Set(instances.map(instance => instance.id));
  const kept = [...selected].filter(id => existing.has(id));
  return kept.length === selected.size ? selected : new Set(kept);
}
