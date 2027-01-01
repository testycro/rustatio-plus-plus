// Rules in plain words, for the workflow view: what a comparison or an action says, which kind of
// value a field holds, and the ready-made rules. Nothing here changes the rules language: only how
// it is shown. Pure module (testable with `node --test`); the words come from `plainTexts.js`.
import texts from './plainTexts.js';
import { CONFIG_TYPES } from './rules.js';
import { assignmentOf } from './workflow.js';
import { parseDuration } from './watchWorkflow.js';

export const words = texts;

/** `fill('at least {v}', { v: 2 })` */
export function fill(text, vars) {
  return asText(parts(text, vars));
}

const STATES = ['Running', 'Paused', 'Stopped', 'Idle', 'Starting', 'Stopping'];
const ENUMS = {
  'stats.state': STATES,
  'stats.idling_reason': ['no_leechers', 'no_seeders', 'stop_condition_met'],
  'stats.post_stop_action': ['idle', 'stop_seeding', 'delete_instance'],
  'config.post_stop_action': ['idle', 'stop_seeding', 'delete_instance'],
  'config.tracker_error_action': ['retry', 'stop'],
  'log.level': ['ERROR', 'WARN', 'INFO', 'DEBUG', 'TRACE'],
};
const SECONDS = /(_time|\.secs|scrape_interval|progressive_duration)$/;
const BYTES = /(uploaded|downloaded|total_size|piece_length|stats\.left)$/;
const BOOLS = new Set([
  'torrent.is_single_file',
  'stats.is_idling',
  'stats.seeders_known',
  'stats.leechers_known',
  'stats.stop_condition_met',
  'log.announcing',
]);
const TEXTS =
  /^(id|torrent\.(info_hash|announce|name|comment|created_by)|log\.(message|error|torrent))$/;

/** tag, enum, bool, text, seconds, bytes, speed, percent or number */
export function typeOf(field) {
  if (field === 'tags') return 'tag';
  if (ENUMS[field]) return 'enum';
  if (BOOLS.has(field) || CONFIG_TYPES[field] === 'boolean') return 'bool';
  if (TEXTS.test(field) || CONFIG_TYPES[field] === 'string') return 'text';
  if (SECONDS.test(field)) return 'seconds';
  if (BYTES.test(field)) return 'bytes';
  if (/_rate$/.test(field)) return 'speed';
  if (/(_percent|_completion|_progress)$/.test(field)) return 'percent';
  return 'number';
}

export const choicesOf = field => ENUMS[field] ?? [];

export const COMMON_FIELDS = [
  'stats.ratio',
  'stats.seeders',
  'stats.leechers',
  'stats.state',
  'tags',
  'stats.seeding_time',
  'stats.uploaded',
  'stats.is_idling',
  'stats.stop_condition_met',
  'config.upload_rate',
];
export const COMMON_LOG_FIELDS = ['log.message', 'log.level', 'log.announcing', 'tags'];
export const COMMON_SETTINGS = [
  'config.upload_rate',
  'config.download_rate',
  'config.stop_at_ratio',
  'config.stop_at_seed_time',
  'config.randomize_rates',
];

export const labelOf = field => texts.fields[field] ?? field;

/** Groups of a field picker: the usual ones first, then all of them by family. */
export function fieldGroups(fields, common, search = '') {
  const plain = text =>
    text
      .normalize('NFD')
      .replace(/[\u0300-\u036f]/g, '')
      .toLowerCase();
  const wanted = plain(search.trim());
  const keep = field => !wanted || plain(`${labelOf(field)} ${field}`).includes(wanted);
  const groups = new Map();
  if (!wanted)
    groups.set(
      'common',
      common.filter(field => fields.includes(field))
    );
  for (const field of fields) {
    if (!keep(field) || (!wanted && common.includes(field))) continue;
    const family = field.split('.')[0];
    if (!groups.has(family)) groups.set(family, []);
    groups.get(family).push(field);
  }
  return [...groups]
    .filter(([, list]) => list.length)
    .map(([key, list]) => ({ key, title: texts.groups[key] ?? key, fields: list }));
}

// ---- Values ------------------------------------------------------------------------------

export function unquote(text) {
  const value = String(text ?? '').trim();
  return /^(".*"|'.*')$/s.test(value) ? value.slice(1, -1) : value;
}

