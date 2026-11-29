// Grouped rows (RFC 0074): a table's rows in runs of one column's value,
// each with its count and its columns' totals. Plain functions over the
// rows, so a test reads them without a table.

import { hasTotal, totalsOf } from "./totals.js";

/**
 * A group's key: its value as text, as a server keys `groups` (`""` for
 * none). A date-time groups by its day, as a date column shows it.
 */
export function groupKey(value) {
  if (value === null || value === undefined) return "";
  if (value instanceof Date) return Number.isNaN(value.getTime()) ? "" : value.toISOString().slice(0, 10);
  if (typeof value === "object") return JSON.stringify(value);
  return String(value);
}

/** Two group values in order: numbers as numbers, text as the locale reads it; none last. */
function compare(a, b) {
  const x = a === null || a === undefined || a === "";
  const y = b === null || b === undefined || b === "";
  if (x || y) return x === y ? 0 : x ? 1 : -1;
  if (typeof a === "number" && typeof b === "number") return a - b;
  return groupKey(a).localeCompare(groupKey(b), undefined, { numeric: true });
}

/**
 * `list` ordered by the group's value first, then as it was (its sort):
 * ascending, or the sort's direction when the sort is the group's column.
 * Rows with none come last either way. A new array.
 */
export function inGroupOrder(list, group, { sort, direction } = {}) {
  const dir = sort === group && direction === "desc" ? -1 : 1;
  return list
    .map((row, at) => [row, at])
    .sort(([a, i], [b, j]) => {
      const none = (v) => v === null || v === undefined || v === "";
      const va = a?.[group];
      const vb = b?.[group];
      if (none(va) || none(vb)) return compare(va, vb) || i - j;
      return compare(va, vb) * dir || i - j;
    })
    .map(([row]) => row);
}

/**
 * The runs of `rows` (already in group order) by `group`: `{ key, value,
 * start, rows }`, `start` the first row's index in `rows`.
 */
export function runsOf(rows, group) {
  const runs = [];
  rows.forEach((row, at) => {
    const value = row?.[group];
    const key = groupKey(value);
    const last = runs[runs.length - 1];
    if (last && last.key === key) last.rows.push(row);
    else runs.push({ key, value, start: at, rows: [row] });
  });
  return runs;
}

/**
 * Each group's whole, `{ [key]: { count, totals } }`: over every row of a
 * plain array (the totals of the columns that have one).
 */
export function wholesOf(rows, group, cols) {
  const totalled = cols.filter(hasTotal);
  const by = new Map();
  for (const row of rows) {
    const key = groupKey(row?.[group]);
    if (!by.has(key)) by.set(key, []);
    by.get(key).push(row);
  }
  const out = {};
  for (const [key, list] of by) out[key] = { count: list.length, totals: totalled.length ? totalsOf(list, totalled) : null };
  return out;
}

/**
 * The groups on the page, each with what its header says: the whole from
 * `wholes` (a plain array's, or a page's `groups` from the server), else
 * the page's own rows, marked `partial`.
 */
export function groupsOf(rows, group, { cols = [], wholes = null } = {}) {
  const totalled = cols.filter(hasTotal);
  return runsOf(rows, group).map((run) => {
    const whole = wholes?.[run.key];
    if (whole && typeof whole === "object") {
      return { ...run, count: Number(whole.count) || run.rows.length, totals: whole.totals ?? {}, partial: false };
    }
    return { ...run, count: run.rows.length, totals: totalled.length ? totalsOf(run.rows, totalled) : {}, partial: true };
  });
}
