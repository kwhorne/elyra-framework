// Browser smoke test for the views `rata make:resource Customer --generate`
// and `rata make:notifications` write, and for @elyra/runtime's assistant
// panel (RFC 0011) — built into the app by scripts/smoke-resource.sh, never
// shipped.
//
// It stands in a fake `elyra://` backend with the generated commands'
// semantics (validation bag, paging, not-found), walks the screens the way a
// user would, and reports PASS/FAIL lines in <pre id="harness">.
import { encode, decode } from "@msgpack/msgpack";
import { can, closeAssistant, confirm, connection, openAssistant, openCommandPalette, presence } from "@elyra/runtime";
import { mount, unmount } from "svelte";
import UiCheck from "./UiCheck.svelte";

// What the smoke script generates; the fake validates like the Rust side.
const REQUIRED = ["name", "email", "active", "credit", "visits", "team_id"];

const rows = [];
let nextId = 1;
const calls = [];
const results = [];
const ok = (name, cond, detail = "") =>
  results.push(`${cond ? "PASS" : "FAIL"} ${name}${detail && !cond ? " — " + detail : ""}`);

const reply = (value) =>
  new Response(encode(value ?? null), { status: 200, headers: { "x-elyra-status": "ok" } });
const fail = (body, kind = "command") =>
  new Response(body, { status: 500, headers: { "x-elyra-status": "error", "x-elyra-error-kind": kind } });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function validate(input) {
  const bag = {};
  for (const f of REQUIRED) {
    const v = input[f];
    if (v === null || v === undefined || (typeof v === "string" && v.trim() === "")) {
      bag[f] = [`The ${f} field is required.`];
    }
  }
  return Object.keys(bag).length ? bag : null;
}

// The Team every customer belongs to: its own resource, so the form picks it
// in a Combobox and the detail view links to it.
const teams = [
  { id: 1, name: "Analytical Engines", created_at: 1, updated_at: 1 },
  { id: 2, name: "Bletchley", created_at: 1, updated_at: 1 },
];

const commands = {
  teams_index(q) {
    const list = q.search ? teams.filter((t) => t.name.toLowerCase().includes(q.search.toLowerCase())) : teams;
    return reply({ data: list, total: list.length, per_page: q.per_page ?? 25, current_page: 1, last_page: 1 });
  },
  teams_show(id) {
    const team = teams.find((t) => t.id === id);
    return team ? reply(team) : fail(`team ${id} not found`);
  },
  customers_index(q) {
    let list = rows;
    if (q.search) list = list.filter((r) => r.name.includes(q.search));
    // Grouped (RFC 0074): by the group first, each group on the page with its count.
    const keyOf = (r) => (r[q.group] === null || r[q.group] === undefined ? "" : String(r[q.group]));
    if (q.group) list = [...list].sort((a, b) => keyOf(a).localeCompare(keyOf(b)));
    const per = Math.min(Math.max(q.per_page ?? 25, 1), 100);
    const page = Math.max(q.page ?? 1, 1);
    const data = list.slice((page - 1) * per, page * per);
    let groups = null;
    if (q.group) {
      groups = {};
      for (const r of data) groups[keyOf(r)] ??= { count: list.filter((x) => keyOf(x) === keyOf(r)).length, totals: null };
    }
    return reply({
      data,
      total: list.length,
      per_page: per,
      current_page: page,
      last_page: Math.max(1, Math.ceil(list.length / per)),
      totals: null,
      groups,
    });
  },
  customers_show(id) {
    const row = rows.find((r) => r.id === id);
    return row ? reply(row) : fail(`customer ${id} not found`);
  },
  customers_store(input) {
    const bag = validate(input);
    if (bag) return fail(JSON.stringify(bag), "validation");
    const row = { id: nextId++, ...input, created_at: 1, updated_at: 1 };
    rows.push(row);
    return reply(row);
  },
  customers_update(id, input) {
    const row = rows.find((r) => r.id === id);
    if (!row) return fail(`customer ${id} not found`);
    const bag = validate(input);
    if (bag) return fail(JSON.stringify(bag), "validation");
    Object.assign(row, input);
    return reply(row);
  },
  customers_destroy(id) {
    rows.splice(rows.findIndex((r) => r.id === id), 1);
    return reply(null);
  },
  // The Invoice the smoke script makes with --backend --presence.
  invoices_show(id) {
    return reply({ id, number: "F-1", total: 100, paid: false, due: null, pdf: null, created_at: 1, updated_at: 1 });
  },
};

// Live queries, as the registry does them: a subscription re-runs after a
// write and its window gets the result on `elyra:live:<id>` if it changed.
const subs = new Map();
const queue = [];
let nextSub = 1;

async function outcome(res) {
  if (res.headers.get("x-elyra-status") === "ok") {
    return { value: decode(new Uint8Array(await res.arrayBuffer())) };
  }
  return { error: { message: await res.text(), kind: res.headers.get("x-elyra-error-kind") } };
}

async function refresh() {
  for (const [id, sub] of subs) {
    const next = await outcome(commands[sub.name](...sub.args));
    const seen = JSON.stringify(next);
    if (seen !== sub.last) {
      sub.last = seen;
      queue.push([`elyra:live:${id}`, next]);
    }
  }
}

/** Another window writing: the fake changes, and the live views must follow. */
async function elsewhere(write) {
  write();
  await refresh();
}

const WRITES = new Set(["customers_store", "customers_update", "customers_destroy"]);

// Laravel's notifications (RFC 0008), as the shell's `/__auth/` routes answer.
const notes = {
  unread: 2,
  hasMore: false,
  items: [
    { id: "n2", kind: "invoice-paid", data: { title: "Invoice paid", body: "Invoice 7", url: "/customers" }, readAt: null, createdAt: "2026-10-13T10:00:00Z" },
    { id: "n1", kind: "invoice-paid", data: { title: "Older", url: "https://evil.example/" }, readAt: null, createdAt: "2026-10-12T10:00:00Z" },
  ],
};
const auth = {
  // An app without Laravel's abilities may do what it grants.
  abilities: () => reply({ loaded: true, abilities: ["*"], masked: [...masked] }),
  notifications: () => reply(notes),
  "notifications-read": ({ id }) => {
    const n = notes.items.find((n) => n.id === id);
    if (n && !n.readAt) {
      n.readAt = "now";
      notes.unread -= 1;
    }
    return reply(notes);
  },
  "notifications-read-all": () => {
    for (const n of notes.items) n.readAt ??= "now";
    notes.unread = 0;
    return reply(notes);
  },
  connection: () => reply({ state: "online", since: null, pending: 0, failed: 0 }),
};

