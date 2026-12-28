// Errors of the last grid action on each instance, shown on its row until an action on it works.

function messageOf(error) {
  return error?.message || String(error);
}

/**
 * The errors once an action ran on `ids`: the instances it failed for get its error, the others
 * lose theirs. A request that failed as a whole failed for all of them.
 */
export function recordActionErrors(errors, ids, result, error = null) {
  const next = new Map(errors);
  const failures = error
    ? new Map(ids.map(id => [String(id), messageOf(error)]))
    : new Map((result?.failed ?? []).map(entry => [String(entry.id), entry.error]));
  for (const id of ids) {
    const key = String(id);
    const message = failures.get(key);
    if (message) next.set(key, String(message));
    else next.delete(key);
  }
  return next;
}
