import assert from 'node:assert/strict';
import test from 'node:test';

import { nextTab, onTabKeydown } from './tabs.js';

test('the arrows, Home and End move between the tabs', () => {
  const keys = ['general', 'clients', 'tips'];
  assert.equal(nextTab(keys, 'general', 'ArrowRight'), 'clients');
  assert.equal(nextTab(keys, 'tips', 'ArrowRight'), 'general', 'wraps around');
  assert.equal(nextTab(keys, 'general', 'ArrowLeft'), 'tips');
  assert.equal(nextTab(keys, 'clients', 'Home'), 'general');
  assert.equal(nextTab(keys, 'clients', 'End'), 'tips');
  assert.equal(nextTab(keys, 'clients', 'Enter'), null);
  assert.equal(nextTab([], 'x', 'ArrowRight'), null);
});

test('the tab reached is selected and focused', () => {
  let selected = null;
  let focused = null;
  let prevented = false;
  const list = { querySelector: selector => ({ focus: () => (focused = selector) }) };
  const event = {
    key: 'End',
    preventDefault: () => (prevented = true),
    currentTarget: { closest: () => list },
  };
  onTabKeydown(event, ['a', 'b', 'c'], 'a', key => (selected = key));
  assert.equal(selected, 'c');
  assert.equal(focused, '[data-tab="c"]');
  assert.ok(prevented);
});
