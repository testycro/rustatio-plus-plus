import test from 'node:test';
import assert from 'node:assert/strict';
import {
  COLUMN_MAX_REM,
  isResizable,
  parseColumnWidths,
  resolveWidths,
  withWidth,
} from './columnWidths.js';

const columns = [
  { id: 'select', header: '', width: 1.5 },
  { id: 'name', header: 'Name', width: 15.5, min: 7 },
  { id: 'ratio', header: 'Ratio', width: 3.5 },
  { id: 'actions', header: '', width: 3 },
];

test('only the columns with a header can be resized', () => {
  assert.deepEqual(
    columns.map(column => isResizable(column)),
    [false, true, true, false]
  );
});

test('saved widths are kept within limits, for known columns only', () => {
  const raw = JSON.stringify({ name: 3, ratio: 99, select: 9, gone: 5, actions: 'x' });
  assert.deepEqual(parseColumnWidths(raw, columns), { name: 7, ratio: COLUMN_MAX_REM });
});

test('nothing usable is saved', () => {
  assert.deepEqual(parseColumnWidths(null, columns), {});
  assert.deepEqual(parseColumnWidths('not json', columns), {});
  assert.deepEqual(parseColumnWidths('[1, 2]', columns), {});
});

test('a column takes its chosen width, otherwise its default', () => {
  assert.deepEqual(resolveWidths(columns, { ratio: 6 }), [1.5, 15.5, 6, 3]);
});

test('going back to the default forgets the choice', () => {
  const chosen = withWidth({}, columns[2], 6);
  assert.deepEqual(chosen, { ratio: 6 });
  assert.deepEqual(withWidth(chosen, columns[2], 3.5), {});
});
