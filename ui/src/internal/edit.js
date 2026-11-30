// Editing in the table (RFC 0078): a column's kind of editor, the value its
// text means, and whether a value changed. Plain functions, so a test runs
// them without a table.

import { kindOf } from "./filters.js";

/** A column's editor: "text", "number", "date", "boolean", "options", or null. */
export function editKind(col) {
  const edit = col?.edit;
  if (!edit) return null;
  if (edit === true) return "text";
  if (typeof edit === "object" && Array.isArray(edit.options)) return "options";
  // "ref": a related record, picked by searching (RFC 0082).
  return ["text", "number", "date", "boolean", "ref"].includes(edit) ? edit : null;
}

/** A column's options, `[value, label]` (a bare value is its own label). */
export const editOptions = (col) => (col?.edit?.options ?? []).map((o) => (Array.isArray(o) ? o : [o, String(o)]));

/** What the editor starts from: the value as text (a date as `YYYY-MM-DD`). */
export function textOf(kind, value) {
  if (value === null || value === undefined) return "";
  if (kind === "date") return String(value).slice(0, 10);
  if (kind === "options") return String(value);
  return String(value);
}

/**
 * The value the editor's text means, as `onedit` gets it: trimmed text, or
 * `null` for none; a number, or `null` for none; a date as `YYYY-MM-DD`;
 * an option's own value; `true`/`false`. `undefined` when the text isn't
 * one (a number that isn't).
 */
export function valueOf(kind, text, col) {
  if (kind === "boolean") return text === true || text === "true";
  const raw = typeof text === "string" ? text.trim() : text;
  if (raw === "" || raw === null || raw === undefined) return null;
  if (kind === "number") return numberOf(raw);
  if (kind === "date") return /^\d{4}-\d{2}-\d{2}$/.test(String(raw)) ? String(raw) : undefined;
  if (kind === "options") {
    // The option whose value reads as the text: a number stays a number.
    const hit = editOptions(col).find(([v]) => String(v) === String(raw));
    return hit ? hit[0] : undefined;
  }
  return String(raw);
}

/**
 * A number from text as people write it: `1 234,5`, `1,234.5`, `1.234,5`,
 * `−12`. The last of `,` and `.` is the decimal sign when both are there;
 * one comma alone is one too. `null` for nothing, `undefined` for not a number.
 */
