// Widths of the grid columns the user resized, in rem so they follow the interface zoom.
import { clampWidth } from '../core/panelResize.js';

export const COLUMN_WIDTHS_KEY = 'rustatio-grid-column-widths';
export const COLUMN_MIN_REM = 2.5;
export const COLUMN_MAX_REM = 40;

/** Whether the user can resize this column: the selection box and the actions keep theirs. */
export function isResizable(column) {
  return Boolean(column.header);
}

export function columnMin(column) {
  return column.min ?? Math.min(column.width, COLUMN_MIN_REM);
}

/** The widths kept from an earlier visit: only known, resizable columns, within their limits. */
export function parseColumnWidths(raw, columns) {
  let saved;
  try {
    saved = JSON.parse(raw ?? 'null');
  } catch {
    return {};
  }
  if (!saved || typeof saved !== 'object') return {};
  const widths = {};
  for (const column of columns) {
    const value = Number(saved[column.id]);
    if (isResizable(column) && Number.isFinite(value) && value > 0) {
      widths[column.id] = clampWidth(value, columnMin(column), COLUMN_MAX_REM);
    }
  }
  return widths;
}

/** Width of each column: the one the user chose, otherwise its default. */
export function resolveWidths(columns, chosen) {
  return columns.map(column => chosen[column.id] ?? column.width);
}

/** Chosen widths with one column changed; back to its default drops it. */
export function withWidth(chosen, column, width) {
  const next = { ...chosen };
  if (width === column.width) delete next[column.id];
  else next[column.id] = width;
  return next;
}

export function loadColumnWidths(columns) {
  try {
    return parseColumnWidths(localStorage.getItem(COLUMN_WIDTHS_KEY), columns);
  } catch {
    return {};
  }
}

export function saveColumnWidths(chosen) {
  try {
    if (Object.keys(chosen).length === 0) localStorage.removeItem(COLUMN_WIDTHS_KEY);
    else localStorage.setItem(COLUMN_WIDTHS_KEY, JSON.stringify(chosen));
  } catch {
    // localStorage unavailable (private mode, tests)
  }
}