// The app's assistant (RFC 0011), as the shell's `/__assistant/` routes and
// the `elyra:assistant` channel answer: no model at first, then the user's key.
const assistantFake = { source: "none", confirms: [], stops: 0 };
const said = (...events) => queue.push(...events.map((e) => ["elyra:assistant", e]));
const assistantRoutes = {
  source: () => reply(assistantFake.source),
  key: (key) => {
    assistantFake.source = key ? "keychain" : "none";
    return reply(Boolean(key));
  },
  reset: () => reply(true),
  tools: () => reply(["customers_index", "customers_destroy"]),
  // The app's suggestions for an empty conversation (`Assistant::prompt`).
  prompts: () => reply([
    { name: "week", title: "My week", description: "What happened this week", text: "summarize my week", arguments: [] },
    { name: "find", title: "Find a customer", text: "Find {name} and show their last order.",
      arguments: [{ name: "name", description: "Who", required: true, completes: true }] },
  ]),
  // The argument's suggestions, from its source (`Prompt::complete`).
  complete: ({ value }) =>
    reply(["Ada Lovelace", "Grace Hopper", "Alan Turing"].filter((n) => n.toLowerCase().includes(value.toLowerCase()))),
  stop: () => {
    assistantFake.stops += 1;
    said({ type: "stopped" });
    return reply(true);
  },
  confirm: (answer) => {
    assistantFake.confirms.push(answer);
    if (answer.accept) {
      said(
        { type: "tool", tool: "customers_destroy", phase: "started", ok: null },
        { type: "tool", tool: "customers_destroy", phase: "finished", ok: true },
        { type: "answer", text: "Deleted." },
      );
    } else {
      said({ type: "answer", text: "Kept." });
    }
    return reply(true);
  },
  // `{ text, route }`: the words, and the window's route for the note (RFC 0013).
  prompt: ({ text }) => {
    if (text === "How many customers?") {
      said(
        { type: "tool", tool: "customers_index", phase: "started", ok: null },
        // Its record in the app, from `#[command(link = "..")]` (RFC 0013).
        { type: "tool", tool: "customers_index", phase: "finished", ok: true, link: "/customers?search=gr%20ace" },
        // A model's words are text: this must not become an element.
        { type: "answer", text: 'You have <b>2</b> <img src=x onerror="window.__pwned=1">' },
      );
    } else if (text === "Delete Grace") {
      said({ type: "confirm", id: "q1", tool: "customers_destroy", description: "Delete a customer.", arguments: { id: 2 } });
    } else if (text === "summarize my week") {
      said({ type: "answer", text: "Here's your week." });
    } else if (text === "Write it out") {
      // The answer as it's written (RFC 0018): pieces, then the answer whole.
      said({ type: "text", step: 0, text: "Three invoices " });
      setTimeout(() => said({ type: "text", step: 0, text: "are overdue" }), 300);
      setTimeout(() => said({ type: "answer", text: "Three invoices are overdue." }), 900);
    } else if (text === "Take your time") {
      // Begins, and takes its time: no answer, until it's stopped.
      said({ type: "text", step: 0, text: "First, the" });
    }
    return reply(true);
  },
};

// The inspector (RFC 0014), as a debug build's shell answers it: a mask the
// drawer turns abilities off in, sent on to `can` over `elyra:abilities`.
const ABILITIES = ["customers.create", "customers.delete", "customers.update", "customers.view"];
const masked = new Set();
const abilityRows = () =>
  ABILITIES.map((ability) => ({ ability, granted: true, user: null, masked: masked.has(ability) }));
// This window's limits (RFC 0016): none, until the scenario narrows it.
let scope = { label: "main", denied: [], abilities: null };
// …and its offline switch: unplugged, the connection says so on `elyra:connection`.
let unplugged = false;
const inspectorRoutes = {
  offline: ({ on }) => {
    if (on !== undefined && on !== unplugged) {
      unplugged = on;
      queue.push(["elyra:connection", { state: on ? "offline" : "online", since: on ? Date.now() : null, pending: 0, failed: 0, simulated: on }]);
    }
    return reply({ backend: true, on: unplugged, copy: true });
  },
  abilities: () => reply(abilityRows()),
  scope: () => reply(scope),
  presence: () => reply({
    enabled: true, me: "7",
    channels: [{
      channel: "customers.42", joined: true, windows: 1, here: true, editing: false,
      members: [{ id: "7", info: { name: "Grete" }, editing: false }, { id: "9", info: { name: "Ada Lovelace" }, editing: true }],
    }],
  }),
  mask: ({ ability, off }) => {
    if (off) masked.add(ability);
    else masked.delete(ability);
    queue.push(["elyra:abilities", { loaded: true, abilities: ["*"], masked: [...masked] }]);
    return reply(abilityRows());
  },
  window: ({ route }) =>
    reply({ note: JSON.stringify({ route }), rules: "You work inside this app.", tools: ["customers_index"] }),
  live: () => reply([...subs.values()].map((s) => ({ command: s.name, arguments: s.args, reads: ["customers"], reruns: 0, pushes: 0, pushed_ago_ms: null }))),
  calls: () =>
    reply(calls.filter((c) => !c.name.includes(":")).slice(-20).reverse()
      .map((c) => ({ at: Date.now(), command: c.name, outcome: "ok", ms: 1, sent: 10, received: 20, ability: null }))),
};

// Presence (RFC 0015), as the shell answers it: Grete and Ada on customer 42.
// Once Grete is editing, Ada says she is too.
const presenceState = (channel, grete, ada) => ({
  channel, joined: true, me: "7",
  members: [{ id: "7", info: { name: "Grete" }, editing: grete }, { id: "9", info: { name: "Ada Lovelace" }, editing: ada }],
});
const presenceRoutes = {
  join: ({ channel }) => {
    queue.push(["elyra:presence", presenceState(channel, false, false)]);
    return reply({ channel, joined: false, members: [], me: null });
  },
  editing: ({ channel, editing }) => {
    queue.push(["elyra:presence", presenceState(channel, editing, editing)]);
    return reply(presenceState(channel, editing, false));
  },
  leave: () => reply(true),
};

const settings = new Map();

// A shell says it's there before any page script (`__ELYRA__`); the runtime
// waits on events only in one. This fake is that shell.
globalThis.__ELYRA__ = { token: "smoke", origin: "elyra://localhost" };

