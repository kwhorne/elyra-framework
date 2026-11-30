// A comment's text (RFC 0092): stored with `@[name](id)` for a mention,
// typed and shown as `@name`. Plain text: links are made clickable, nothing
// else is markup.

const MENTION = /@\[([^\[\]\n]+)\]\(([^()\s]+)\)/g;
const LINK = /\bhttps?:\/\/[^\s<>"']+[^\s<>"'.,;:!?)\]]/g;

/** The people a stored body mentions, each once: `{ id, name }`. */
export function mentionsOf(body) {
  const out = [];
  for (const [, name, id] of String(body ?? "").matchAll(MENTION)) {
    if (!out.some((p) => p.id === id)) out.push({ id, name });
  }
  return out;
}

/** A stored body as the box shows it: `@[Grace](9)` → `@Grace`. */
export function toTyped(body) {
  return String(body ?? "").replace(MENTION, (_, name) => `@${name}`);
}

/**
 * What the box says, stored: each `@name` of someone `picked` becomes
 * `@[name](id)`, the longest names first so "Ada Lovelace" wins over "Ada".
 */
export function toStored(text, picked) {
  let out = String(text ?? "");
  const people = [...(picked ?? [])].sort((a, b) => b.name.length - a.name.length);
  const marks = [];
  for (const [i, p] of people.entries()) {
    const token = `@${p.name}`;
    // A placeholder per person, so a shorter name doesn't match inside a longer one's.
    const mark = `\u0000${i}\u0000`;
    out = out.split(token).join(mark);
    marks.push([mark, `@[${p.name}](${p.id})`]);
  }
  for (const [mark, stored] of marks) out = out.split(mark).join(stored);
  return out;
}

/** A stored body as parts to show: text, a mention, or a link. */
export function segments(body) {
  const text = String(body ?? "");
  const found = [];
  for (const m of text.matchAll(MENTION)) found.push({ at: m.index, end: m.index + m[0].length, part: { kind: "mention", name: m[1], id: m[2] } });
  for (const m of text.matchAll(LINK)) {
    if (found.some((f) => m.index < f.end && m.index + m[0].length > f.at)) continue;
    found.push({ at: m.index, end: m.index + m[0].length, part: { kind: "link", href: m[0], text: m[0] } });
  }
  found.sort((a, b) => a.at - b.at);
  const out = [];
  let at = 0;
  for (const f of found) {
    if (f.at > at) out.push({ kind: "text", text: text.slice(at, f.at) });
    out.push(f.part);
    at = f.end;
  }
  if (at < text.length) out.push({ kind: "text", text: text.slice(at) });
  return out;
}
