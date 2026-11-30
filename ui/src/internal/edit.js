// Editing in the table (RFC 0078): a column's kind of editor, the value its
// text means, and whether a value changed. Plain functions, so a test runs
// them without a table.

/** A column's editor: "text", "number", "date", "boolean", "options", or null. */
export function editKind(col) {
  const edit = col?.edit;
  if (!edit) return null;
  if (edit === true) return "text";
  if (typeof edit === "object" && Array.isArray(edit.options)) return "options";
  return ["text", "number", "date", "boolean"].includes(edit) ? edit : null;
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
  if (kind === "number") {
    const n = Number(String(raw).replace(/\s/g, "").replace(",", "."));
    return Number.isFinite(n) ? n : undefined;
  }
  if (kind === "date") return /^\d{4}-\d{2}-\d{2}$/.test(String(raw)) ? String(raw) : undefined;
  if (kind === "options") {
    // The option whose value reads as the text: a number stays a number.
    const hit = editOptions(col).find(([v]) => String(v) === String(raw));
    return hit ? hit[0] : undefined;
  }
  return String(raw);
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