const realFetch = window.fetch.bind(window);
window.fetch = async (url, init = {}) => {
  const u = String(url);
  if (!u.startsWith("elyra://")) return realFetch(url, init);
  // The shell holds the event long-poll open until something happens.
  if (u.includes("/__events")) {
    for (let i = 0; i < 500 && queue.length === 0; i++) await sleep(20);
    return reply(queue.splice(0));
  }
  const body = decode(new Uint8Array(await new Response(init.body).arrayBuffer()));
  const present = u.split("/__presence/")[1];
  if (present) {
    calls.push({ name: `presence:${present}`, args: body });
    return presenceRoutes[present] ? presenceRoutes[present](body) : fail(`no fake for ${present}`);
  }
  // The settings store, in memory.
  const kept = u.split("/__store/")[1];
  if (kept) {
    calls.push({ name: `store:${kept}`, args: body });
    if (kept === "get") return reply(settings.get(body) ?? null);
    if (kept === "set") return reply(void settings.set(body.key, body.value));
    return fail(`no fake for store ${kept}`);
  }
  // A list's saved views (RFC 0076), as the shell keeps them without a
  // server: in the settings store, under RFC 0070's key.
  const viewOp = u.split("/__views/")[1];
  if (viewOp) {
    calls.push({ name: `views:${viewOp}`, args: body });
    const key = `elyra-ui.table.${body.list}.views`;
    const kept = settings.get(key) ?? [];
    const read = (v) => ({ ...v, id: v.name, shared: false, mine: true, owner: null, editable: true });
    if (viewOp === "list") return reply({ data: kept.map(read), can_share: false, server: false });
    if (viewOp === "save") {
      if (kept.some((v) => v.name === body.name)) return fail(JSON.stringify({ name: ["A view of this list has that name."] }), "validation");
      const saved = { name: body.name, ...body.view };
      settings.set(key, [...kept, saved]);
      return reply(read(saved));
    }
    if (viewOp === "update") {
      const next = kept.map((v) => (v.name === body.id ? { name: body.name ?? v.name, ...(body.view ?? v) } : v));
      settings.set(key, next);
      return reply(read(next.find((v) => v.name === (body.name ?? body.id))));
    }
    if (viewOp === "remove") return reply(void settings.set(key, kept.filter((v) => v.name !== body.id)));
    return fail(`no fake for views ${viewOp}`);
  }
  const inspect = u.split("/__inspector/")[1];
  if (inspect) {
    calls.push({ name: `inspector:${inspect}`, args: body });
    return inspectorRoutes[inspect] ? inspectorRoutes[inspect](body ?? {}) : fail(`no fake for ${inspect}`);
  }
  const ask = u.split("/__assistant/")[1];
  if (ask) {
    calls.push({ name: `assistant:${ask}`, args: body });
    return assistantRoutes[ask] ? assistantRoutes[ask](body) : fail(`no fake for ${ask}`);
  }
  const op = u.split("/__auth/")[1];
  if (op) {
    calls.push({ name: `auth:${op}`, args: body });
    return auth[op] ? auth[op](body) : fail(`no fake for ${op}`);
  }
  // The shell's system bridge (`paths`, the clipboard): this page has none,
  // as in a browser; a table's export copies through the browser instead.
  const sys = u.split("/__sys/")[1];
  if (sys) {
    calls.push({ name: `sys:${sys}`, args: body });
    return fail("no system feature in the harness");
  }
  if (u.endsWith("/__live-stop")) {
    return reply(subs.delete(body));
  }
  const live = u.split("/__live/")[1];
  if (live) {
    if (!commands[live]) return fail(`no fake for ${live}`);
    const first = await outcome(commands[live](...body));
    if (first.error) return fail(first.error.message, first.error.kind);
    const id = `s${nextSub++}`;
    subs.set(id, { name: live, args: body, last: JSON.stringify(first) });
    calls.push({ name: `live:${live}`, args: body });
    return reply({ id, value: first.value });
  }
  const name = u.split("/__cmd/")[1];
  calls.push({ name, args: body });
  if (!commands[name]) return fail(`no fake for ${name}`);
  const res = commands[name](...body);
  if (WRITES.has(name)) await refresh();
  return res;
};

const $ = (s) => document.querySelector(s);
const $$ = (s) => [...document.querySelectorAll(s)];
const text = () => $(".content")?.innerText ?? "";
// A field's control, by its label (`<Field label>`: a <label for>; a
// Checkbox: its own <label> around it). A required one's label ends in "*".
const control = (label) => {
  const tag = $$("label").find((l) => l.textContent.replace("*", "").trim() === label);
  return tag?.htmlFor ? document.getElementById(tag.htmlFor) : tag?.querySelector("input, textarea");
};
const button = (label) => $$("button, a").find((b) => b.textContent.trim() === label);
const last = (name) => [...calls].reverse().find((c) => c.name === name);
function type(label, value) {
  const el = control(label);
  el.value = value;
  el.dispatchEvent(new Event("input", { bubbles: true }));
}
async function waitFor(fn, what) {
  for (let i = 0; i < 80; i++) {
    if (fn()) return;
    await sleep(50);
  }
  throw new Error(`timed out waiting for ${what}: ${text().replace(/\s+/g, " ").slice(0, 200)}`);
}

/** @elyra/ui's design tokens (RFC 0012): loaded, and followed by the runtime's built-ins. */
async function tokens() {
  // After the app's own theme.js has run, which sets the theme at start.
  await waitFor(() => $(".content"), "the app");
  const root = document.documentElement;
  const token = (name) => getComputedStyle(root).getPropertyValue(name).trim();
  // The app starts in the OS's theme ("auto"), which differs between machines.
  const was = root.getAttribute("data-theme");
  const accent = was === "light" ? "#3b6fd6" : "#7aa2f7";
  ok("the design tokens are loaded", token("--elyra-accent") === accent && token("--text-dim") !== "",
    `${was ?? "dark"}: ${token("--elyra-accent")}`);
  root.setAttribute("data-theme", "light");
  const asked = confirm("Theme check");
  await waitFor(() => $(".elyra-modal-card"), "the dialog");
  const card = getComputedStyle($(".elyra-modal-card"));
  ok("a built-in dialog follows the light theme", card.backgroundColor === "rgb(255, 255, 255)" && card.color === "rgb(42, 46, 58)",
    `${card.backgroundColor} / ${card.color}`);
  // Esc cancels it, and says so: in the tray's popover (RFC 0019) a key
  // that's handled doesn't hide the window too.
  const cancel = new KeyboardEvent("keydown", { key: "Escape", cancelable: true });
  document.dispatchEvent(cancel);
  ok("Esc cancels a built-in dialog, marked handled", (await asked) === false && cancel.defaultPrevented);
  if (was) root.setAttribute("data-theme", was);
  else root.removeAttribute("data-theme");
}

