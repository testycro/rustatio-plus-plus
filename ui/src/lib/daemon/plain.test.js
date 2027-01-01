import { test } from 'node:test';
import assert from 'node:assert/strict';

// The words read the language of the app: give them a minimal browser, in English
globalThis.localStorage ??= { getItem: () => 'en', setItem() {}, removeItem() {} };

const { LOADERS } = await import('./plainTexts.js');
const {
  TEMPLATES,
  WATCH_TEMPLATES,
  asText,
  bestUnit,
  fieldGroups,
  choicesOf,
  labelOf,
  quote,
  sayAtom,
  sayRule,
  typeOf,
  words,
} = await import('./plain.js');
const { CONFIG_KEYS, FIELDS, ACTIONS } = await import('./rules.js');
const { WATCH_FIELDS } = await import('./watchRules.js');
const { DEMO_RULES } = await import('./demoBackend.js');
const { START_ID, graphToRules, layout, parseAtom, rulesToGraph } = await import('./workflow.js');
const { WATCH_DIALECT } = await import('./watchWorkflow.js');

const ALL = { en: (await import('./plain/en.js')).default };
for (const [lang, load] of Object.entries(LOADERS)) ALL[lang] = (await load()).default;

function leaves(value, path = '') {
  if (typeof value !== 'object') return [[path, value]];
  return Object.entries(value).flatMap(([key, v]) => leaves(v, `${path}/${key}`));
}
const english = leaves(ALL.en).filter(([path]) => !path.startsWith('/lower'));

test('every language has the same texts, with the same {holes}', () => {
  const holes = text => [...String(text).matchAll(/\{(\w+)\}/g)].map(m => m[1]).sort();
  for (const [lang, texts] of Object.entries(ALL)) {
    const found = new Map(leaves(texts).filter(([path]) => !path.startsWith('/lower')));
    assert.deepEqual(
      [...found.keys()],
      english.map(([path]) => path),
      lang
    );
    for (const [path, text] of english) {
      assert.deepEqual(holes(found.get(path)), holes(text), `${lang}${path}`);
      assert.ok(found.get(path).trim(), `${lang}${path} is empty`);
    }
  }
});

test('every field, choice and action has a name', () => {
  for (const field of [...FIELDS, ...WATCH_FIELDS, ...CONFIG_KEYS]) {
    assert.notEqual(labelOf(field), field);
    for (const choice of choicesOf(field)) assert.ok(words.values[choice], choice);
  }
  for (const action of ACTIONS) assert.ok(words.actions[action] && words.say[action], action);
});

test('comparisons in words', () => {
  const said = {
    'stats.ratio >= 2': 'Ratio: at least 2',
    'stats.ratio: 1.4 - 2.4': 'Ratio: above a random threshold between 1.4 and 2.4',
    'stats.leechers = 0': 'Leechers: none',
    'stats.leechers > 0': 'Leechers: at least 1',
    'tags != P': 'Does not have the tag P',
    'stats.state: Stopped': 'State: stopped',
    'stats.state != "Stopped"': 'State: not stopped',
    'stats.stop_condition_met = False': 'Stop condition met: no',
    'stats.is_idling != true': 'Idling: no',
    'stats.seeding_time > 259200': 'Seed time: more than 3 d',
    'stats.uploaded >= 1610612736': 'Total uploaded: at least 1.5 GB',
    'config.upload_rate != default_config.upload_rate':
      'Upload speed setting: not the default value',
    'log.message ~ "no route"': 'Text of the line: contains “no route”',
  };
  for (const [rule, text] of Object.entries(said)) {
    assert.equal(asText(sayAtom(parseAtom(rule))), text);
  }
});