/** A text as the rules need it: quoted unless it is a plain word, like the daemon reads them. */
export function quote(text) {
  const value = String(text ?? '').replace(/["|\n]/g, '');
  const plain = /^[A-Za-z0-9_@./:-]*$/.test(value) && !/^(true|false|null)$/i.test(value);
  return plain && (value === '' || Number.isNaN(Number(value))) ? value : `"${value}"`;
}

export const isDefault = value => /^default_config\./.test(String(value ?? '').trim());

export function parseRange(atom) {
  if (atom.op !== ':') return null;
  const match = /^(-?[\d.]+)\s*-\s*([\d.]+)$/.exec(String(atom.val).trim());
  return match ? { low: match[1], high: match[2] } : null;
}

export const UNITS = {
  seconds: [
    ['d', 86400],
    ['h', 3600],
    ['min', 60],
    ['s', 1],
  ],
  bytes: [
    ['GB', 1024 ** 3],
    ['MB', 1024 ** 2],
    ['KB', 1024],
  ],
};

/** Largest unit that writes `value` with at most two decimals. */
export function bestUnit(type, value) {
  const units = UNITS[type];
  const number = Number(value);
  if (!number) return type === 'seconds' ? units[1] : units[0];
  return (
    units.find(([, factor]) => number >= factor && Number.isInteger((number / factor) * 100)) ??
    units.find(([, factor]) => number >= factor) ??
    units.at(-1)
  );
}

const short = number => String(Math.round(number * 100) / 100);

function valueText(field, raw) {
  const value = unquote(raw);
  if (!value) return texts.missing;
  if (isDefault(value)) {
    return value.replace(/^default_/, '') === field ? texts.the_default : labelOf(value);
  }
  if (/^(null|none)$/i.test(value)) return texts.unknown;
  const type = typeOf(field);
  if (type === 'bool') return /^true$/i.test(value) ? texts.yes : texts.no;
  if (type === 'enum') {
    const known = choicesOf(field).find(name => name.toLowerCase() === value.toLowerCase());
    return known ? texts.values[known] : value;
  }
  if (type === 'text') return fill(texts.quoted, { v: value });
  if (!Number.isFinite(Number(value))) return value;
  if (type === 'seconds' || type === 'bytes') {
    const [unit, factor] = Number(value) ? bestUnit(type, value) : UNITS[type].at(-1);
    return `${short(Number(value) / factor)} ${texts.units[unit]}`;
  }
  if (type === 'speed' || type === 'percent') return `${value} ${texts.units[type]}`;
  return value;
}

/** Sentence with holes → parts; the values ({ value: true }) stand out. */
function parts(text, vars) {
  return text
    .split(/(\{\w+\})/)
    .filter(Boolean)
    .map(piece => {
      const name = /^\{(\w+)\}$/.exec(piece)?.[1];
      return name in vars ? { text: String(vars[name]), value: true } : { text: piece };
    });
}

/** One comparison in words: a list of { text, value? }. */
export function sayAtom(atom) {
  const { field, op } = atom;
  const v = valueText(field, atom.val);
  const equal = op === '=' || op === ':';
  if (field === 'tags') {
    const key = op === '!=' ? 'tag_hasnt' : op === '~' ? 'tag_contains' : 'tag_has';
    return parts(texts[key], { v });
  }
  const label = { text: `${labelOf(field)}${texts.sep}` };
  const range = parseRange(atom);
  if (range) return [label, ...parts(texts.ops.range, range)];
  const type = typeOf(field);
  if (type === 'bool' && (equal || op === '!=') && [texts.yes, texts.no].includes(v)) {
    const yes = (v === texts.yes) === equal;
    return [label, { text: yes ? texts.yes : texts.no, value: true }];
  }
  if (type === 'enum' && op === '~') return [label, { text: v, value: true }];
  if (/^stats\.(seeders|leechers)$/.test(field) && atom.val?.trim() === '0') {
    if (equal || op === '<=') return [label, { text: texts.ops.none, value: true }];
    if (op === '>' || op === '!=') return [label, { text: texts.ops.some, value: true }];
  }
  return [label, ...parts(texts.ops[equal ? '=' : op] ?? `${op} {v}`, { v })];
}

export const asText = list => list.map(part => part.text).join('');

// ---- Actions -----------------------------------------------------------------------------

export const actionLabel = action => texts.actions[action] ?? action;

export function sayDuration(text) {
  const seconds = parseDuration(text);
  if (seconds === null) return String(text);
  const [unit, factor] = bestUnit('seconds', seconds || 1);
  return `${short(seconds / factor)} ${texts.units[unit]}`;
}

/** Lines under the name of an action block: a list of lists of parts. */
export function sayAction(data, watcher) {
  const value = text => ({ text: text || texts.missing, value: true });
  if (watcher) {
    const lines = [
      parts(texts.watch_after, { n: data.strikes, window: sayDuration(data.window) }),
      parseDuration(data.duration) === 0
        ? [{ text: texts.watch_forever }]
        : parts(texts.watch_for, { duration: sayDuration(data.duration) }),
    ];
    const tags = String(data.tags ?? '').trim();
    if (tags || data.action === 'addtags') {
      lines.unshift(parts(texts.watch_tags, { tags: tags || texts.missing }));
    }
    return lines;
  }
  if (data.action === 'update') {
    return [[{ text: `${labelOf(data.conf)} → ` }, value(valueText(data.conf, data.value))]];
  }
  if (data.action === 'delete') {
    return Object.entries(texts.delete_targets)
      .filter(([target]) => (data.text ?? '').includes(target))
      .map(([, text]) => [value(text)]);
  }
  const assign = assignmentOf(data);
  if (data.action === 'addtags' || data.action === 'removetags') return [[value(assign)]];
  return assign ? [[value(assign)]] : [];
}

/** A label inside a sentence: no capital, except where the language wants one. */
function lowered([first, ...rest]) {
  const word = first.text.split(/[ :]/)[0];
  const lower = texts.lower === true || texts.lower.includes(word);
  if (!lower || first.value) return [first, ...rest];
  return [{ ...first, text: first.text[0].toLowerCase() + first.text.slice(1) }, ...rest];
}

function join(lists, separator) {
  return lists.flatMap((list, index) => (index ? [{ text: separator }, ...list] : list));
}

/** The whole rule as one sentence: conditions of the path, then the action. */
export function sayRule(blocks, action, watcher) {
  const conditions = blocks.map(block => {
    if (block.kind === 'expr') return [{ text: block.text || texts.missing, value: true }];
    const atoms = block.kind === 'cond' ? [block.atom] : block.items;
    const word = block.kind === 'or' ? texts.say_or : texts.say_and;
    const said = join(
      atoms.map(atom => lowered(sayAtom(atom))),
      ` ${word} `
    );
    const wrap = block.kind === 'or' && blocks.length > 1;
    return wrap ? [{ text: '(' }, ...said, { text: ')' }] : said;
  });
  const lines = sayAction(action, watcher);
  // The tags of a watcher rule have their own line, already said by "add the tag"
  const tagged = watcher && action.action === 'addtags' ? lines.shift() : null;
  const said = tagged ? [tagged] : watcher ? [] : lines;
  const verb = parts(texts.say[action.action] ?? `${action.action} {v}`, {
    v: said.map(line => line.at(-1).text).join(', ') || texts.missing,
    setting: labelOf(action.conf),
  });
  const done = [verb, ...(watcher ? lines.map(lowered) : [])];
  done[0] = done[0].map(part => ({ ...part, strong: true }));
  return [
    { text: `${texts.say_if} ` },
    ...join(conditions, ` ${texts.say_and} `),
    { text: `, ${texts.say_then} ` },
    ...join(done, ', '),
    { text: '.' },
  ];
}

// ---- Layout ------------------------------------------------------------------------------

const CHARS = 29; // characters on one line of a block
const linesOf = text => Math.max(1, Math.ceil(text.length / CHARS));

/** Height of a block once drawn, near enough to place the next one below it. */
export function heightOf(data, watcher) {
  let lines;
  if (data.kind === 'start') lines = 2;
  else if (data.kind === 'cond') lines = linesOf(asText(sayAtom(data.atom)));
  else if (data.items) lines = data.items.reduce((n, a) => n + linesOf(asText(sayAtom(a))), 0);
  else if (data.kind === 'expr') lines = Math.min(3, linesOf(data.text ?? ''));
  else lines = sayAction(data, watcher).reduce((n, line) => n + linesOf(asText(line)), 0);
  return 40 + (lines ? 16 + lines * 21 : 0);
}

// ---- Ready-made rules --------------------------------------------------------------------

// Pause, not stop: a default rule starts again what is stopped before its stop condition
export const TEMPLATES = [
  { key: 'ratio', action: 'pause', line: 'stats.ratio >= 2 | pause |' },
  { key: 'seed', action: 'pause', line: 'stats.seeding_time >= 259200 | pause |' },
  { key: 'rare', action: 'addtags', line: 'stats.seeders <= 2 AND tags != rare | addtags | rare' },
  {
    key: 'done',
    action: 'delete',
    line: 'stats.state = "Stopped" AND stats.stop_condition_met = true | delete | instance',
  },
];
export const WATCH_TEMPLATES = [
  {
    key: 'w_error',
    action: 'pause',
    line: 'log.level ~ WARN AND log.announcing = true | pause | Err {time} | strikes=3 window=1h duration=1h',
  },
  {
    key: 'w_word',
    action: 'addtags',
    line: 'log.message ~ timeout | addtags | timeout | strikes=1 window=1h duration=1h',
  },
];