async function scenario() {
  await tokens();
  location.hash = "#/customers";
  await waitFor(() => text().includes("No customers yet."), "the empty list");
  ok("empty state", true);
  const nav = $$(".nav a").map((a) => a.textContent);
  ok("both resources in the nav", nav.includes("Customers") && nav.includes("Teams"), nav.join(","));

  button("New customer").click();
  await waitFor(() => $(".elyra-card h2")?.textContent === "New customer", "the form");
  ok("input types follow the fields", control("Email")?.type === "email" && control("Born")?.closest(".elyra-datepicker") !== null && control("Bio")?.tagName === "TEXTAREA");
  ok("defaults start the form", control("Active")?.checked === true && control("Credit")?.value === "0");
  button("Save").click();
  await waitFor(() => $$("small.error").length > 0, "field errors");
  const errors = $$("small.error").map((e) => e.textContent);
  ok("the validation bag lands per field", errors.includes("The name field is required."), errors.join(" | "));
  const empty = last("customers_store").args[0];
  ok("an empty form sends typed nulls", empty.name === "" && empty.phone === null && empty.born === null && empty.meta === null && empty.visits === null, JSON.stringify(empty));

  type("Name", "Ada");
  type("Email", "ada@example.com");
  type("Visits", "3");
  type("Team id", "anal");
  await waitFor(() => $$("[role=option]").some((o) => o.textContent.trim() === "Analytical Engines"), "the team found");
  ok("a reference searches its parent's own list", last("teams_index")?.args[0]?.search === "anal", JSON.stringify(last("teams_index")?.args));
  $$("[role=option]").find((o) => o.textContent.trim() === "Analytical Engines").click();
  await waitFor(() => control("Team id")?.value === "Analytical Engines", "the team's name in the field");
  ok("…and picking one shows its name", true);
  // A DatePicker takes what's typed when the field is left.
  type("Born", "2026-01-02");
  control("Born").dispatchEvent(new FocusEvent("blur"));
  type("Meta", '{"vip": true}');
  button("Save").click();
  await waitFor(() => $(".elyra-card h2")?.textContent === "Ada", "the detail view");
  const sent = last("customers_store").args[0];
  ok("the payload is typed", sent.visits === 3 && sent.team_id === 1 && sent.credit === 0 && sent.meta?.vip === true && sent.born === "2026-01-02", JSON.stringify(sent));
  await waitFor(() => button("Analytical Engines"), "the team's name");
  ok("the detail view links to the parent by name", button("Analytical Engines")?.getAttribute("href") === "#/teams/1", button("Analytical Engines")?.getAttribute("href"));

  button("Edit").click();
  await waitFor(() => control("Name")?.value === "Ada", "the edit form, filled");
  await waitFor(() => control("Team id")?.value === "Analytical Engines", "the team's name in the form");
  ok("editing shows the parent's name, not its id", true);
  type("Name", "Ada Lovelace");
  button("Save").click();
  await waitFor(() => $(".elyra-card h2")?.textContent === "Ada Lovelace", "the update");
  ok("update", last("customers_update")?.args[0] === 1);

  button("Back").click();
  await waitFor(() => $$("tbody tr").length === 1, "the list");
  // Its columns' widths: a grip per column, kept under the resource's name.
  const grip = $$("th [role=separator]").find((g) => g.getAttribute("aria-label") === "Resize Name");
  const before = grip?.parentElement.getBoundingClientRect().width;
  grip?.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
  await waitFor(() => last("store:set")?.args?.key === "elyra-ui.table.customers", "the widths kept");
  const name = $("table colgroup col")?.style.width;
  ok("the list's columns resize, and the widths are kept",
    // Kept with the columns the user picks (RFC 0068): `{ widths, hidden, order }`.
    Math.abs(parseFloat(name) - (before + 16)) <= 1 && last("store:set").args.value.widths?.name === parseFloat(name) &&
      Math.abs(grip.parentElement.getBoundingClientRect().width - parseFloat(name)) <= 1,
    `${before} → ${name}, ${JSON.stringify(last("store:set")?.args)}`);
  ok("the list's columns are the user's to pick", !!button("Columns"));
  // Its first column, the record's link, is pinned (RFC 0075): sticky at the start.
  const nameHead = $("thead th[data-key='name']");
  ok("the list's first column is pinned", nameHead?.classList.contains("pin") && getComputedStyle(nameHead).position === "sticky" && nameHead.style.insetInlineStart === "0px",
    `${nameHead?.className} ${nameHead && getComputedStyle(nameHead).position} ${nameHead?.style.insetInlineStart}`);
  // Its views (RFC 0070): the menu, and the view in the route.
  ok("the list has the user's views", !!button("All"));
  // Read through the shell's views (RFC 0076), which keeps them on a server or the machine.
  ok("…read through the shell's views", calls.some((c) => c.name === "views:list" && c.args?.list === "customers"),
    JSON.stringify(calls.filter((c) => String(c.name).startsWith("views:"))));
  location.hash = "#/customers?view=Nowhere";
  await waitFor(() => !location.hash.includes("view="), "a view that isn't one, taken out of the route");
  ok("…and a view that isn't one is All, out of the route", !!button("All"), location.hash);
  // A column's filter goes to the command, as the search does (RFC 0069).
  $$("th .funnel").find((b) => b.getAttribute("aria-label") === "Filter Name")?.click();
  await waitFor(() => $(".filter-panel input"), "the filter panel");
  const filterField = $(".filter-panel input");
  filterField.value = "Ada";
  filterField.dispatchEvent(new Event("input", { bubbles: true }));
  filterField.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  await waitFor(() => last("live:customers_index")?.args?.[0]?.filters?.name === "Ada", "the filter sent");
  ok("a column's filter goes to the list's command", last("live:customers_index").args[0].page === 1, JSON.stringify(last("live:customers_index")?.args));
  $(".chip button").click();
  await waitFor(() => last("live:customers_index")?.args?.[0]?.filters === null, "the filter off");
  ok("…and its chip takes it off", true);
  $("tbody tr .elyra-button.danger").click();
  await waitFor(() => $(".elyra-modal-overlay"), "the confirm dialog");
  $$(".elyra-modal-actions button").find((b) => b.textContent === "Delete").click();
  await waitFor(() => text().includes("No customers yet."), "the row gone");
  ok("delete behind confirm", last("customers_destroy")?.args[0] === 1);

  // Live: another window adds a customer — the list shows it, no reload.
  await elsewhere(() =>
    rows.push({ id: nextId++, name: "Grace", email: "grace@example.com", phone: null, bio: null,
      active: true, credit: 0, visits: 1, born: null, meta: null, team_id: 1, created_at: 1, updated_at: 1 }),
  );
  await waitFor(() => $$("tbody tr").length === 1 && text().includes("Grace"), "a row from elsewhere");
  ok("another window's write reaches the list", true);

  // Every row out (RFC 0073): a list of six pages copies every row the
  // query matches, through the same command, 100 at a time.
  const many = Array.from({ length: 129 }, (_, i) => ({ id: nextId++, name: `Many ${i}`, email: `many${i}@example.com`, phone: null, bio: null,
    active: true, credit: 0, visits: 1, born: null, meta: null, team_id: 1, created_at: 1, updated_at: 1 }));
  await elsewhere(() => rows.push(...many));
  await waitFor(() => $$("tbody tr").length === 25, "a list of several pages");
  $("tbody tr").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 40, clientY: 40 }));
  await waitFor(() => $(".elyra-ctx"), "the table's menu");
  const copyAll = $$(".elyra-ctx [role=menuitem]").find((m) => m.textContent === "Copy all 130 rows");
  ok("a paged list's menu says how many rows it takes", !!copyAll, $$(".elyra-ctx [role=menuitem]").map((m) => m.textContent).join(" | "));
  const asked = calls.length;
  copyAll?.click();
  await waitFor(() => calls.slice(asked).filter((c) => c.name === "customers_index").length === 2, "every page fetched");
  const pages = calls.slice(asked).filter((c) => c.name === "customers_index").map((c) => c.args[0]);
  ok("…and fetches every page of it, 100 at a time", pages.map((q) => `${q.page}/${q.per_page}`).join(",") === "1/100,2/100", JSON.stringify(pages));
  // Grouped rows (RFC 0074): a filtered column's header groups by it; the
  // command gets the group, and a header says the group's whole.
  document.body.click();
  const activeHead = $$("thead th").find((th) => th.textContent.trim().startsWith("Active"));
  activeHead?.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 40, clientY: 40 }));
  await waitFor(() => $$(".elyra-ctx [role=menuitem]").some((m) => m.textContent === "Group by Active"), "the header's menu");
  $$(".elyra-ctx [role=menuitem]").find((m) => m.textContent === "Group by Active").click();
  await waitFor(() => last("live:customers_index")?.args?.[0]?.group === "active", "the group sent");
  await waitFor(() => $("tr.group-head"), "a group's header");
  const groupHead = $("tr.group-head").textContent.replace(/\s+/g, " ").trim();
  ok("a column's header groups the list, and a group's header says its whole", groupHead.startsWith("Yes") && groupHead.includes("130 rows"), groupHead);
  activeHead?.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 40, clientY: 40 }));
  await waitFor(() => $$(".elyra-ctx [role=menuitem]").some((m) => m.textContent === "Don't group"), "Don't group");
  $$(".elyra-ctx [role=menuitem]").find((m) => m.textContent === "Don't group").click();
  await waitFor(() => !$("tr.group-head"), "the list ungrouped");
  await elsewhere(() => rows.splice(rows.length - many.length, many.length));
  await waitFor(() => $$("tbody tr").length === 1, "the list back to one");

  // …and the detail view follows an edit made elsewhere, then a delete.
  const grace = rows.find((r) => r.name === "Grace");
  location.hash = `#/customers/${grace.id}`;
  await waitFor(() => $(".elyra-card h2")?.textContent === "Grace", "the detail view");
  await elsewhere(() => (grace.name = "Grace Hopper"));
  await waitFor(() => $(".elyra-card h2")?.textContent === "Grace Hopper", "an edit from elsewhere");
  ok("the detail view follows an edit elsewhere", true);
  await elsewhere(() => rows.splice(rows.indexOf(grace), 1));
  await waitFor(() => text().includes(`customer ${grace.id} not found`), "a delete from elsewhere");
  ok("…and a delete", true);
  // The team's name was live too; it closes once the record is gone (a stop
  // is a request of its own, so give it a moment).
  for (let i = 0; i < 20 && subs.size > 1; i++) await sleep(25);
  ok("subscriptions close with their view", subs.size === 1, `${subs.size} open: ${[...subs.values()].map((s) => s.name).join(", ")}`);

  location.hash = "#/customers/999";
  await waitFor(() => text().includes("customer 999 not found"), "the not-found error");
  ok("a missing record shows its error", true);

  await notifications();
  await assistantPanel();
  await uiComponents();
}

