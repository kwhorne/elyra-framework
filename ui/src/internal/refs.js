// A related record in a cell (RFC 0082): a column's `ref`, the names of the
// keys a table shows, and a name looked up by search for a paste.

/** How many `find` calls a table makes at once. */
export const AT_ONCE = 6;

/** A column's `ref` with its defaults, or null: `{ search, find, findMany, value, label }`. */
export function refOf(col) {
  const ref = col?.ref;
  if (!ref || typeof ref.search !== "function") return null;
  return { search: ref.search, find: ref.find, findMany: ref.findMany, value: ref.value ?? "id", label: ref.label ?? "name" };
}

/** A related record's name. */
export const nameOf = (ref, record) => {
  const name = typeof ref.label === "function" ? ref.label(record) : record?.[ref.label];
  return name === null || name === undefined ? null : String(name);
};

/** A search's answer as a list: a list, or a `Page`'s `data`. */
export const listOf = (answer) => (Array.isArray(answer) ? answer : Array.isArray(answer?.data) ? answer.data : []);

/** A key as the names are kept by. */
export const nameKey = (colKey, id) => `${colKey}\u0000${String(id)}`;

/**
 * The names of `ids`: through `findMany(ids)` when there is one, else
 * `find(id)`, six at a time. `Map(String(id) -> name | null)`; a key that
 * can't be found is null.
 */
export async function findNames(ref, ids) {
  const out = new Map();
  if (ids.length === 0) return out;
  if (typeof ref.findMany === "function") {
    try {
      for (const record of listOf(await ref.findMany(ids))) out.set(String(record?.[ref.value]), nameOf(ref, record));
    } catch {
      // Not found: the keys stay shown as they are.
    }
    for (const id of ids) if (!out.has(String(id))) out.set(String(id), null);
    return out;
  }
  if (typeof ref.find !== "function") {
    for (const id of ids) out.set(String(id), null);
    return out;
  }
  let next = 0;
  const worker = async () => {
    while (next < ids.length) {
      const id = ids[next++];
      try {
        out.set(String(id), nameOf(ref, await ref.find(id)));
      } catch {
        out.set(String(id), null);
      }
    }
  };
  await Promise.all(Array.from({ length: Math.min(AT_ONCE, ids.length) }, worker));
  return out;
}

const plain = (text) => String(text ?? "").trim().toLowerCase();

/**
 * A pasted name looked up (RFC 0082): `{ value, name }` for the one record
 * the search finds by exactly that name; else a key that `find` finds;
 * else `{ none: true }` or `{ many: true }`. Empty is `{ value: null }`.
 */
export async function lookUp(ref, text) {
  const wanted = plain(text);
  if (wanted === "") return { value: null, name: null };
  let hits = [];
  try {
    hits = listOf(await ref.search(String(text).trim(), {})).filter((r) => plain(nameOf(ref, r)) === wanted);
  } catch {
    hits = [];
  }
  if (hits.length === 1) return { value: hits[0][ref.value], name: nameOf(ref, hits[0]) };
  if (hits.length > 1) return { many: true };
  // A key, as this table copies it.
  if (typeof ref.find === "function") {
    const raw = String(text).trim();
    const id = /^-?\d+$/.test(raw) ? Number(raw) : raw;
    try {
      const record = await ref.find(id);
      if (record && record[ref.value] !== undefined) return { value: record[ref.value], name: nameOf(ref, record) };
    } catch {
      // Not a key either.
    }
  }
  return { none: true };
}

/** Each of `texts` looked up once, six at a time: `Map(text -> result)`. */
export async function lookUpAll(ref, texts) {
  const distinct = [...new Set(texts)];
  const out = new Map();
  let next = 0;
  const worker = async () => {
    while (next < distinct.length) {
      const text = distinct[next++];
      out.set(text, await lookUp(ref, text));
    }
  };
  await Promise.all(Array.from({ length: Math.min(AT_ONCE, distinct.length) }, worker));
  return out;
}
