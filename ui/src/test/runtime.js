// What the components use from @elyra/runtime, for the tests: the user's
// abilities, the confirm dialog and the router stand-ins; the real
// validationErrors.
import { vi } from "vitest";

let granted = ["*"];
const listeners = new Set();
const covers = (g, a) => (g.endsWith("*") ? a.startsWith(g.slice(0, -1)) : g === a);

/** Set what the signed-in user may do. */
export function grant(abilities) {
  granted = abilities;
  for (const run of listeners) run((a) => granted.some((g) => covers(g, a)));
}

export const can = {
  subscribe(run) {
    listeners.add(run);
    run((a) => granted.some((g) => covers(g, a)));
    return () => listeners.delete(run);
  },
};

export const confirm = vi.fn(async () => true);
/** The prompt dialog (RFC 0070's view names): answers what the test sets. */
export const prompt = vi.fn(async () => null);
export const href = (path) => `#${path}`;

// The stores the layout components follow, set by the tests.
import { writable } from "svelte/store";

export const route = writable({ path: "/", query: {} });
export const connection = writable({ state: "online", since: null, pending: 0, failed: 0 });
const outboxItems = writable([]);
const drop = (id) => outboxItems.update((items) => items.filter((w) => w.id !== id));
/** The outbox: set by the tests; each way out takes the write off the list. */
export const outbox = {
  subscribe: outboxItems.subscribe,
  set: outboxItems.set,
  retry: vi.fn(async (id) => drop(id)),
  discard: vi.fn(async (id) => drop(id)),
  keepMine: vi.fn(async (id) => drop(id)),
  takeTheirs: vi.fn(async (id) => drop(id)),
};
export const transfers = writable([]);
const editings = writable([]);
const keep = (id, state) => editings.update((items) => items.map((f) => (f.id === id ? { ...f, state, error: null } : f)));
/** The files open in their apps: set by the tests. */
export const editing = {
  subscribe: editings.subscribe,
  set: editings.set,
  show: vi.fn(async () => {}),
  reveal: vi.fn(async () => {}),
  finish: vi.fn(async (id) => editings.update((items) => items.filter((f) => f.id !== id))),
  keepMine: vi.fn(async (id) => keep(id, "saving")),
  takeTheirs: vi.fn(async (id) => keep(id, "open")),
};
export const openAssistant = vi.fn();
/** Whether the app has an assistant: its `source()` answers, or refuses. */
export const assistant = { source: vi.fn(async () => "backend"), selected: vi.fn(async () => {}) };

/** The file dialog: answers with what the test sets (nothing, by default). */
export const dialog = { open: vi.fn(async () => []) };
const dropHandlers = new Set();
export function onFileDrop(handler) {
  dropHandlers.add(handler);
  return () => dropHandlers.delete(handler);
}
/** Drop files on the window. */
export function dropFiles(files) {
  for (const handler of dropHandlers) handler(files);
}
/** How many are listening for drops. */
export const dropListeners = () => dropHandlers.size;

/** The user's abilities, as the shell serves them (`masked` from the inspector). */
export const abilities = writable({ loaded: true, abilities: ["*"] });
/** The inspector (RFC 0014): there or not, as the test says. */
export const inspector = { available: vi.fn(async () => false) };
export const openInspector = vi.fn();

/** Presence (RFC 0015): a store per channel, and what the shell was asked. */
const channels = new Map();
export const presenceJoined = [];
/** Each `editing(..)` a store was told, as `[channel, editing]`. */
export const presenceEditing = [];
export const presence = vi.fn((channel) => {
  if (!channels.has(channel)) channels.set(channel, writable({ channel, joined: false, members: [], me: null }));
  const store = channels.get(channel);
  return {
    subscribe(run) {
      presenceJoined.push(channel);
      return store.subscribe(run);
    },
    editing(on) {
      presenceEditing.push([channel, on]);
    },
    follow: vi.fn(async (id) => {
      followAsked.push([channel, id]);
      return true;
    }),
  };
});
/** Who was asked to be followed, as `[channel, id]` (RFC 0042). */
export const followAsked = [];
const followingState = writable(null);
const followersState = writable([]);
export const following = {
  subscribe: followingState.subscribe,
  set: followingState.set,
  stop: vi.fn(async () => followingState.set(null)),
  stopFollowers: vi.fn(async () => followersState.set([])),
  share: vi.fn(),
};
export const followers = { subscribe: followersState.subscribe, set: followersState.set };
/** The shell says who's in `channel`. */
export function setPresence(channel, state) {
  presence(channel);
  channels.get(channel).set({ channel, ...state });
}

/** The settings store: an object in memory. */
const settings = new Map();
export const store = {
  get: vi.fn(async (key) => (settings.has(key) ? settings.get(key) : null)),
  set: vi.fn(async (key, value) => void settings.set(key, value)),
};

/**
 * A list's saved views (RFC 0076), as the shell keeps them without a
 * server: in the settings store under RFC 0070's key, `[{ name, … }]`, a
 * view's id its name. `viewsState` gives the tests the team's views and
 * whether the user may share.
 */