export function numberOf(text) {
  let s = String(text ?? "").replace(/[\s\u00a0\u202f']/g, "").replace(/\u2212/g, "-");
  if (s === "") return null;
  const comma = s.lastIndexOf(",");
  const dot = s.lastIndexOf(".");
  if (comma >= 0 && dot >= 0) {
    const decimal = comma > dot ? "," : ".";
    s = s.split(decimal === "," ? "." : ",").join("").replace(decimal, ".");
  } else if (comma >= 0) {
    s = s.indexOf(",") === comma ? s.replace(",", ".") : s.replaceAll(",", "");
  } else if (dot >= 0 && s.indexOf(".") !== dot) {
    s = s.replaceAll(".", "");
  }
  const n = Number(s);
  return Number.isFinite(n) ? n : undefined;
}

/** Whether `a` and `b` are the same value: nothing is nothing, `5` is `"5"`. */
export function same(a, b) {
  const none = (v) => v === null || v === undefined || v === "";
  if (none(a) || none(b)) return none(a) && none(b);
  if (typeof a === "boolean" || typeof b === "boolean") return Boolean(a) === Boolean(b);
  return String(a) === String(b);
}

/** A key for one cell: the row's key and the column's. */
export const cellKey = (rowKey, colKey) => `${String(rowKey)}\u0000${colKey}`;

/** Whether a key starts editing over the value: one character, no ⌘/Ctrl/Alt. */
export const typesOver = (event) => event.key.length === 1 && event.key !== " " && !event.metaKey && !event.ctrlKey && !event.altKey;

/** The messages a write failed with, for `key` and for the rest: a ValidationError's bag. */
export function failureOf(error, key) {
  const bag = error && typeof error.errors === "object" && error.errors ? error.errors : null;
  const first = (list) => (Array.isArray(list) ? list[0] : typeof list === "string" ? list : null) ?? null;
  if (bag && key in bag) return { field: first(bag[key]) ?? String(error.message ?? error) };
  const other = bag ? Object.values(bag).map(first).find(Boolean) : null;
  return { other: other ?? error?.detail ?? error?.message ?? String(error) };
}

// --- Many cells at once (RFC 0079) ---

/**
 * A block of cells from the clipboard's text, as spreadsheets copy it:
 * lines on line breaks, cells on tabs, and a cell in quotes read as one
 * value (`""` in it is a quote). A last empty line is dropped.
 */
export function blockOf(text) {
  const s = String(text ?? "");
  const lines = [];
  let line = [];
  let cell = "";
  let start = true;
  let quoted = false;
  for (let i = 0; i < s.length; i++) {
    const ch = s[i];
    if (quoted) {
      if (ch !== '"') cell += ch;
      else if (s[i + 1] === '"') {
        cell += '"';
        i++;
      } else quoted = false;
      continue;
    }
    if (ch === '"' && start) {
      quoted = true;
      start = false;
    } else if (ch === "\t") {
      line.push(cell);
      cell = "";
      start = true;
    } else if (ch === "\r" || ch === "\n") {
      if (ch === "\r" && s[i + 1] === "\n") i++;
      line.push(cell);
      lines.push(line);
      line = [];
      cell = "";
      start = true;
    } else {
      cell += ch;
      start = false;
    }
  }
  if (cell !== "" || line.length) {
    line.push(cell);
    lines.push(line);
  }
  return lines;
}

/**
 * Where a block goes: from `at` (`{ r, c }`, indices in the grid's rows and
 * columns), right and down. On a range (`box`, `{ r0, c0, r1, c1 }`), one
 * value, or a block the range holds a whole number of times, fills it.
 * Columns past the last are dropped; `overflow` is the lines past the last row.
 */
export function placed(block, at, box, rowCount, colCount) {
  const height = block.length;
  const width = Math.max(0, ...block.map((l) => l.length));
  let rows = height;
  let cols = width;
  if (box && height && width) {
    const h = box.r1 - box.r0 + 1;
    const w = box.c1 - box.c0 + 1;
    if ((height === 1 && width === 1) || (h % height === 0 && w % width === 0)) {
      rows = h;
      cols = w;
    }
  }
  const cells = [];
  let overflow = 0;
  for (let i = 0; i < rows; i++) {
    const r = at.r + i;
    if (r >= rowCount) {
      overflow = rows - i;
      break;
    }
    for (let j = 0; j < cols && at.c + j < colCount; j++) {
      const text = block[i % height][j % width];
      if (text !== undefined) cells.push({ r, c: at.c + j, text });
    }
  }
  return { cells, overflow };
}

const YES = ["true", "yes", "y", "1", "x", "✓", "✔", "on", "ja", "j", "sant"];
const NO = ["false", "no", "n", "0", "", "off", "nei", "usant", "✗"];

/**
 * A pasted value, as its column has it: what a typed one reads as, and
 * beyond it an option by its label, a boolean from yes/no words (`yes` and
 * `no` add the app's own), and a date at the start of a date and time.
 * `undefined` when it doesn't read.
 */
export function pastedValue(kind, text, col, { yes = [], no = [] } = {}) {
  const raw = String(text ?? "").trim();
  if (kind === "boolean") {
    const t = raw.toLowerCase();
    const has = (list, extra) => list.includes(t) || extra.some((w) => String(w).toLowerCase() === t);
    if (has(YES, yes)) return true;
    if (has(NO, no)) return false;
    return undefined;
  }
  if (kind === "options") {
    if (raw === "") return null;
    const options = editOptions(col);
    const lower = raw.toLowerCase();
    const hit =
      options.find(([v]) => String(v) === raw) ??
      options.find(([, label]) => String(label).toLowerCase() === lower) ??
      options.find(([v]) => String(v).toLowerCase() === lower);
    return hit ? hit[0] : undefined;
  }
  if (kind === "date" && /^\d{4}-\d{2}-\d{2}[T ]/.test(raw)) return raw.slice(0, 10);
  return valueOf(kind, raw, col);
}

// --- A new row (RFC 0081) ---

/** A column's editor in the new row: its `create`, else its `edit`. */
export function createKind(col) {
  return col?.create ? editKind({ edit: col.create }) : editKind(col);
}

/**
 * A new row's first values, the last winning: an options filter with one
 * value, the group's value, then the app's `newRow` (an object, or
 * `(query) => values`).
 */
export function newDefaults(cols, query = {}, { group = null, groupValue, newRow } = {}) {
  const out = {};
  const filters = query?.filters ?? {};
  for (const col of cols) {
    const value = filters[col.key];
    if (kindOf(col) === "options" && Array.isArray(value) && value.length === 1) out[col.key] = value[0];
  }
  if (group && groupValue !== undefined) out[group] = groupValue;
  const own = typeof newRow === "function" ? newRow(query) : newRow;
  return { ...out, ...(own ?? {}) };
}