/** @elyra/ui's components (RFC 0012) in a real build and a real browser. */
async function uiComponents() {
  const key = (el, k, extra = {}) =>
    el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...extra }));
  // Three customers for the table to page through.
  rows.splice(0, rows.length);
  for (const name of ["Ana", "Bo", "Cy"]) {
    rows.push({ id: nextId++, name, email: `${name.toLowerCase()}@example.com`, phone: null, bio: null, active: true,
      credit: 0, visits: 1, born: null, meta: null, team_id: 1, created_at: 1, updated_at: 1 });
  }
  const text2 = (s) => $("#ui-check").textContent.includes(s);
  const host = document.createElement("div");
  document.body.appendChild(host);
  const app = mount(UiCheck, { target: host });
  await waitFor(() => $("#ui-check [role=combobox]"), "@elyra/ui's components");
  ok("@elyra/ui's components render in the app", true);

  // Select, by the keyboard alone.
  const box = $("#ui-check [role=combobox]");
  box.focus();
  key(box, "ArrowDown");
  await waitFor(() => document.activeElement?.getAttribute("role") === "listbox", "the open list");
  key(document.activeElement, "ArrowDown");
  key(document.activeElement, "Enter");
  await waitFor(() => box.textContent.includes("Norway"), "the choice");
  ok("a Select is driven by the keyboard", document.activeElement === box && !$("#ui-check [role=listbox]"));

  // Laravel's 422, under its field.
  $$("#ui-check button").find((b) => b.textContent.trim() === "Save").click();
  const email = () => $("#ui-check input[name=email]");
  await waitFor(() => email()?.getAttribute("aria-invalid") === "true", "the field's error");
  const said = document.getElementById(email().getAttribute("aria-describedby"))?.textContent;
  ok("a Form puts the 422 under its field, a copied one too", said === "The email must be a valid email address.", said);

  // A Modal keeps focus in, and gives it back.
  const opener = $$("#ui-check button").find((b) => b.textContent.trim() === "Open dialog");
  opener.focus();
  opener.click();
  await waitFor(() => $("#ui-check [role=dialog]")?.contains(document.activeElement), "focus in the dialog");
  const dialog = $("#ui-check [role=dialog]");
  const done = $$("#ui-check [role=dialog] button").find((b) => b.textContent.trim() === "Done");
  done.focus();
  key(done, "Tab");
  ok("a Modal keeps Tab inside", document.activeElement?.getAttribute("aria-label") === "Close",
    document.activeElement?.outerHTML.slice(0, 80));
  key(dialog, "Escape");
  await waitFor(() => !$("#ui-check [role=dialog]"), "the dialog closed");
  await sleep(50);
  ok("Esc closes a Modal and focus goes back", document.activeElement === opener);

  // A Table over a live query: rows, sorting through the query, paging.
  const table = () => $("#ui-check table[aria-label=Customers]");
  const names = () => $$("#ui-check table[aria-label=Customers] tbody tr").map((tr) => tr.cells[0].textContent.trim());
  await waitFor(() => names().length === 2, "the table's first page");
  ok("a Table shows a live page", names().join() === "Ana,Bo" && text2("3 in all"), names().join());
  $$("#ui-check th button").find((b) => b.textContent.trim() === "Name").click();
  await waitFor(() => last("live:customers_index")?.args[0]?.sort === "name", "the sorted query");
  ok("a Table sorts through the live query",
    last("live:customers_index").args[0].direction === "asc" && table().querySelector("th").getAttribute("aria-sort") === "ascending");
  $$("#ui-check button").find((b) => b.textContent.trim() === "Next").click();
  await waitFor(() => names().join() === "Cy", "the second page");
  ok("a Table pages through the live query", last("live:customers_index").args[0].page === 2);

  unmount(app);
  host.remove();
}