test('a rule in one sentence', () => {
  const sentence = (line, dialect) => {
    const { nodes } = rulesToGraph(line, dialect);
    const blocks = nodes.slice(1, -1).map(n => n.data);
    return asText(sayRule(blocks, nodes.at(-1).data, dialect === WATCH_DIALECT));
  };
  assert.equal(
    sentence('stats.ratio >= 2 AND (tags = A OR tags = B) | addtags | X, Y'),
    'If ratio: at least 2 and (has the tag A or has the tag B), then add the tag X, Y.'
  );
  assert.equal(
    sentence('tags = P | update | config.upload_rate = 0'),
    'If has the tag P, then set “Upload speed setting” to 0 KB/s.'
  );
  assert.equal(
    sentence('log.level ~ WARN | pause | | strikes=3 window=1h duration=0', WATCH_DIALECT),
    'If severity: warning, then pause the torrent, after 3 detection(s) within 1 h, permanently.'
  );
  assert.equal(
    sentence(
      'log.message ~ slow | addtags | late | strikes=1 window=1h duration=2h',
      WATCH_DIALECT
    ),
    'If text of the line: contains “slow”, then add the tag late, after 1 detection(s) within 1 h, for 2 h.'
  );
  for (const action of ACTIONS) {
    const text = sentence(`tags = A | ${action} | config.port = 1`);
    assert.ok(!/[{}]/.test(text), text);
  }
});

test('texts are quoted when the daemon would not read them as one word', () => {
  for (const plain of ['rare', 'a-b_c.d/e:f@g', '']) assert.equal(quote(plain), plain);
  for (const text of ['mon tag', 'été', 'a+b', "l'eau", 'true', 'NULL', '4.60', '12']) {
    assert.equal(quote(text), `"${text}"`);
  }
  assert.equal(quote('a"b|c'), 'abc');
});

test('values have the right kind and unit', () => {
  const kinds = {
    'config.initial_uploaded': 'bytes',
    'stats.eta_uploaded.secs': 'seconds',
    'stats.upload_progress': 'percent',
    'config.idle_when_no_leechers': 'bool',
    'config.client_type': 'text',
    'config.num_want': 'number',
    'default_config.upload_rate': 'speed',
  };
  for (const [field, kind] of Object.entries(kinds)) assert.equal(typeOf(field), kind, field);
  assert.equal(bestUnit('seconds', 5400)[0], 'h');
  assert.equal(bestUnit('seconds', 90)[0], 'min');
  assert.equal(bestUnit('bytes', 0)[0], 'GB');
});

test('the search of a field ignores case and accents, and finds technical names', () => {
  const found = search => fieldGroups(FIELDS, [], search).flatMap(group => group.fields);
  assert.ok(found('SEED TIME').includes('stats.seeding_time'));
  assert.deepEqual(found('announce_count'), ['stats.announce_count']);
  assert.deepEqual(found('zzz'), []);
});

test('the ready-made rules are valid and have their texts', () => {
  for (const [list, dialect] of [[TEMPLATES], [WATCH_TEMPLATES, WATCH_DIALECT]]) {
    for (const { key, action, line } of list) {
      const graph = rulesToGraph(line, dialect);
      assert.equal(graph.nodes.at(-1).data.action, action);
      assert.deepEqual(graphToRules(graph.nodes, graph.edges, dialect).issues, []);
      assert.equal(words.templates[key].length, 2);
    }
  }
});

test('shifted blocks keep the order of the rules', () => {
  const graph = rulesToGraph(DEMO_RULES);
  const before = graphToRules(graph.nodes, graph.edges).text;
  const heightOf = () => 100;
  const shift = (rule, depth) => ({ x: (rule % 3) * 40, y: (rule % 2) * 30 * (depth - 1) });
  const moved = layout(graph.nodes, graph.edges, false, { column: 400, heightOf, shift });
  assert.equal(graphToRules(moved.nodes, moved.edges).text, before);
  assert.deepEqual(moved.nodes.find(n => n.id === START_ID).position, { x: 0, y: 0 });
  for (const a of moved.nodes) {
    for (const b of moved.nodes) {
      if (a === b || Math.abs(a.position.x - b.position.x) >= 300) continue;
      assert.ok(Math.abs(a.position.y - b.position.y) >= 100, 'two blocks overlap');
    }
  }
});
