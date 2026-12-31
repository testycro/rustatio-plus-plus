import { test } from 'node:test';
import assert from 'node:assert/strict';
import { translateReply } from './replies.js';
import en from './locales/en.js';
import fr from './locales/fr.js';

const translator = dictionary => (key, vars) => {
  let text = dictionary[key] ?? key;
  for (const [name, value] of Object.entries(vars ?? {}))
    text = text.replaceAll(`{${name}}`, value);
  return text;
};

test('the texts of the daemon are shown in the language of the app', () => {
  const t = translator(fr);
  const stopped = { success: false, error: 'The main daemon is stopped', code: 'daemon_stopped' };
  assert.deepEqual(translateReply(stopped, t), {
    ...stopped,
    error: 'Le daemon principal est arrêté',
  });

  const refused = {
    status: 'forbidden',
    message: 'These settings cannot be changed: LOGFILE',
    code: 'readonly_keys',
    vars: { keys: 'LOGFILE' },
  };
  assert.equal(
    translateReply(refused, t).message,
    'Ces réglages ne peuvent pas être modifiés : LOGFILE'
  );

  const logs = { content: 'Log file not found.', code: 'log_not_found' };
  assert.equal(translateReply(logs, t).content, 'Fichier de log introuvable');
});

test('a reply without a known code is left as it is', () => {
  const t = translator(fr);
  for (const data of [null, { content: 'line\n' }, { error: 'disk full', code: 'new_code' }]) {
    assert.deepEqual(translateReply(data, t), data);
  }
});

test('every code sent by the daemon has an English text', () => {
  const codes = [
    'daemon_stopped',
    'invalid_action',
    'missing_tag',
    'invalid_json',
    'log_not_found',
  ];
  codes.push('env_reset', 'env_updated', 'readonly_keys', 'invalid_value', 'not_saved');
  codes.push('invalid_log_level');
  for (const code of codes) assert.ok(en[`reply_${code}`], code);
});