/** @elyra/runtime's built-in assistant panel and its ⌘K entry (RFC 0011). */
async function assistantPanel() {
  const panelText = () => $(".elyra-assistant-log")?.innerText ?? "";
  const ask = (words) => {
    $(".elyra-assistant-input").value = words;
    $(".elyra-assistant-ask").requestSubmit();
  };

  openAssistant();
  await waitFor(() => $(".elyra-assistant") && !$(".elyra-assistant-key")?.hidden, "the key field");
  ok("without a model the panel asks for a key", true);
  const key = $(".elyra-assistant-key input");
  key.value = "sk-ant-mine";
  $(".elyra-assistant-key form").requestSubmit();
  await waitFor(() => $(".elyra-assistant-key").hidden && !$(".elyra-assistant-forget").hidden, "the key kept");
  ok("the key goes to the keychain, and isn't kept in the page", last("assistant:key")?.args === "sk-ant-mine" && key.value === "");

  // The app's suggestions, before the first message.
  const chips = () => $$(".elyra-assistant-suggestions button");
  await waitFor(() => chips().length === 2, "the suggestions");
  ok("an empty conversation shows the app's suggestions",
    chips()[0].textContent === "My week" && chips()[0].title === "What happened this week" && chips()[1].textContent === "Find a customer");
  chips()[1].click();
  const input = $(".elyra-assistant-input");
  ok("a suggestion with an argument fills the input, the argument selected to type over",
    input.value === "Find {name} and show their last order." &&
      input.value.slice(input.selectionStart, input.selectionEnd) === "{name}" && document.activeElement === input,
    `${input.value} [${input.selectionStart},${input.selectionEnd}]`);
  // Typing over it suggests from its source; ↓ and Enter take one.
  const typeArgument = (typed) => {
    input.value = `Find ${typed} and show their last order.`;
    input.dispatchEvent(new Event("input", { bubbles: true }));
  };
  const options = () => $$(".elyra-assistant-complete [role=option]").map((o) => o.textContent);
  const press = (k) => input.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
  typeArgument("Gr");
  await waitFor(() => options().length === 1, "the argument's suggestions");
  const completeAsked = last("assistant:complete")?.args;
  ok("typing a suggestion's argument suggests from its source",
    options()[0] === "Grace Hopper" && completeAsked?.prompt === "find" && completeAsked?.argument === "name" && completeAsked?.value === "Gr" &&
      input.getAttribute("aria-controls") === "elyra-assistant-complete",
    JSON.stringify(completeAsked));
  press("ArrowDown");
  const active = input.getAttribute("aria-activedescendant");
  press("Enter");
  ok("…↓ and Enter put it in, and the list goes",
    active === "elyra-assistant-complete-0" && input.value === "Find Grace Hopper and show their last order." &&
      options().length === 0 && input.selectionStart === "Find Grace Hopper".length && !last("assistant:prompt")?.args?.text?.startsWith("Find"),
    `${input.value} [${input.selectionStart}]`);
  // Esc closes the list, not the panel; changing the rest stops it.
  chips()[1].click();
  typeArgument("a");
  await waitFor(() => options().length === 3, "three suggestions");
  press("Escape");
  ok("…Esc closes the list and leaves the panel open", options().length === 0 && !!$(".elyra-assistant"));
  // The rest of the sentence gone: no longer an argument to fill.
  input.value = "Find a";
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await sleep(300);
  ok("…and once the rest is changed, nothing more is suggested", options().length === 0);

  input.value = "";
  chips()[0].click();
  await waitFor(() => panelText().includes("Here's your week."), "the suggestion's answer");
  ok("a suggestion without one is asked at once, and the suggestions go",
    last("assistant:prompt")?.args?.text === "summarize my week" && chips().length === 0);

  ask("How many customers?");
  await waitFor(() => panelText().includes("You have"), "the answer");
  ok("a turn shows its steps and its answer", panelText().includes("customers index ✓"), panelText());
  ok("the model's words are text, not HTML", !$(".elyra-assistant-log img") && !window.__pwned && panelText().includes("<img"));
  const asked = last("assistant:prompt")?.args;
  ok("the question carries the window's route", asked?.text === "How many customers?" && asked?.route === location.hash.slice(1),
    JSON.stringify(asked));
  const step = $(".elyra-assistant-link");
  ok("a step links to its record in the app", step?.getAttribute("href") === "#/customers?search=gr%20ace", step?.outerHTML);
  step.click();
  await waitFor(() => location.hash === "#/customers?search=gr%20ace", "the step's page");
  ok("…and the link opens it in the window", $(".elyra-assistant") !== null, location.hash);

  ask("Delete Grace");
  await waitFor(() => $(".elyra-modal-overlay"), "the question");
  ok("the question names the command and its arguments",
    $(".elyra-modal-title")?.textContent.includes("customers destroy") && $(".elyra-modal-body")?.textContent.includes('"id": 2'),
    $(".elyra-modal-overlay")?.innerText);
  $$(".elyra-modal-actions button").find((b) => b.textContent === "Allow").click();
  await waitFor(() => panelText().includes("Deleted."), "the answer after allowing");
  ok("allowing answers that question, yes", assistantFake.confirms[0]?.id === "q1" && assistantFake.confirms[0]?.accept === true);

  ask("Write it out");
  const writing = () => $(".elyra-assistant-msg.answer.streaming");
  await waitFor(() => writing()?.textContent === "Three invoices are overdue", "the answer growing");
  ok("the answer grows as it's written, read once when done",
    writing().getAttribute("aria-busy") === "true" && !panelText().includes("Thinking…"),
    writing()?.outerHTML);
  await waitFor(() => !writing() && panelText().includes("Three invoices are overdue."), "the answer whole");
  const answers = $$(".elyra-assistant-msg.answer").filter((b) => b.textContent.startsWith("Three invoices"));
  ok("…and the answer ends it, whole, in the same bubble", answers.length === 1 && !answers[0].hasAttribute("aria-busy"));

  ask("Take your time");
  await waitFor(() => $(".elyra-assistant-send").textContent === "Stop", "the stop button");
  await waitFor(() => writing()?.textContent === "First, the", "the turn begun");
  $(".elyra-assistant-send").click();
  await waitFor(() => panelText().includes("Stopped."), "the stop");
  ok("a turn can be stopped, what it wrote kept",
    assistantFake.stops === 1 && $(".elyra-assistant-send").textContent === "Send" && !writing() &&
      $$(".elyra-assistant-msg.answer").some((b) => b.textContent === "First, the"));

  $(".elyra-assistant-new").click();
  await waitFor(() => panelText().includes("Ask about anything"), "a new conversation");
  ok("a new conversation starts empty", last("assistant:reset") !== undefined);
  const close = new KeyboardEvent("keydown", { key: "Escape", cancelable: true });
  document.dispatchEvent(close);
  await waitFor(() => !$(".elyra-assistant"), "the panel closed");
  ok("Escape closes the panel, marked handled", close.defaultPrevented);

  // ⌘K: a query no command matches is a question for the assistant.
  openCommandPalette([]);
  const query = $(".elyra-cmdk input");
  query.value = "summarize my week";
  query.dispatchEvent(new Event("input", { bubbles: true }));
  await waitFor(() => $(".elyra-cmdk-item")?.textContent.includes("Ask the assistant"), "the palette's entry");
  $(".elyra-cmdk-item").click();
  await waitFor(() => panelText().includes("Here's your week."), "the palette's question answered");
  ok("the palette hands an unmatched query to the assistant", last("assistant:prompt")?.args?.text === "summarize my week");
  closeAssistant();

  // ⌘K: each resource's search, under its heading; Enter opens the record.
  openCommandPalette([]);
  const find = $(".elyra-cmdk input");
  find.value = "anal";
  find.dispatchEvent(new Event("input", { bubbles: true }));
  const teamsGroup = () => $$(".elyra-cmdk [role=group]").find((g) => g.getAttribute("aria-label") === "Teams");
  await waitFor(() => teamsGroup()?.textContent.includes("Analytical Engines"), "a team found");
  const teamsAsked = last("teams_index")?.args[0];
  ok("the palette searches the resources as you type", teamsAsked?.search === "anal" && teamsAsked?.per_page === 5, JSON.stringify(teamsAsked));
  ok("…a result is an option, chosen first", find.getAttribute("aria-activedescendant") === teamsGroup().querySelector("[role=option]").id);
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  await waitFor(() => location.hash === "#/teams/1", "the team's page");
  ok("…and Enter opens it", !$(".elyra-cmdk"));
}