const VIEW_KEYS = ["filters", "search", "sort", "direction", "group", "columns"];
const ownOf = (view) => Object.fromEntries(VIEW_KEYS.filter((k) => view?.[k] !== undefined && view?.[k] !== null).map((k) => [k, view[k]]));
const keptOf = async (list) => {
  const saved = await store.get(`elyra-ui.table.${list}.views`);
  return Array.isArray(saved) ? saved.filter((v) => v && typeof v.name === "string") : [];
};
const asRead = (v) => ({ ...v, id: v.id ?? v.name, shared: !!v.shared, mine: v.mine ?? true, owner: v.owner ?? null, editable: v.editable ?? true });
const taken = () => Object.assign(new Error("name"), { name: "ValidationError", errors: { name: ["A view of this list has that name."] } });
export const viewsState = { canShare: false, team: new Map() };
const viewListeners = new Set();
export const views = {
  list: vi.fn(async (list) => ({
    data: [...(await keptOf(list)).map(asRead), ...(viewsState.team.get(list) ?? []).map(asRead)],
    can_share: viewsState.canShare,
    server: false,
  })),
  save: vi.fn(async (list, view, options = {}) => {
    const kept = await keptOf(list);
    if (kept.some((v) => v.name === view.name)) throw taken();
    const saved = { name: view.name, ...ownOf(view), ...(options.shared ? { shared: true } : {}) };
    await store.set(`elyra-ui.table.${list}.views`, [...kept, saved]);
    return asRead(saved);
  }),
  update: vi.fn(async (list, id, change) => {
    const kept = await keptOf(list);
    const at = kept.findIndex((v) => v.name === id);
    if (at < 0) throw new Error("That view is gone.");
    const name = change.name ?? id;
    if (name !== id && kept.some((v) => v.name === name)) throw taken();
    const shared = change.shared ?? kept[at].shared;
    kept[at] = { name, ...(change.view ? ownOf(change.view) : ownOf(kept[at])), ...(shared ? { shared: true } : {}) };
    await store.set(`elyra-ui.table.${list}.views`, kept);
    return asRead(kept[at]);
  }),
  remove: vi.fn(async (list, id) => {
    await store.set(`elyra-ui.table.${list}.views`, (await keptOf(list)).filter((v) => v.name !== id));
  }),
  onChange(run) {
    viewListeners.add(run);
    return () => viewListeners.delete(run);
  },
};
/** A list's views changed on another machine. */
export function viewsChanged(list) {
  for (const run of viewListeners) run(list);
}

/** Laravel's notifications (RFC 0008): the list, set by the tests. */
const notificationsState = writable({ unread: 0, items: [], hasMore: false });
export const notifications = {
  subscribe: notificationsState.subscribe,
  set: notificationsState.set,
  refresh: vi.fn(async () => {}),
  more: vi.fn(async () => {}),
  markRead: vi.fn(async () => {}),
  markAllRead: vi.fn(async () => {}),
};
export const navigate = vi.fn();
/** The keys, shown (RFC 0085): the groups registered, by name. */
export const shortcutGroups = new Map();
export const registerShortcuts = vi.fn((group, items, options = {}) => {
  const entry = { items, ...options };
  shortcutGroups.set(group, entry);
  return () => {
    if (shortcutGroups.get(group) === entry) shortcutGroups.delete(group);
  };
});
export const toast = vi.fn(() => ({ dismiss() {} }));

/** Taking a table out (RFC 0066): the shell there or not, its clipboard, its save dialog, the context menu. */
export const system = { here: true };
export const paths = vi.fn(async () => {
  if (!system.here) throw new Error("no system feature");
  return { temp: "/tmp" };
});
export const clipboard = { writeText: vi.fn(async () => {}), readText: vi.fn(async () => "") };
export const files = { save: vi.fn(async () => "/tmp/table.csv") };
/** The menu last shown: its items, and where. */
export const menus = [];
export const contextMenu = vi.fn((event, items) => {
  event.preventDefault?.();
  menus.push({ event, items });
});

/** The servers the user is signed in to (RFC 0022), set by the tests. */
export const accounts = writable({ accounts: [], active: null, signedOutOf: null, reason: null });
export const auth = {
  switchTo: vi.fn(async () => {}),
  signOutOf: vi.fn(async () => {}),
  signOutOfDiscarding: vi.fn(async () => {}),
  signOutAll: vi.fn(async () => {}),
  signOutAllDiscarding: vi.fn(async () => {}),
};

