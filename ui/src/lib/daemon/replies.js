// The daemon admin API answers in English, with a `code` for each of its texts (and `vars` for
// the values in them): the app shows them in its language. A text without a translation is kept.
const FIELDS = ['error', 'message', 'content'];

export function translateReply(data, t) {
  if (!data || typeof data !== 'object' || typeof data.code !== 'string') return data;
  const key = `reply_${data.code}`;
  const text = t(key, data.vars);
  if (text === key) return data;
  const translated = { ...data };
  for (const field of FIELDS) {
    if (typeof translated[field] === 'string') translated[field] = text;
  }
  return translated;
}