/** The page `rata make:notifications` writes, and what it sets up app-wide. */
async function notifications() {
  const link = () => $$(".nav a").find((a) => a.textContent.startsWith("Notifications"));
  await waitFor(() => link()?.querySelector(".count")?.textContent === "2", "the unread count in the nav");
  ok("the unread count is in the navigation", true);

  location.hash = "#/notifications";
  await waitFor(() => text().includes("Invoice paid") && text().includes("2 unread"), "the list");
  ok("the list shows the notifications", text().includes("Older"));

  // Opening one reads it, and goes to its page in the app.
  $$("button.item")[0].click();
  await waitFor(() => location.hash === "#/customers", "the notification's page");
  ok("opening one reads it", last("auth:notifications-read")?.args?.id === "n2");
  await waitFor(() => link()?.querySelector(".count")?.textContent === "1", "the count going down");
  ok("…and the count goes down", true);

  // A full URL is never opened by a click.
  location.hash = "#/notifications";
  await waitFor(() => text().includes("Older"), "the list again");
  $$("button.item")[1].click();
  await waitFor(() => last("auth:notifications-read")?.args?.id === "n1", "the second read");
  await sleep(100);
  ok("a full URL isn't opened", location.hash === "#/notifications", location.hash);

  // One more arrives (the shell says so on `elyra:notifications`); then all read.
  notes.items.unshift({ id: "n4", kind: "t", data: { title: "Newest" }, readAt: null, createdAt: "2026-10-13T11:00:00Z" });
  notes.unread = 1;
  queue.push(["elyra:notifications", structuredClone(notes)]);
  await waitFor(() => link()?.querySelector(".count")?.textContent === "1" && text().includes("Newest"), "the new one");
  button("Mark all read").click();
  await waitFor(() => !link()?.querySelector(".count"), "no count");
  ok("mark all read", last("auth:notifications-read-all") !== undefined);

  // While the app is in front, a toast; a click in the OS opens an in-app path only.
  queue.push(["elyra:notification", {
    notification: { id: "n3", kind: "t", data: {}, readAt: null, createdAt: null },
    presented: { title: "New invoice", body: "Invoice 8", url: null },
    shown: "toast",
  }]);
  await waitFor(() => $$(".elyra-toast").some((t) => t.textContent === "New invoice — Invoice 8"), "the toast");
  ok("a notification in front is a toast", true);
  queue.push(["elyra:navigate", "https://evil.example/"], ["elyra:navigate", "/customers/999"]);
  await waitFor(() => location.hash === "#/customers/999", "the click's page");
  ok("a click in the OS opens its page", true);

  await inspectorScenario();
  await presenceScenario();
}