/** Back to an app at `/`, online, with nothing waiting. */
export function resetStores() {
  speak("", {});
  route.set({ path: "/", query: {} });
  connection.set({ state: "online", since: null, pending: 0, failed: 0 });
  outbox.set([]);
  for (const way of ["retry", "discard", "keepMine", "takeTheirs"]) {
    outbox[way].mockReset();
    outbox[way].mockImplementation(async (id) => drop(id));
  }
  transfers.set([]);
  editings.set([]);
  for (const [way, run] of [
    ["show", async () => {}],
    ["reveal", async () => {}],
    ["finish", async (id) => editings.update((items) => items.filter((f) => f.id !== id))],
    ["keepMine", async (id) => keep(id, "saving")],
    ["takeTheirs", async (id) => keep(id, "open")],
  ]) {
    editing[way].mockReset();
    editing[way].mockImplementation(run);
  }
  dialog.open.mockReset();
  dialog.open.mockResolvedValue([]);
  settings.clear();
  store.get.mockClear();
  store.set.mockClear();
  viewsState.canShare = false;
  viewsState.team.clear();
  for (const way of ["list", "save", "update", "remove"]) views[way].mockClear();
  abilities.set({ loaded: true, abilities: ["*"] });
  channels.clear();
  presenceJoined.length = 0;
  presenceEditing.length = 0;
  inspector.available.mockReset();
  inspector.available.mockResolvedValue(false);
  openInspector.mockReset();
  openAssistant.mockReset();
  assistant.selected.mockReset();
  assistant.selected.mockResolvedValue(undefined);
  assistant.source.mockReset();
  assistant.source.mockResolvedValue("backend");
  notifications.set({ unread: 0, items: [], hasMore: false });
  for (const way of ["refresh", "more", "markRead", "markAllRead"]) {
    notifications[way].mockReset();
    notifications[way].mockResolvedValue(undefined);
  }
  navigate.mockReset();
  toast.mockClear();
  system.here = true;
  paths.mockClear();
  clipboard.writeText.mockReset();
  clipboard.writeText.mockResolvedValue(undefined);
  clipboard.readText.mockReset();
  clipboard.readText.mockResolvedValue("");
  files.save.mockReset();
  files.save.mockResolvedValue("/tmp/table.csv");
  contextMenu.mockClear();
  menus.length = 0;
  accounts.set({ accounts: [], active: null, signedOutOf: null, reason: null });
  for (const way of Object.keys(auth)) {
    auth[way].mockReset();
    auth[way].mockResolvedValue(undefined);
  }
}

/** The microphone (RFC 0032): each call answers as the test sets it. */
export const RECORDING = { id: "r1", path: "/cache/recordings/recording-1.wav", name: "recording-1.wav", kind: "open" };
export const microphone = {
  start: vi.fn(async () => {}),
  stop: vi.fn(async () => RECORDING),
  cancel: vi.fn(async () => {}),
  transcribe: vi.fn(async () => "Send a reminder on these."),
};
const micHandlers = new Set();
export function onMicrophone(handler) {
  micHandlers.add(handler);
  return () => micHandlers.delete(handler);
}
/** What the shell tells the recording window. */
export function micEvent(event) {
  for (const handler of micHandlers) handler(event);
}
/** How many are listening to the microphone. */
export const micListeners = () => micHandlers.size;
/** Each microphone call back to its default answer. */
export function resetMicrophone() {
  microphone.start.mockReset().mockResolvedValue(undefined);
  microphone.stop.mockReset().mockResolvedValue(RECORDING);
  microphone.cancel.mockReset().mockResolvedValue(undefined);
  microphone.transcribe.mockReset().mockResolvedValue("Send a reminder on these.");
}

// Quick Look (RFC 0041): what was shown, and whether it's open.
const quickLookState = writable({ open: false, route: null });
export const quickLook = {
  subscribe: quickLookState.subscribe,
  show: vi.fn(async (route) => quickLookState.set({ open: true, route })),
  hide: vi.fn(async () => quickLookState.set({ open: false, route: null })),
  here: () => false,
  /** Reset between tests. */
  reset() {
    quickLookState.set({ open: false, route: null });
    this.show.mockClear();
    this.hide.mockClear();
  },
};

// The app's catalog as @elyra/ui reads it (RFC 0056): none, until a test sets one.
const catalog = writable({ locale: "", message: () => undefined });
export const frameworkWords = { subscribe: catalog.subscribe };

/** Load a catalog: `speak("nb", { "elyra.datepicker.clear": "Tøm" })`. */
export function speak(locale, messages) {
  catalog.set({ locale, message: (key) => messages[key] });
}

/** A window's private channels (RFC 0023): what `listen` was given, and `emit` to send one an event. */
const windowChannels = new Map();
export const listen = vi.fn((name, eventOrHandler, maybeHandler) => {
  const [only, handler] = typeof eventOrHandler === "function" ? [null, eventOrHandler] : [eventOrHandler, maybeHandler];
  const entry = { only, handler };
  if (!windowChannels.has(name)) windowChannels.set(name, new Set());
  windowChannels.get(name).add(entry);
  return () => windowChannels.get(name)?.delete(entry);
});
/** An event on `channel`, to the handlers listening. */
export function emit(channel, event, data) {
  for (const { only, handler } of windowChannels.get(channel) ?? []) {
    if (only === null || only === event) handler(data, { channel, event, data });
  }
}
/** How many handlers listen to `channel`. */
export const listeners_of = (channel) => windowChannels.get(channel)?.size ?? 0;
export function resetListening() {
  windowChannels.clear();
  listen.mockClear();
}