/** Who else is here (RFC 0015): the runtime's store, joined, editing, and left. */
async function presenceScenario() {
  let here = null;
  const store = presence("customers.42");
  const stop = store.subscribe((s) => (here = s));
  await waitFor(() => here?.joined, "the members");
  ok("presence joins and hears who's there",
    last("presence:join")?.args?.channel === "customers.42" && here.members.map((m) => m.id).join() === "7,9" && here.me === "7",
    JSON.stringify(here));
  store.editing(true);
  await waitFor(() => here.members.find((m) => m.id === "9")?.editing, "Ada editing");
  ok("…says the user is editing, and hears who else is",
    last("presence:editing")?.args?.editing === true && last("presence:editing").args.channel === "customers.42",
    JSON.stringify(last("presence:editing")?.args));
  stop();
  await waitFor(() => last("presence:leave"), "the leave");
  const order = calls.filter((c) => c.name.startsWith("presence:")).map((c) => `${c.name}${c.args?.editing === undefined ? "" : `=${c.args.editing}`}`);
  ok("…and stops editing, then leaves a moment after nothing follows it",
    last("presence:leave").args.channel === "customers.42" && order.slice(-2).join() === "presence:editing=false,presence:leave",
    order.join());

  // The edit form make:resource --presence writes: a change is editing.
  const editing = () => calls.filter((c) => c.name === "presence:editing" && c.args.channel === "invoices.1").map((c) => c.args.editing);
  location.hash = "#/invoices/1/edit";
  await waitFor(() => control("Number")?.value === "F-1", "the invoice form");
  await waitFor(() => last("presence:join")?.args?.channel === "invoices.1", "the invoice's channel");
  await sleep(100);
  ok("the edit form joins its record's channel, not editing until it changes", editing().join() === "", editing().join());
  type("Number", "F-1b");
  await waitFor(() => editing().length === 1, "the editing");
  await waitFor(() => $("[aria-live=polite]")?.textContent.includes("Ada Lovelace is editing"), "Ada editing");
  ok("…a change says so, and shows who else is editing", editing().join() === "true");
  type("Number", "F-1");
  await waitFor(() => editing().length === 2, "back as it was");
  ok("…and changed back as it was, it isn't", editing().join() === "true,false");
  location.hash = "#/customers";
}

/** The inspector's drawer (RFC 0014): opened by its key, taking an ability away. */
async function inspectorScenario() {
  location.hash = "#/customers";
  let check = () => false;
  const stop = can.subscribe((c) => (check = c));
  await waitFor(() => check("customers.delete"), "can to have read the abilities");
  const press = () =>
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "e", code: "KeyE", ctrlKey: true, altKey: true, bubbles: true }));
  press();
  await waitFor(() => $(".elyra-inspector"), "the inspector");
  ok("the inspector opens on Ctrl+Alt+E", $(".elyra-inspector").getAttribute("aria-label") === "Elyra Inspector");
  await waitFor(() => $$(".elyra-inspector code").some((c) => c.textContent === "customers.delete"), "its abilities");
  await waitFor(() => $(".elyra-inspector pre")?.textContent.includes('"route": "/customers"'), "the window");
  ok("…with the abilities and the window as the assistant sees it", true);
  const presenceSection = () => $$(".elyra-inspector section").find((s) => s.querySelector("h3")?.textContent === "Presence");
  await waitFor(() => presenceSection() && !presenceSection().hidden && presenceSection().textContent.includes("Ada Lovelace"), "the presence section");
  ok("…and who's in each presence channel, the user marked, and who's editing",
    presenceSection().textContent.includes("customers.42") && presenceSection().textContent.includes("Grete (you)") &&
      presenceSection().textContent.includes("Ada Lovelace ✎ editing") && presenceSection().textContent.includes("this window"),
    presenceSection().textContent);

  const box = () => $$(".elyra-inspector input[type=checkbox]").find((b) => b.getAttribute("aria-label")?.startsWith("customers.delete"));
  box().click();
  await waitFor(() => last("inspector:mask")?.args?.ability === "customers.delete", "the mask");
  ok("a switch masks the ability", last("inspector:mask").args.off === true);
  await waitFor(() => !check("customers.delete"), "can to follow");
  ok("…and can follows: no to it, yes to the rest", check("customers.view"));
  await waitFor(() => $(".elyra-inspector-simulating")?.textContent.includes("Simulating: −customers.delete"), "the banner");
  ok("…and the drawer says it's simulating", !$(".elyra-inspector-simulating").hidden);

  // Unplugged too: one banner for both.
  const offlineBox = () => $$(".elyra-inspector input[type=checkbox]").find((b) => b.getAttribute("aria-label")?.startsWith("Simulate offline"));
  await waitFor(() => offlineBox(), "the offline switch");
  ok("the drawer has an offline switch for an app with a backend", !offlineBox().closest("section").hidden);
  let state = null;
  const stopConnection = connection.subscribe((c) => (state = c));
  offlineBox().click();
  // The drawer asks for the switch again right after: look for the one that set it.
  await waitFor(() => calls.some((c) => c.name === "inspector:offline" && c.args?.on === true), "unplugged");
  await waitFor(() => state?.state === "offline", "the connection to follow");
  ok("the switch unplugs the backend, and the connection says simulated", state.simulated === true);
  await waitFor(() => $(".elyra-inspector-simulating")?.textContent.includes("Simulating: offline −customers.delete"), "both in the banner");
  ok("…and the banner names it with the ability", true);

  button("Stop simulating").click();
  await waitFor(() => check("customers.delete"), "the ability back");
  await waitFor(() => state?.state === "online", "plugged back in");
  await waitFor(() => $(".elyra-inspector-simulating").hidden, "no banner");
  ok("stop simulating undoes both", masked.size === 0 && !unplugged);
  stopConnection();

  // A window with limits (RFC 0016): `can` says no to what it leaves out,
  // and the drawer shows them.
  const sectionNamed = (title) => $$(".elyra-inspector section").find((s) => s.querySelector("h3")?.textContent === title);
  ok("a window without limits has no section for them", sectionNamed("This window")?.hidden === true);
  scope = { label: "preview", denied: ["Assistant"], abilities: { deny: ["customers.delete"] } };
  queue.push(["elyra:abilities", { loaded: true, abilities: ["*"], window: scope.abilities }]);
  await waitFor(() => !check("customers.delete"), "can to follow the window");
  ok("in a narrowed window can says no to what it leaves out, yes to the rest", check("customers.update"));
  await waitFor(() => sectionNamed("This window") && !sectionNamed("This window").hidden, "the window's section");
  ok("…and the drawer shows the window's limits",
    sectionNamed("This window").textContent.includes("preview") && sectionNamed("This window").textContent.includes("Assistant") && sectionNamed("This window").textContent.includes("customers.delete"),
    sectionNamed("This window").textContent);
  // Back to no limits, for whatever runs next.
  scope = { label: "main", denied: [], abilities: null };
  queue.push(["elyra:abilities", { loaded: true, abilities: ["*"], window: { deny: [] } }]);
  await waitFor(() => check("customers.delete"), "the limits lifted");

  press();
  await waitFor(() => !$(".elyra-inspector"), "the inspector closed");
  ok("the key closes it again", true);
  stop();
}

scenario()
  .catch((e) => ok("scenario", false, e.message))
  .finally(() => {
    const pre = document.createElement("pre");
    pre.id = "harness";
    pre.textContent = results.join("\n");
    document.body.appendChild(pre);
  });
