/**
 * @elyra/runtime — the frontend half of the Elyra bridge.
 *
 * Wire format (see docs/wire-format.md):
 *   - command request body: a *compact* MessagePack array of the arguments,
 *   - command response: MessagePack, structs encoded as named maps -> objects,
 *   - event stream: a long-poll of `/__events` returning a MessagePack array of
 *     `[channel, value]` pairs — batched per flush, binary, no base64.
 *
 * Everything is same-origin under the app's own origin, so `fetch` needs no
 * CORS: `elyra://localhost` on macOS and Linux, `http://elyra.localhost` on
 * Windows (WebView2 serves a custom protocol as `http://<scheme>.<host>`). The
 * shell says which (`globalThis.__ELYRA__.origin`).
 *
 * Every `/__*` request carries two headers, added by {@link ipcFetch}:
 *   - `x-elyra-token`: this run's IPC token, injected by the shell before any
 *     page script runs (`globalThis.__ELYRA__.token`). Without it the shell
 *     answers `403`, so a page the app never loaded can't reach native APIs.
 *   - `x-elyra-client-id`: a per-document id, so each window gets its own event
 *     queue instead of racing the others for the same batch.
 */
import { encode, decode } from "@msgpack/msgpack";

/** Injected by the Rust shell via the webview's initialization script. */
interface ElyraGlobal {
  token?: string;
  /** Where the shell answers: `elyra://localhost`, or `http://elyra.localhost` on Windows. */
  origin?: string;
  /** `App::codegen_bigint()`: 64-bit integers are `bigint`s (RFC 0045). */
  bigint?: boolean;
  /** The `elyra` crate's version, in a debug build (RFC 0057). */
  version?: string;
}

/**
 * This runtime's release, bumped with the rest (`docs/releasing.md`); a test
 * holds it to `package.json`'s.
 */
export const VERSION = "0.78.0";

const ORIGIN: string = (globalThis as { __ELYRA__?: ElyraGlobal }).__ELYRA__?.origin ?? "elyra://localhost";
const CMD_BASE = `${ORIGIN}/__cmd/`;
const EVENTS_URL = `${ORIGIN}/__events`;

const IPC_TOKEN: string =
  (globalThis as { __ELYRA__?: ElyraGlobal }).__ELYRA__?.token ?? "";

/**
 * A debug build's shell says its release; the runtime from another one
 * shares routes and payloads it may not have (RFC 0057). Said once, at load.
 */
export function versionMismatch(shell: string | undefined, runtime: string = VERSION): string | null {
  if (!shell || shell === runtime) return null;
  return (
    `@elyra/runtime is ${runtime}, the app's elyra crate ${shell}: the page and the shell may not agree. ` +
    `Run \`rata upgrade ${shell}\`, then \`rata check\`.`
  );
}
{
  const said = versionMismatch((globalThis as { __ELYRA__?: ElyraGlobal }).__ELYRA__?.version);
  if (said) console.warn(said);
}

/**
 * `App::codegen_bigint()` (RFC 0045): 64-bit integers on the wire are
 * `bigint`s in the page, and a `bigint` argument is sent as one.
 */
const BIGINT: boolean = (globalThis as { __ELYRA__?: ElyraGlobal }).__ELYRA__?.bigint === true;
const ENCODE = BIGINT ? { useBigInt64: true } : undefined;
const DECODE = BIGINT ? { useBigInt64: true, mapKeyConverter: mapKey } : undefined;

/**
 * A map key as an object can hold it. With the bigint policy an integer key
 * past 2^32 decodes as a `bigint`, which isn't one: it's keyed by its exact
 * digits, as a `HashMap<u64, T>` is typed (`{ [key in string]: T }`).
 */
function mapKey(key: unknown): string | number {
  if (typeof key === "bigint") return String(key);
  if (typeof key === "string" || typeof key === "number") return key;
  throw new Error(`a map key must be a string or a number, not ${typeof key}`);
}

/** MessagePack out, with the app's number policy. */
function pack(value: unknown): ReturnType<typeof encode> {
  return encode(value, ENCODE);
}

/** MessagePack in, with the app's number policy. */
function unpack(bytes: Parameters<typeof decode>[0]): unknown {
  return decode(bytes, DECODE);
}

/**
 * Where a value's wide integers are (RFC 0045): `1` is one, `[shape]` each
 * item of an array, `{ field: shape }` an object's fields (`"*"`: every
 * value of a map). `rata codegen` writes them; {@link wide} applies them.
 */
export type WideShape = 1 | WideShape[] | { [key: string]: WideShape };

/**
 * Turn the integers `shape` points at into `bigint`s, in place: MessagePack
 * sends a small `i64` as a small integer, which decodes as a `number`. A
 * `bigint` already (a wide value), a `null` and anything the shape doesn't
 * reach are left as they are.
 */
export function wide<T = unknown>(shape: WideShape): (value: unknown) => T {
  return (value) => widen(value, shape) as T;
}

function widen(value: unknown, shape: WideShape): unknown {
  if (value === null || value === undefined) return value;
  if (shape === 1) {
    return typeof value === "number" && Number.isInteger(value) ? BigInt(value) : value;
  }
  if (typeof value !== "object") return value;
  const record = value as Record<string, unknown>;
  if (Array.isArray(shape)) {
    if (Array.isArray(value)) {
      for (let i = 0; i < value.length; i++) value[i] = widen(value[i], shape[0]!);
    }
    return value;
  }
  for (const [key, inner] of Object.entries(shape)) {
    if (key === "*") {
      for (const k of Object.keys(record)) record[k] = widen(record[k], inner);
    } else if (key in record) {
      record[key] = widen(record[key], inner);
    }
  }
  return value;
}

let bigintWarned = false;

/**
 * The bindings say which number policy they were generated with; the shell
 * says the app's. When they differ (bindings from before
 * `App::codegen_bigint()`, or after it was taken out), say so once:
 * `rata codegen` makes them agree.
 */
export function bigintPolicy(bindings: boolean): void {
  if (bindings === BIGINT || bigintWarned) return;
  bigintWarned = true;
  console.warn(
    bindings
      ? "@elyra/runtime: the bindings use bigint, but the app doesn't call codegen_bigint(); run `rata codegen`."
      : "@elyra/runtime: the app calls codegen_bigint(), but the bindings don't use bigint; run `rata codegen`.",
  );
}

/** A random id for this document, so the shell can keep a queue per window. */
const CLIENT_ID: string = (() => {
  const uuid = globalThis.crypto?.randomUUID?.();
  if (uuid) return uuid;
  return `c-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
})();

/**
 * Thrown when the shell refuses a request at the security gate: a missing or
 * wrong IPC token, a capability the app hasn't granted the frontend, or a
 * command's own `#[command(can = "…")]` ability.
 */
export class ForbiddenError extends Error {
  /** The shell's own explanation — which token, capability or ability was refused. */
  readonly detail: string;

  constructor(url: string, detail?: string) {
    // The shell always says which gate refused; falling back to the token
    // wording only when it said nothing keeps a capability or ability denial
    // from being reported as a token problem.
    const reason = detail?.trim() || "missing or invalid IPC token";
    const hint = /token/i.test(reason)
      ? `The IPC token is injected only into pages the app itself loaded. ` +
        `Only pages loaded by the app can call native APIs.`
      : `The app has not granted this to the frontend — see App::allow_frontend / App::allow_ability.`;
    super(`elyra IPC rejected (403) for ${url}: ${reason}. ${hint}`);
    this.name = "ForbiddenError";
    this.detail = reason;
  }
}

/** `fetch` against the shell, with the IPC token + client id attached. */
async function ipcFetch(url: string, init: RequestInit = {}): Promise<Response> {
  const headers = new Headers(init.headers);
  if (IPC_TOKEN) headers.set("x-elyra-token", IPC_TOKEN);
  headers.set("x-elyra-client-id", CLIENT_ID);
  const res = await fetch(url, { ...init, headers });
  if (res.status === 403 && res.headers.get("x-elyra-error-kind") === "forbidden") {
    // The body names the gate that refused; without it every 403 reads as a
    // token problem, which sends you looking in the wrong place.
    const detail = await res.text().catch(() => "");
    throw new ForbiddenError(url, detail);
  }
  return res;
}

/** Thrown when a command returns an error status. */
export class CommandError extends Error {
  constructor(
    public readonly command: string,
    message: string,
    /** `command` | `validation` | `panic` | `cancelled` | `forbidden` | … */
    public readonly kind: string = "command",
    /** The raw error body, unwrapped (useful for structured errors). */
    public readonly detail: string = message,
  ) {
    super(`elyra command "${command}" failed: ${message}`);
    this.name = "CommandError";
  }
}

/**
 * Thrown when a command returned a Laravel-style validation bag
 * (`elyra::validation::ValidationErrors`). `errors` is the field -> messages map.
 */
export class ValidationError extends CommandError {
  constructor(
    command: string,
    public readonly errors: ValidationErrorBag,
    detail: string,
  ) {
    super(command, Object.keys(errors).join(", "), "validation", detail);
    this.name = "ValidationError";
  }
}

/** Build the right error type from a failed command response. */
async function commandError(command: string, res: Response): Promise<CommandError> {
  const detail = await res.text();
  const kind = res.headers.get("x-elyra-error-kind") ?? "command";
  if (kind === "validation") {
    try {
      const bag = JSON.parse(detail) as ValidationErrorBag;
      return new ValidationError(command, bag, detail);
    } catch {
      // fall through to a plain command error
    }
  }
  return new CommandError(command, detail, kind, detail);
}

/**
 * Invoke a Rust `#[command]` by name.
 *
 * @example
 * const greeting = await invoke<string>("greet", "World");
 * const sum = await invoke<number>("add", 2, 3);
 */
export async function invoke<T = unknown>(
  command: string,
  ...args: unknown[]
): Promise<T> {
  const res = await ipcFetch(CMD_BASE + command, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(args), // compact array of arguments
  });

  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw await commandError(command, res);
  }

  const buf = new Uint8Array(await res.arrayBuffer());
  return unpack(buf) as T;
}

let __reqSeq = 0;

/**
 * Like {@link invoke}, but cancellable: returns the pending `result`, a stable
 * `id`, and a `cancel()` that aborts the command on the Rust side (the task is
 * dropped at its next await point). Ideal for slow commands you want to stop when
 * a component unmounts. Cancelling rejects `result` with a `CommandError`.
 *
 * ```ts
 * const job = invokeCancellable<Report>("build_report", opts);
 * onDestroy(() => job.cancel());
 * const report = await job.result;
 * ```
 */
export function invokeCancellable<T = unknown>(
  command: string,
  ...args: unknown[]
): { id: string; result: Promise<T>; cancel: () => Promise<void> } {
  const id = `${Date.now()}-${++__reqSeq}`;
  const result = (async () => {
    const res = await ipcFetch(CMD_BASE + command, {
      method: "POST",
      headers: {
        "content-type": "application/msgpack",
        "x-elyra-request-id": id,
      },
      body: pack(args),
    });
    if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
      throw await commandError(command, res);
    }
    return unpack(new Uint8Array(await res.arrayBuffer())) as T;
  })();
  const cancel = async () => {
    await ipcFetch(`${ORIGIN}/__cancel`, {
      method: "POST",
      headers: { "content-type": "application/msgpack" },
      body: pack(id),
    });
  };
  return { id, result, cancel };
}

/** A Laravel-style validation error bag: field name -> messages. */
export interface ValidationErrorBag {
  [field: string]: string[];
}

/**
 * Extract a {@link ValidationErrorBag} from a rejected command (a command that
 * returned `ValidationErrors` from `elyra::validation`). Returns `null` when the
 * error isn't a validation bag.
 *
 * ```ts
 * try {
 *   await api.create_account({ email, age });
 * } catch (e) {
 *   const errors = validationErrors(e);
 *   if (errors?.email) showFieldError("email", errors.email[0]);
 * }
 * ```
 */
export function validationErrors(err: unknown): ValidationErrorBag | null {
  // The typed path: the shell marks validation failures with
  // `x-elyra-error-kind: validation`, so no string sniffing is needed.
  if (err instanceof ValidationError) return err.errors;
  const message =
    err instanceof CommandError ? err.detail : err instanceof Error ? err.message : null;
  if (!message) return null;
  try {
    const parsed = JSON.parse(message);
    if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
      return parsed as ValidationErrorBag;
    }
  } catch {
    // not JSON -> not a validation bag
  }
  return null;
}

// --- Event bus (Rust -> frontend), one multiplexed long-poll connection -----

type Handler = (value: unknown) => void;

const subscribers = new Map<string, Set<Handler>>();
const lastValue = new Map<string, unknown>();
let pumping = false;

function dispatch(name: string, value: unknown) {
  lastValue.set(name, value);
  const set = subscribers.get(name);
  if (set) for (const handler of set) handler(value);
}

/**
 * Whether the page runs in the Elyra shell, which says so before any page
 * script (`__ELYRA__`). Outside it (a component reference in a browser, a test
 * page) there's no `/__events` to wait on: nothing is pumped, rather than a
 * request that fails every two seconds for as long as the page is open.
 */
const inShell = (): boolean => (globalThis as { __ELYRA__?: ElyraGlobal }).__ELYRA__ !== undefined;

async function pump() {
  pumping = true;
  let backoff = 0;
  while (subscribers.size > 0) {
    try {
      const res = await ipcFetch(EVENTS_URL, { headers: { accept: "application/msgpack" } });
      if (!res.ok) throw new Error(`events ${res.status}`);
      const batch = unpack(new Uint8Array(await res.arrayBuffer())) as [string, unknown][];
      for (const [name, value] of batch) dispatch(name, value);
      backoff = 0;
    } catch (err) {
      // A refused gate will never start working on its own — stop instead of
      // hammering the shell with a request it has already answered.
      if (err instanceof ForbiddenError) {
        console.error(err.message);
        break;
      }
      // Window closing or transient failure — back off, then retry.
      backoff = Math.min(backoff ? backoff * 2 : 100, 2000);
      await new Promise((r) => setTimeout(r, backoff));
    }
  }
  pumping = false;
}

/**
 * A server-pushed event channel. The return value is a Svelte-readable store,
 * so `$channel("cursor")` works directly in a component; it is also usable
 * standalone via `.subscribe(handler)`.
 *
 * @example
 * // In a .svelte component:
 * const ticks = channel<number>("tick");
 * // ...then use `$ticks` in markup.
 *
 * @example
 * const unsubscribe = channel<number>("tick").subscribe((n) => console.log(n));
 */
export function channel<T = unknown>(name: string): {
  subscribe: (handler: (value: T | undefined) => void) => () => void;
} {
  return {
    subscribe(handler: (value: T | undefined) => void) {
      // Svelte store contract: emit the current value immediately.
      handler(lastValue.get(name) as T | undefined);

      let set = subscribers.get(name);
      if (!set) subscribers.set(name, (set = new Set()));
      set.add(handler as Handler);

      if (!pumping && inShell()) void pump();

      return () => {
        const s = subscribers.get(name);
        if (!s) return;
        s.delete(handler as Handler);
        if (s.size === 0) subscribers.delete(name);
      };
    },
  };
}

// --- Live queries (Rust -> frontend, re-run on change) ----------------------

/**
 * The state of a live query: the latest result, the latest re-run's failure
 * (the previous `value` is kept), and whether the first result is still on
 * its way.
 */
export interface Live<T> {
  value: T | undefined;
  error: CommandError | null;
  loading: boolean;
}

/** A Svelte-readable store: `$store` in a component, or `.subscribe(fn)`. */
export interface LiveStore<T> {
  subscribe(run: (state: Live<T>) => void): () => void;
}

/** An update on `elyra:live:<id>`: a new result, or a failed re-run. */
interface LiveUpdate {
  value?: unknown;
  error?: { message: string; kind: string };
}

/**
 * Subscribe to a `#[command(live)]`: the store holds its result, and Rust
 * pushes a new one whenever the data the command read changes — in this window
 * or any other. Prefer the typed `live.*` from the generated bindings.
 *
 * The subscription opens with the first listener and closes with the last, so
 * a component's `$store` is all it takes:
 *
 * ```svelte
 * <script>
 *   import { live } from "./bindings";
 *   const customers = $derived(live.customers_index(query));
 * </script>
 * {#each $customers.value?.data ?? [] as c (c.id)}…{/each}
 * ```
 */
export function live<T = unknown>(command: string, ...args: unknown[]): LiveStore<T> {
  return openLive<T>(command, args, (value) => value as T);
}

/**
 * {@link live}, with each value passed through `map` first: the bindings'
 * `live.*` turn a result's wide integers into `bigint`s with it (RFC 0045).
 */
export function liveWith<T = unknown>(
  map: (value: unknown) => T,
  command: string,
  ...args: unknown[]
): LiveStore<T> {
  return openLive<T>(command, args, map);
}

function openLive<T>(command: string, args: unknown[], map: (value: unknown) => T): LiveStore<T> {
  let state: Live<T> = { value: undefined, error: null, loading: true };
  const listeners = new Set<(state: Live<T>) => void>();
  let id: string | null = null;
  let stopChannel: (() => void) | null = null;
  // Bumped on every open and close, so an answer to an earlier open (all
  // listeners left, maybe came back) is recognised as stale.
  let generation = 0;

  const set = (next: Partial<Live<T>>) => {
    state = { ...state, ...next };
    for (const listener of listeners) listener(state);
  };

  const open = async () => {
    const mine = ++generation;
    try {
      const res = await ipcFetch(`${ORIGIN}/__live/${command}`, {
        method: "POST",
        headers: { "content-type": "application/msgpack" },
        body: pack(args),
      });
      if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
        const error = await commandError(command, res);
        if (mine === generation) set({ error, loading: false });
        return;
      }
      const opened = unpack(new Uint8Array(await res.arrayBuffer())) as {
        id: string;
        value: T;
      };
      if (mine !== generation) {
        // Every listener left while it was opening: close it right away.
        void stop(opened.id);
        return;
      }
      id = opened.id;
      set({ value: map(opened.value), error: null, loading: false });
      stopChannel = channel<LiveUpdate>(`elyra:live:${opened.id}`).subscribe((update) => {
        if (!update) return; // the channel's initial (empty) value
        if (update.error) {
          const { message, kind } = update.error;
          set({
            error:
              kind === "validation"
                ? new ValidationError(command, safeBag(message), message)
                : new CommandError(command, message, kind, message),
          });
        } else {
          set({ value: map(update.value), error: null });
        }
      });
    } catch (err) {
      if (mine === generation) set({ error: err as CommandError, loading: false });
    }
  };

  const stop = async (subscription: string) => {
    try {
      await ipcFetch(`${ORIGIN}/__live-stop`, {
        method: "POST",
        headers: { "content-type": "application/msgpack" },
        body: pack(subscription),
      });
    } catch {
      // The window is going away anyway; the shell drops it with the window.
    }
  };

  const close = () => {
    generation++;
    stopChannel?.();
    stopChannel = null;
    if (id) void stop(id);
    id = null;
    state = { value: undefined, error: null, loading: true };
  };

  return {
    subscribe(run) {
      listeners.add(run);
      run(state);
      if (listeners.size === 1) void open();
      return () => {
        listeners.delete(run);
        if (listeners.size === 0) close();
      };
    },
  };
}

/** A validation bag from an error message, or an empty one. */
function safeBag(message: string): ValidationErrorBag {
  try {
    return JSON.parse(message) as ValidationErrorBag;
  } catch {
    return {};
  }
}

// --- About dialog (framework built-in) --------------------------------------
//
// Metadata is set on the Rust `App::about(...)` builder and served at
// `/__about`. On macOS the standard "About <App>" menu item emits an
// `elyra:about` event that this module listens for; call `openAbout()` directly
// to open it from a button on any platform.

/** App metadata behind the About dialog (mirrors Rust `AboutInfo`). */
export interface AboutInfo {
  name: string;
  version: string;
  description?: string;
  website?: string | null;
  repository?: string | null;
  author?: string | null;
  author_url?: string | null;
  icon?: string | null;
}

const ABOUT_URL = `${ORIGIN}/__about`;

async function fetchAbout(): Promise<AboutInfo> {
  const res = await ipcFetch(ABOUT_URL, { headers: { accept: "application/msgpack" } });
  if (!res.ok) throw new Error(`about ${res.status}`);
  return unpack(new Uint8Array(await res.arrayBuffer())) as AboutInfo;
}

const DEFAULT_ICON = `<svg class="elyra-about-icon" viewBox="0 0 72 72" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
  <defs><linearGradient id="elyra-mark" x1="0" y1="0" x2="1" y2="1">
    <stop offset="0" stop-color="#fdba74"/><stop offset="1" stop-color="#f97316"/>
  </linearGradient></defs>
  <rect width="72" height="72" rx="18" fill="#1a1b26"/>
  <g stroke="url(#elyra-mark)" stroke-width="3.5" fill="url(#elyra-mark)">
    <line x1="36" y1="22" x2="22" y2="48"/><line x1="36" y1="22" x2="50" y2="48"/><line x1="22" y1="48" x2="50" y2="48"/>
    <circle cx="36" cy="22" r="6.5"/><circle cx="22" cy="48" r="6.5"/><circle cx="50" cy="48" r="6.5"/>
  </g>
</svg>`;

let aboutStyleInjected = false;
function injectAboutStyle(): void {
  if (aboutStyleInjected) return;
  aboutStyleInjected = true;
  const style = document.createElement("style");
  style.textContent = `
.elyra-about-overlay{position:fixed;inset:0;z-index:2147483000;display:flex;align-items:center;justify-content:center;background:var(--elyra-overlay,rgba(0,0,0,.55));backdrop-filter:blur(2px);font:14px/1.5 system-ui,-apple-system,sans-serif}
.elyra-about-card{width:360px;max-width:calc(100vw - 40px);box-sizing:border-box;padding:28px 24px 20px;border-radius:18px;text-align:center;background:var(--elyra-raised,var(--surface,var(--panel,#1e2030)));color:var(--elyra-text,var(--text,#c0caf5));border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.08)));box-shadow:var(--elyra-shadow,0 24px 60px rgba(0,0,0,.5))}
.elyra-about-icon{width:72px;height:72px;border-radius:16px;display:block;margin:0 auto 14px}
.elyra-about-name{font-size:20px;font-weight:700;letter-spacing:-.01em}
.elyra-about-version{margin-top:2px;color:var(--elyra-muted,var(--muted,var(--text-dim,#8387a2)));font-size:13px}
.elyra-about-desc{margin:14px 4px 18px;color:var(--elyra-muted,var(--muted,var(--text-dim,#9aa0bd)));font-size:13px}
.elyra-about-rows{display:flex;flex-direction:column;gap:8px;text-align:center}
.elyra-about-row{padding:10px 12px;border-radius:10px;background:var(--elyra-bg,var(--bg,#16161e));border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.06)))}
.elyra-about-label{font-size:10px;font-weight:600;letter-spacing:.09em;text-transform:uppercase;color:var(--elyra-muted,var(--muted,var(--text-dim,#8387a2)))}
.elyra-about-author{margin-top:3px;color:var(--elyra-text,var(--text,#c0caf5));font-size:13px}
.elyra-about-link{margin-top:2px;background:none;border:0;padding:0;cursor:pointer;font:inherit;color:var(--elyra-accent,var(--accent,#7aa2f7))}
.elyra-about-link:hover{text-decoration:underline}
.elyra-about-overlay{animation:elyra-fade var(--elyra-duration,180ms) var(--elyra-ease,cubic-bezier(.2,0,0,1))}
.elyra-about-card{animation:elyra-rise var(--elyra-duration,180ms) var(--elyra-ease,cubic-bezier(.2,0,0,1))}
@keyframes elyra-fade{from{opacity:0}}
@keyframes elyra-rise{from{opacity:0;transform:translateY(6px) scale(.98)}}
@media (prefers-reduced-motion:reduce){.elyra-about-overlay,.elyra-about-card{animation:none}}
.elyra-about-close{margin-top:20px;padding:8px 22px;border-radius:9px;border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.1)));background:var(--elyra-bg,var(--bg,#16161e));color:var(--elyra-text,var(--text,#c0caf5));font:inherit;cursor:pointer}
.elyra-about-close:hover{border-color:var(--elyra-accent,var(--accent,#7aa2f7))}
`;
  document.head.appendChild(style);
}

let currentAbout: HTMLElement | null = null;

function escapeHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c] as string,
  );
}

function linkButton(value: string): string {
  return `<button class="elyra-about-link" type="button" data-copy="${escapeHtml(value)}">${escapeHtml(value)}</button>`;
}

function row(label: string, valueHtml: string): string {
  return `<div class="elyra-about-row"><div class="elyra-about-label">${escapeHtml(label)}</div>${valueHtml}</div>`;
}

function onAboutKeydown(e: KeyboardEvent): void {
  if (e.key === "Escape") {
    // Handled: a popover stays open (RFC 0019).
    e.preventDefault();
    closeAbout();
  }
}

/** Close the About dialog if open. */
export function closeAbout(): void {
  if (!currentAbout) return;
  document.removeEventListener("keydown", onAboutKeydown);
  currentAbout.remove();
  currentAbout = null;
}

/**
 * Open the framework's built-in About dialog. Without an argument it fetches
 * the app's metadata from the Rust side (`App::about(...)`).
 */
export async function openAbout(info?: AboutInfo): Promise<void> {
  if (typeof document === "undefined") return;
  const data = info ?? (await fetchAbout());
  closeAbout();
  injectAboutStyle();

  const rows: string[] = [];
  if (data.website) rows.push(row(say("about", "website"), linkButton(data.website)));
  if (data.repository) rows.push(row(say("about", "github"), linkButton(data.repository)));
  if (data.author) {
    const url = data.author_url ? ` · ${linkButton(data.author_url)}` : "";
    rows.push(row(say("about", "developedBy"), `<div class="elyra-about-author">${escapeHtml(data.author)}${url}</div>`));
  }

  const overlay = document.createElement("div");
  overlay.className = "elyra-about-overlay";
  overlay.addEventListener("click", (e) => {
    if (e.target === overlay) closeAbout();
  });

  const card = document.createElement("div");
  card.className = "elyra-about-card";
  card.setAttribute("role", "dialog");
  card.setAttribute("aria-modal", "true");
  card.innerHTML = `
    ${data.icon ? `<img class="elyra-about-icon" src="${escapeHtml(data.icon)}" alt="" />` : DEFAULT_ICON}
    <div class="elyra-about-name">${escapeHtml(data.name)}</div>
    <div class="elyra-about-version">${escapeHtml(say("about", "version", { version: data.version }))}</div>
    ${data.description ? `<p class="elyra-about-desc">${escapeHtml(data.description)}</p>` : ""}
    ${rows.length ? `<div class="elyra-about-rows">${rows.join("")}</div>` : ""}
    <button class="elyra-about-close" type="button">${escapeHtml(say("about", "close"))}</button>
  `;

  card.querySelector(".elyra-about-close")?.addEventListener("click", closeAbout);
  card.querySelectorAll<HTMLButtonElement>("[data-copy]").forEach((el) => {
    el.addEventListener("click", async () => {
      const value = el.getAttribute("data-copy") ?? "";
      try {
        await navigator.clipboard.writeText(value);
        const original = el.textContent;
        el.textContent = say("about", "copied");
        setTimeout(() => {
          el.textContent = original;
        }, 1200);
      } catch {
        /* clipboard unavailable — ignore */
      }
    });
  });

  overlay.appendChild(card);
  document.body.appendChild(overlay);
  currentAbout = overlay;
  document.addEventListener("keydown", onAboutKeydown);
}

// Auto-wire the macOS "About <App>" menu item: open the dialog when the shell
// emits `elyra:about`. Importing @elyra/runtime is enough to make it work.
if (typeof document !== "undefined") {
  channel<AboutInfo>("elyra:about").subscribe((info) => {
    if (info) void openAbout(info);
  });
}

// --- Update toast (framework built-in) --------------------------------------
//
// Enabled by `App::updater(...)` (the `updater` feature). The shell checks
// silently (with `auto_check`) and streams progress on the `elyra:update`
// channel; this module renders a toast. Installing and restarting are one step
// for a manifest URL (available -> install & restart), and two for an update
// from the backend (RFC 0024: available -> install -> ready -> restart), so a
// chat app isn't restarted mid-sentence. Call `checkForUpdate()` from a
// menu/button for a manual check.

/** Result of an update check (mirrors Rust `UpdateCheck`). */
export interface UpdateCheck {
  available: boolean;
  version?: string;
  notes?: string;
  error?: string;
  /** Installed, and waiting for a restart (RFC 0024). */
  ready?: boolean;
  /** `"ask"`: installing doesn't restart, `restartToUpdate()` does; `"now"`: it does. */
  restart?: "ask" | "now";
}

interface UpdatePhaseEvent {
  phase: "available" | "downloading" | "ready" | "error" | "up-to-date";
  version?: string;
  notes?: string;
  progress?: number;
  message?: string;
  restart?: "ask" | "now";
}

interface UpdateState {
  phase: "available" | "downloading" | "ready" | "error";
  version?: string;
  notes?: string;
  progress?: number;
  message?: string;
  notesOpen?: boolean;
  restart?: "ask" | "now";
}

/**
 * The toast's words. `:version`, `:percent` and `:message` are filled in.
 * Each is also looked up in the app's translations as `elyra.update.<key>`
 * (`elyra.update.install`, …) when its catalog is loaded; `setUpdateTexts`
 * wins over both.
 */
export interface UpdateTexts {
  available: string;
  whatsNew: string;
  hideNotes: string;
  /** Two steps: download, verify and put in place, without restarting. */
  install: string;
  /** One step: install, then restart at once. */
  installAndRestart: string;
  later: string;
  downloading: string;
  /** One step: ready, and restarting now. */
  restarting: string;
  /** Two steps: in place, waiting for the user's Restart. */
  installed: string;
  restart: string;
  failed: string;
  dismiss: string;
}

const defaultUpdateTexts: UpdateTexts = {
  available: "Update available: :version",
  whatsNew: "What's new",
  hideNotes: "Hide notes",
  install: "Install",
  installAndRestart: "Install & restart",
  later: "Later",
  downloading: "Downloading update\u2026 :percent%",
  restarting: "Update ready \u2014 restarting\u2026",
  installed: ":version is installed. Restart to use it.",
  restart: "Restart",
  failed: "Update failed: :message",
  dismiss: "Dismiss",
};

let updateTexts: Partial<UpdateTexts> = {};

/** Replace some or all of the toast's words (`$t(..)` results, say). */
export function setUpdateTexts(texts: Partial<UpdateTexts>): void {
  updateTexts = { ...updateTexts, ...texts };
  if (updateEl) renderUpdate();
}

/** One of the toast's words: the app's, else its translation, else English. */
function updateText(key: keyof UpdateTexts): string {
  loadQuietly();
  return updateTexts[key] ?? catalog?.messages[`elyra.update.${key}`] ?? defaultUpdateTexts[key];
}

/** Ask the Rust side whether a newer release exists. Shows the toast if so. */
export async function checkForUpdate(): Promise<UpdateCheck> {
  const res = await ipcFetch(`${ORIGIN}/__update/check`, {
    headers: { accept: "application/msgpack" },
  });
  if (!res.ok) throw new Error(`update check ${res.status}`);
  const data = unpack(new Uint8Array(await res.arrayBuffer())) as UpdateCheck;
  if (data.ready) showUpdate({ phase: "ready", version: data.version, restart: data.restart });
  else if (data.available)
    showUpdate({ phase: "available", version: data.version, notes: data.notes, restart: data.restart });
  return data;
}

/**
 * Download, verify and put the update in place (progress arrives via events).
 * For an update from the backend that's all; `restartToUpdate()` relaunches.
 */
export async function installUpdate(): Promise<void> {
  showUpdate({ phase: "downloading", progress: 0 });
  await ipcFetch(`${ORIGIN}/__update/install`, { method: "POST" });
}

/** Start the installed version and quit this one (RFC 0024). */
export async function restartToUpdate(): Promise<void> {
  const res = await ipcFetch(`${ORIGIN}/__update/restart`, { method: "POST" });
  if (!res.ok || res.headers.get("x-elyra-status") === "error") {
    throw new Error(`restart to update failed: ${await res.text()}`);
  }
}

let updateStyleInjected = false;
function injectUpdateStyle(): void {
  if (updateStyleInjected) return;
  updateStyleInjected = true;
  const style = document.createElement("style");
  style.textContent = `
.elyra-update-toast{position:fixed;left:50%;bottom:24px;transform:translateX(-50%);z-index:2147482000;box-sizing:border-box;max-width:min(560px,calc(100vw - 32px));padding:12px 16px;border-radius:12px;font:13px/1.5 system-ui,-apple-system,sans-serif;background:var(--elyra-raised,var(--surface,var(--panel,#1e2030)));color:var(--elyra-text,var(--text,#c0caf5));border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.1)));box-shadow:var(--elyra-shadow,0 16px 40px rgba(0,0,0,.5))}
.elyra-update-toast .eu-row{display:flex;align-items:center;gap:10px;flex-wrap:wrap}
.elyra-update-toast .eu-spacer{flex:1}
.elyra-update-toast .eu-err{color:var(--elyra-danger,#f7768e)}
.elyra-update-toast .eu-btn{padding:6px 12px;border-radius:8px;border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.12)));background:var(--elyra-bg,var(--bg,#16161e));color:var(--elyra-text,var(--text,#c0caf5));font:inherit;cursor:pointer}
.elyra-update-toast .eu-btn:hover{border-color:var(--elyra-accent,var(--accent,#7aa2f7))}
.elyra-update-toast .eu-primary{background:var(--elyra-accent,var(--accent,#7aa2f7));border-color:var(--elyra-accent,var(--accent,#7aa2f7));color:var(--elyra-on-accent,#0b0b12);font-weight:600}
.elyra-update-toast .eu-link{background:none;border:0;padding:0;color:var(--elyra-accent,var(--accent,#7aa2f7));cursor:pointer;font:inherit}
.elyra-update-toast .eu-link:hover{text-decoration:underline}
.elyra-update-toast .eu-bar{margin-top:8px;height:6px;border-radius:3px;background:var(--elyra-bg,var(--bg,#16161e));overflow:hidden}
.elyra-update-toast .eu-bar-fill{height:100%;background:var(--elyra-accent,var(--accent,#7aa2f7));transition:width var(--elyra-duration,180ms) var(--elyra-ease,cubic-bezier(.2,0,0,1))}
.elyra-update-toast .eu-notes{margin-top:10px;max-height:220px;overflow:auto;background:var(--elyra-bg,var(--bg,#16161e));border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.08)));border-radius:8px;padding:8px 12px;font-size:12px;white-space:pre-wrap}
.elyra-update-toast{animation:elyra-up var(--elyra-duration,180ms) var(--elyra-ease,cubic-bezier(.2,0,0,1))}
@keyframes elyra-up{from{opacity:0;transform:translate(-50%,8px)}}
@media (prefers-reduced-motion:reduce){.elyra-update-toast,.elyra-update-toast .eu-bar-fill{animation:none;transition:none}}
`;
  document.head.appendChild(style);
}

let updateState: UpdateState | null = null;
let updateEl: HTMLElement | null = null;

/** Dismiss the update toast. */
export function dismissUpdate(): void {
  updateState = null;
  if (updateEl) {
    updateEl.remove();
    updateEl = null;
  }
}

function showUpdate(next: Partial<UpdateState> & { phase: UpdateState["phase"] }): void {
  updateState = { ...(updateState ?? {}), ...next };
  if (typeof document !== "undefined") renderUpdate();
}

/** A text, escaped, with `:version` in bold. */
function updateLine(key: keyof UpdateTexts, params: TranslationParams = {}): string {
  const escaped: TranslationParams = {};
  for (const [name, value] of Object.entries(params)) escaped[name] = escapeHtml(String(value));
  if (params.version !== undefined) escaped.version = `<strong>v${escapeHtml(String(params.version))}</strong>`;
  return fill(escapeHtml(updateText(key)), escaped);
}

/** @internal Exported for tests: the toast's markup for a state. */
export function updateToastHtml(s: UpdateState): string {
  const button = (act: string, key: keyof UpdateTexts, primary = false) =>
    `<button class="eu-btn${primary ? " eu-primary" : ""}" data-act="${act}">${escapeHtml(updateText(key))}</button>`;
  if (s.phase === "downloading") {
    const pct = s.progress ?? 0;
    return `<div class="eu-row"><span>\u2193 ${updateLine("downloading", { percent: pct })}</span></div><div class="eu-bar"><div class="eu-bar-fill" style="width:${pct}%"></div></div>`;
  }
  if (s.phase === "ready" && s.restart === "ask") {
    return (
      `<div class="eu-row"><span>\u2713 ${updateLine("installed", { version: s.version ?? "" })}</span>` +
      `<span class="eu-spacer"></span>${button("restart", "restart", true)}${button("later", "later")}</div>`
    );
  }
  if (s.phase === "ready") {
    return `<div class="eu-row"><span>\u2713 ${updateLine("restarting")}</span></div>`;
  }
  if (s.phase === "error") {
    return `<div class="eu-row"><span class="eu-err">${updateLine("failed", { message: s.message ?? "" })}</span>${button("dismiss", "dismiss")}</div>`;
  }
  return (
    `<div class="eu-row"><span>\u2191 ${updateLine("available", { version: s.version ?? "" })}</span>` +
    (s.notes ? `<button class="eu-link" data-act="notes">${escapeHtml(updateText(s.notesOpen ? "hideNotes" : "whatsNew"))}</button>` : "") +
    `<span class="eu-spacer"></span>${button("install", s.restart === "ask" ? "install" : "installAndRestart", true)}${button("later", "later")}</div>` +
    (s.notesOpen && s.notes ? `<div class="eu-notes">${escapeHtml(s.notes)}</div>` : "")
  );
}

function renderUpdate(): void {
  if (!updateState) return;
  injectUpdateStyle();
  if (!updateEl) {
    updateEl = document.createElement("div");
    updateEl.className = "elyra-update-toast";
    updateEl.setAttribute("role", "status");
    document.body.appendChild(updateEl);
  }
  updateEl.innerHTML = updateToastHtml(updateState);
  updateEl.querySelectorAll<HTMLElement>("[data-act]").forEach((el) => {
    el.addEventListener("click", () => {
      switch (el.getAttribute("data-act")) {
        case "install":
          void installUpdate();
          break;
        case "restart":
          void restartToUpdate().catch((e: unknown) =>
            showUpdate({ phase: "error", message: e instanceof Error ? e.message : String(e) }),
          );
          break;
        case "later":
        case "dismiss":
          dismissUpdate();
          break;
        case "notes":
          if (updateState) {
            updateState.notesOpen = !updateState.notesOpen;
            renderUpdate();
          }
          break;
      }
    });
  });
}

/** @internal Exported for tests: what an `elyra:update` event does to the toast. */
export function __onUpdateEvent(ev: UpdatePhaseEvent | undefined): UpdateState | null {
  if (!ev) return updateState;
  switch (ev.phase) {
    case "available":
      showUpdate({ phase: "available", version: ev.version, notes: ev.notes, notesOpen: false, restart: ev.restart });
      break;
    case "downloading":
      showUpdate({ phase: "downloading", progress: ev.progress ?? 0 });
      break;
    case "ready":
      showUpdate({ phase: "ready", version: ev.version ?? updateState?.version, restart: ev.restart });
      break;
    case "error":
      showUpdate({ phase: "error", message: ev.message });
      break;
    case "up-to-date":
      // Nothing to offer any more (another server, signed out): an offer
      // or a download in flight goes; an installed update stays.
      if (updateState && updateState.phase !== "ready") dismissUpdate();
      break;
  }
  return updateState;
}

if (typeof document !== "undefined") {
  channel<UpdatePhaseEvent>("elyra:update").subscribe((ev) => {
    __onUpdateEvent(ev);
  });
}

// --- Native system integration (the `system` feature) -----------------------
//
// Thin wrappers over the shell's `/__sys/*` endpoints. Available when the app is
// built with elyra's `system` feature (dialogs, shell-open, clipboard,
// notifications, paths).

async function sys<T>(op: string, arg?: unknown): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__sys/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(arg ?? null),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw new Error(`elyra system "${op}" failed: ${await res.text()}`);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

/** How the user chose a file, which is what a command may do with it. */
export type FileChoice = "open" | "save" | "folder" | "document";

/**
 * A file (or folder) the user chose in a dialog or dropped on a window
 * (RFC 0009). Pass it to a command whose argument is a `ChosenFile`: the
 * command gets the file the user chose, by `id`. A path the user didn't
 * choose can't be passed. `path` and `name` are for display.
 */
export interface ChosenFile {
  /** The grant, valid for this run of the app. */
  id: string;
  path: string;
  name: string;
  /**
   * `open` (picked or dropped: read it), `save` (write it), `folder`, or
   * `document` (opened from the OS: read it and save it back).
   */
  kind: FileChoice;
}

/** A name + extensions filter for the file dialogs. */
export interface DialogFilter {
  name: string;
  extensions: string[];
}

export interface OpenDialogOptions {
  title?: string;
  /** Pick directories instead of files. */
  directory?: boolean;
  /** Allow selecting more than one entry. */
  multiple?: boolean;
  filters?: DialogFilter[];
  /** Directory to open the dialog at. */
  startDir?: string;
}

export interface SaveDialogOptions {
  title?: string;
  defaultName?: string;
  filters?: DialogFilter[];
  startDir?: string;
}

/** Native open/save file dialogs. */
export const dialog = {
  /** Show an open dialog; resolves to the chosen files (empty if cancelled). */
  open(options: OpenDialogOptions = {}): Promise<ChosenFile[]> {
    return sys<ChosenFile[]>("dialog.open", {
      title: options.title ?? null,
      directory: options.directory ?? false,
      multiple: options.multiple ?? false,
      filters: options.filters ?? [],
      start_dir: options.startDir ?? null,
    });
  },
  /** Show a save dialog; resolves to the chosen file, or `null` if cancelled. */
  save(options: SaveDialogOptions = {}): Promise<ChosenFile | null> {
    return sys<ChosenFile | null>("dialog.save", {
      title: options.title ?? null,
      default_name: options.defaultName ?? null,
      filters: options.filters ?? [],
      start_dir: options.startDir ?? null,
    });
  },
};

/** Open URLs / files with the OS default handler. */
export const shell = {
  openExternal(target: string): Promise<void> {
    return sys<void>("shell.open", target);
  },
};

/** What can be saved or put on the clipboard: bytes, a Blob, or text (as UTF-8). */
export type Bytes = Uint8Array | Blob | string;

async function bytesOf(data: Bytes): Promise<Uint8Array> {
  if (typeof data === "string") return new TextEncoder().encode(data);
  if (data instanceof Uint8Array) return data;
  return new Uint8Array(await data.arrayBuffer());
}

/** Read/write the system clipboard (text, and images). */
export const clipboard = {
  readText(): Promise<string> {
    return sys<string>("clipboard.read");
  },
  writeText(text: string): Promise<void> {
    return sys<void>("clipboard.write", text);
  },
  /** Put an image on the clipboard, from PNG bytes (RFC 0060). */
  async writeImage(png: Uint8Array | Blob): Promise<void> {
    return sys<void>("clipboard.image", await bytesOf(png));
  },
};

/** Files the page makes itself (RFC 0060). */
export const files = {
  /**
   * Save what the page made where the user chooses: the save dialog, then
   * the write, which only the file chosen there takes, once. Resolves to the
   * path written, or `null` if the user cancelled.
   */
  async save(data: Bytes, options: SaveDialogOptions = {}): Promise<string | null> {
    const chosen = await dialog.save(options);
    if (!chosen) return null;
    return sys<string>("file.write", { id: chosen.id, bytes: await bytesOf(data) });
  },
};

/**
 * Show an OS notification. With `about`, an id or a path of the app's (at most
 * 512 bytes), a click on it brings the app forward and gives `about` to
 * {@link onNotifyClicked}.
 */
export function notify(title: string, body?: string, options: { about?: string } = {}): Promise<void> {
  const { about } = options;
  return sys<void>("notify", { title, body: body ?? null, ...(about == null ? {} : { about }) });
}

/**
 * Hear what a notification the user clicked was `about`. In a bundled app on
 * macOS, that includes the click that started the app after it had quit. Call
 * it once, when the page can show what they're about. Returns unsubscribe.
 */
export function onNotifyClicked(handler: (about: string) => void): () => void {
  let on = true;
  // Listening first: a click is sent only after the waiting ones are taken.
  const off = onEvents<string>("elyra:notify-clicked", (about) => {
    if (about != null) handler(about);
  });
  void notifyClicked().then(
    (waiting) => {
      for (const about of waiting) if (on) handler(about);
    },
    (e) => console.error(e),
  );
  return () => {
    on = false;
    off();
  };
}

/** Those clicked before the page listened, handed out once. */
async function notifyClicked(): Promise<string[]> {
  const res = await ipcFetch(`${ORIGIN}/__notify/clicked`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(null),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw new Error(`elyra notify failed: ${await res.text()}`);
  }
  return (unpack(new Uint8Array(await res.arrayBuffer())) as string[] | null) ?? [];
}

/**
 * Whether the user lets the app show notifications: `undecided` until they've
 * been asked, and `granted` where the OS has no such question.
 */
export type NotifyPermission = "granted" | "denied" | "undecided";

/** Whether the user lets the app show notifications, without asking them. */
export function notifyPermission(): Promise<NotifyPermission> {
  return sys<NotifyPermission>("notify.permission");
}

/**
 * Ask the user to let the app show notifications, when it's clear what for;
 * resolves when they answer. The OS asks once: after that it's what they said
 * then, or have set since. Without it, macOS asks with the first `notify(..)`,
 * which is shown when they've said yes.
 */
export function askToNotify(): Promise<NotifyPermission> {
  return sys<NotifyPermission>("notify.ask");
}

/** Standard OS directories + the running executable (strings or null). */
export interface Paths {
  home: string | null;
  config: string | null;
  data: string | null;
  cache: string | null;
  /** The user's Downloads folder. */
  downloads: string | null;
  temp: string | null;
  exe: string | null;
}

/** Resolve standard OS paths for this app. */
export function paths(): Promise<Paths> {
  return sys<Paths>("paths");
}

// --- UI components (framework built-ins) ------------------------------------
//
// Themed, dependency-free replacements for the things every desktop app needs:
// confirm/alert/prompt dialogs, toasts, a ⌘K command palette, and context
// menus. All read the app's CSS variables (--surface/--bg/--text/--muted/
// --accent/--border) with dark fallbacks, matching the About/Update components.

let uiStyleInjected = false;
function injectUiStyle(): void {
  if (uiStyleInjected || typeof document === "undefined") return;
  uiStyleInjected = true;
  const style = document.createElement("style");
  style.textContent = `
.elyra-modal-overlay{position:fixed;inset:0;z-index:2147483200;display:flex;align-items:center;justify-content:center;background:var(--elyra-overlay,rgba(0,0,0,.5));backdrop-filter:blur(2px);font:14px/1.5 system-ui,-apple-system,sans-serif}
.elyra-modal-card{width:400px;max-width:calc(100vw - 40px);box-sizing:border-box;padding:22px 22px 18px;border-radius:16px;background:var(--elyra-raised,var(--surface,var(--panel,#1e2030)));color:var(--elyra-text,var(--text,#c0caf5));border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.08)));box-shadow:var(--elyra-shadow,0 24px 60px rgba(0,0,0,.5))}
.elyra-modal-title{font-size:15px;font-weight:700;margin-bottom:8px}
.elyra-modal-body{color:var(--elyra-text,var(--text,#c0caf5));font-size:14px;white-space:pre-wrap}
.elyra-modal-input{width:100%;box-sizing:border-box;margin-top:14px;padding:8px 10px;border-radius:8px;border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.14)));background:var(--elyra-bg,var(--bg,#16161e));color:var(--elyra-text,var(--text,#c0caf5));font:inherit}
.elyra-modal-input:focus{outline:none;border-color:var(--elyra-accent,var(--accent,#7aa2f7))}
.elyra-modal-actions{display:flex;justify-content:flex-end;gap:8px;margin-top:18px}
.elyra-modal-btn{padding:7px 16px;border-radius:8px;border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.12)));background:var(--elyra-bg,var(--bg,#16161e));color:var(--elyra-text,var(--text,#c0caf5));font:inherit;cursor:pointer}
.elyra-modal-btn:hover{border-color:var(--elyra-accent,var(--accent,#7aa2f7))}
.elyra-modal-btn.primary{background:var(--elyra-accent,var(--accent,#7aa2f7));border-color:var(--elyra-accent,var(--accent,#7aa2f7));color:var(--elyra-on-accent,#0b0b12);font-weight:600}
.elyra-modal-btn.danger{background:var(--elyra-danger,#f7768e);border-color:var(--elyra-danger,#f7768e);color:var(--elyra-on-accent,#0b0b12);font-weight:600}
.elyra-toast-stack{position:fixed;right:20px;bottom:20px;z-index:2147483100;display:flex;flex-direction:column;gap:10px;font:13px/1.4 system-ui,-apple-system,sans-serif}
.elyra-toast{min-width:220px;max-width:360px;padding:11px 14px;border-radius:10px;background:var(--elyra-raised,var(--surface,var(--panel,#1e2030)));color:var(--elyra-text,var(--text,#c0caf5));border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.1)));border-left:3px solid var(--elyra-accent,var(--accent,#7aa2f7));box-shadow:var(--elyra-shadow,0 12px 30px rgba(0,0,0,.45));cursor:pointer;animation:elyra-toast-in var(--elyra-duration,180ms) var(--elyra-ease,cubic-bezier(.2,0,0,1))}
.elyra-toast.success{border-left-color:var(--elyra-success,#9ece6a)}
.elyra-toast.error{border-left-color:var(--elyra-danger,#f7768e)}
@keyframes elyra-toast-in{from{opacity:0;transform:translateY(6px)}to{opacity:1;transform:none}}
.elyra-cmdk-overlay{position:fixed;inset:0;z-index:2147483300;display:flex;align-items:flex-start;justify-content:center;padding-top:14vh;background:var(--elyra-overlay,rgba(0,0,0,.5));backdrop-filter:blur(2px);font:14px/1.5 system-ui,-apple-system,sans-serif}
.elyra-cmdk{width:560px;max-width:calc(100vw - 40px);background:var(--elyra-raised,var(--surface,var(--panel,#1e2030)));color:var(--elyra-text,var(--text,#c0caf5));border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.1)));border-radius:14px;box-shadow:var(--elyra-shadow,0 30px 70px rgba(0,0,0,.55));overflow:hidden}
.elyra-cmdk input{width:100%;box-sizing:border-box;padding:14px 16px;border:0;border-bottom:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.08)));background:transparent;color:var(--elyra-text,var(--text,#c0caf5));font:15px system-ui;outline:none}
.elyra-cmdk-list{max-height:340px;overflow:auto;padding:6px}
.elyra-cmdk-item{padding:9px 12px;border-radius:8px;cursor:pointer;display:flex;flex-direction:column;gap:1px}
.elyra-cmdk-item.active{background:var(--elyra-bg,var(--bg,#16161e))}
.elyra-cmdk-item .sub{font-size:12px;color:var(--elyra-muted,var(--muted,var(--text-dim,#8387a2)))}
.elyra-cmdk-heading{padding:8px 12px 4px;font-size:11px;font-weight:600;letter-spacing:.04em;text-transform:uppercase;color:var(--elyra-muted,var(--muted,var(--text-dim,#8387a2)))}
.elyra-keys-list{max-height:min(70vh,520px);overflow:auto;padding:6px 6px 10px}
.elyra-keys dl{margin:0;padding:0 6px}
.elyra-keys-row{display:flex;gap:16px;align-items:baseline;padding:5px 6px;border-radius:6px}
.elyra-keys-row dt{flex:0 0 38%;text-align:end;margin:0}
.elyra-keys-row dd{margin:0}
.elyra-keys-row .sub{font-size:12px;color:var(--elyra-muted,var(--muted,var(--text-dim,#8387a2)))}
.elyra-keys kbd,.elyra-cmdk-keys kbd{font:12px/1.4 ui-monospace,SFMono-Regular,Menlo,monospace;padding:1px 6px;border-radius:5px;border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.14)));background:var(--elyra-bg,var(--bg,transparent))}
.elyra-cmdk-keys{float:right;margin-inline-start:12px;color:var(--elyra-muted,var(--muted,var(--text-dim,#8387a2)))}
.elyra-cmdk-empty{padding:16px;color:var(--elyra-muted,var(--muted,var(--text-dim,#8387a2)));text-align:center}
.elyra-ctx{position:fixed;z-index:2147483400;min-width:180px;padding:6px;border-radius:10px;background:var(--elyra-raised,var(--surface,var(--panel,#1e2030)));color:var(--elyra-text,var(--text,#c0caf5));border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.1)));box-shadow:var(--elyra-shadow,0 16px 40px rgba(0,0,0,.5));font:13px/1.4 system-ui,-apple-system,sans-serif}
.elyra-ctx-item{padding:7px 10px;border-radius:6px;cursor:pointer}
.elyra-ctx-item:hover,.elyra-ctx-item:focus{background:var(--elyra-bg,var(--bg,#16161e));outline:none}
.elyra-ctx-item.disabled{opacity:.45;pointer-events:none}
.elyra-ctx-sep{height:1px;margin:4px 6px;background:var(--elyra-border,var(--border,rgba(255,255,255,.1)))}
.elyra-modal-overlay,.elyra-cmdk-overlay{animation:elyra-fade var(--elyra-duration,180ms) var(--elyra-ease,cubic-bezier(.2,0,0,1))}
.elyra-modal-card{animation:elyra-rise var(--elyra-duration,180ms) var(--elyra-ease,cubic-bezier(.2,0,0,1))}
.elyra-cmdk,.elyra-ctx{animation:elyra-drop var(--elyra-duration-fast,120ms) var(--elyra-ease,cubic-bezier(.2,0,0,1))}
@keyframes elyra-fade{from{opacity:0}}
@keyframes elyra-rise{from{opacity:0;transform:translateY(6px) scale(.98)}}
@keyframes elyra-drop{from{opacity:0;transform:translateY(-4px)}}
@media (prefers-reduced-motion:reduce){.elyra-modal-overlay,.elyra-modal-card,.elyra-cmdk-overlay,.elyra-cmdk,.elyra-ctx,.elyra-toast{animation:none}}
`;
  document.head.appendChild(style);
}

interface ModalButton {
  label: string;
  value: () => unknown;
  primary?: boolean;
  danger?: boolean;
}

function buildModal(opts: {
  title?: string;
  message: string;
  input?: { value: string; placeholder?: string };
  buttons: ModalButton[];
  cancel: () => unknown;
}): Promise<unknown> {
  return new Promise((resolve) => {
    injectUiStyle();
    const overlay = document.createElement("div");
    overlay.className = "elyra-modal-overlay";
    const card = document.createElement("div");
    card.className = "elyra-modal-card";
    card.setAttribute("role", "dialog");
    card.setAttribute("aria-modal", "true");
    card.innerHTML =
      (opts.title ? `<div class="elyra-modal-title">${escapeHtml(opts.title)}</div>` : "") +
      `<div class="elyra-modal-body">${escapeHtml(opts.message)}</div>` +
      (opts.input ? `<input class="elyra-modal-input" type="text" />` : "") +
      `<div class="elyra-modal-actions"></div>`;

    const input = opts.input
      ? card.querySelector<HTMLInputElement>(".elyra-modal-input")
      : null;
    if (input && opts.input) {
      input.value = opts.input.value;
      if (opts.input.placeholder) input.placeholder = opts.input.placeholder;
    }

    let settled = false;
    const done = (value: unknown): void => {
      if (settled) return;
      settled = true;
      document.removeEventListener("keydown", onKey);
      overlay.remove();
      resolve(value);
    };

    const actions = card.querySelector(".elyra-modal-actions") as HTMLElement;
    for (const b of opts.buttons) {
      const btn = document.createElement("button");
      btn.className =
        "elyra-modal-btn" + (b.primary ? " primary" : "") + (b.danger ? " danger" : "");
      btn.textContent = b.label;
      btn.addEventListener("click", () => done(b.value()));
      actions.appendChild(btn);
    }

    const onKey = (e: KeyboardEvent): void => {
      if (e.key === "Escape") {
        e.preventDefault();
        done(opts.cancel());
      } else if (e.key === "Enter") {
        const primary = opts.buttons.find((b) => b.primary);
        if (primary) done(primary.value());
      }
    };
    overlay.addEventListener("click", (e) => {
      if (e.target === overlay) done(opts.cancel());
    });
    document.addEventListener("keydown", onKey);

    overlay.appendChild(card);
    document.body.appendChild(overlay);
    (input ?? actions.querySelector<HTMLButtonElement>(".primary") ?? actions.lastElementChild as HTMLElement | null)?.focus();
  });
}

export interface ConfirmOptions {
  title?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
}

/** Themed confirmation dialog. Resolves `true` if confirmed. */
export function confirm(message: string, options: ConfirmOptions = {}): Promise<boolean> {
  return buildModal({
    title: options.title,
    message,
    cancel: () => false,
    buttons: [
      { label: options.cancelLabel ?? say("dialog", "cancel"), value: () => false },
      {
        label: options.confirmLabel ?? say("dialog", "ok"),
        value: () => true,
        primary: true,
        danger: options.danger,
      },
    ],
  }) as Promise<boolean>;
}

export interface AlertOptions {
  title?: string;
  label?: string;
}

/** Themed alert dialog. */
export function alert(message: string, options: AlertOptions = {}): Promise<void> {
  return buildModal({
    title: options.title,
    message,
    cancel: () => undefined,
    buttons: [{ label: options.label ?? say("dialog", "ok"), value: () => undefined, primary: true }],
  }) as Promise<void>;
}

export interface PromptOptions {
  title?: string;
  defaultValue?: string;
  placeholder?: string;
  confirmLabel?: string;
  cancelLabel?: string;
}

/** Themed prompt dialog. Resolves the entered string, or `null` if cancelled. */
export function prompt(message: string, options: PromptOptions = {}): Promise<string | null> {
  let inputEl: HTMLInputElement | null = null;
  const p = buildModal({
    title: options.title,
    message,
    input: { value: options.defaultValue ?? "", placeholder: options.placeholder },
    cancel: () => null,
    buttons: [
      { label: options.cancelLabel ?? say("dialog", "cancel"), value: () => null },
      {
        label: options.confirmLabel ?? say("dialog", "ok"),
        value: () => inputEl?.value ?? "",
        primary: true,
      },
    ],
  });
  // Grab the input that buildModal created so the OK button can read it.
  inputEl = document.querySelector<HTMLInputElement>(".elyra-modal-overlay .elyra-modal-input");
  return p as Promise<string | null>;
}

// --- Toasts -----------------------------------------------------------------

export type ToastVariant = "info" | "success" | "error";
export interface ToastOptions {
  variant?: ToastVariant;
  /** Auto-dismiss after N ms; `0` keeps it until clicked. Default 3500. */
  duration?: number;
}

let toastStack: HTMLElement | null = null;

/** Show an in-app toast. Returns a handle to dismiss it early. */
export function toast(message: string, options: ToastOptions = {}): { dismiss: () => void } {
  if (typeof document === "undefined") return { dismiss: () => {} };
  injectUiStyle();
  if (!toastStack) {
    toastStack = document.createElement("div");
    toastStack.className = "elyra-toast-stack";
    document.body.appendChild(toastStack);
  }
  const el = document.createElement("div");
  el.className = "elyra-toast" + (options.variant ? ` ${options.variant}` : "");
  el.textContent = message;
  let removed = false;
  const dismiss = (): void => {
    if (removed) return;
    removed = true;
    el.remove();
  };
  el.addEventListener("click", dismiss);
  toastStack.appendChild(el);
  const duration = options.duration ?? 3500;
  if (duration > 0) setTimeout(dismiss, duration);
  return { dismiss };
}

// --- Command palette (⌘K) ---------------------------------------------------

export interface Command {
  id: string;
  title: string;
  subtitle?: string;
  keywords?: string;
  /** Its keys (RFC 0085): shown beside it, and in the keyboard shortcuts' sheet. */
  keys?: string | string[];
  action: () => void | Promise<void>;
}

/** One thing a search found: what the palette lists, and what Enter does. */
export interface SearchResult {
  title: string;
  subtitle?: string;
  action: () => void | Promise<void>;
}

/**
 * Something the palette searches as the user types: the app's customers,
 * say. `make:resource --view` registers one for each resource.
 */
export interface SearchSource {
  /** Unique; registering the same id again replaces it. */
  id: string;
  /** The heading its results go under. */
  title: string;
  /** The ability it needs (`customers.view`): without it, it isn't asked. */
  can?: string;
  /** Asked only from this many characters; 2 by default. */
  minChars?: number;
  /** What matches `query`. A newer query aborts `signal`. */
  search(query: string, options: { signal: AbortSignal }): Promise<SearchResult[]>;
}

/** A source's answer to a query. */
export interface SearchGroup {
  id: string;
  title: string;
  results: SearchResult[];
}

let registeredCommands: Command[] = [];
const searchSources = new Map<string, SearchSource>();
let cmdkOverlay: HTMLElement | null = null;

/** Register (replace) the commands shown in the ⌘K palette. */
export function registerCommands(commands: Command[]): void {
  registeredCommands = commands;
}

/**
 * Search `source` from the ⌘K palette as the user types; its results come
 * after the commands, under its title. Returns a function that removes it.
 */
export function registerSearch(source: SearchSource): () => void {
  searchSources.set(source.id, source);
  return () => {
    if (searchSources.get(source.id) === source) searchSources.delete(source.id);
  };
}

/** `can`, as it is now. */
function abilityCheckNow(): (ability: string) => boolean {
  let check: (ability: string) => boolean = () => false;
  can.subscribe((c) => (check = c))();
  return check;
}

/** The sources that answer `query`: long enough for each, and allowed. */
function sourcesFor(query: string, allowed: (ability: string) => boolean): SearchSource[] {
  return [...searchSources.values()].filter(
    (s) => query.length >= (s.minChars ?? 2) && (!s.can || allowed(s.can)),
  );
}

/** A source's results, or none when it fails: one source's trouble isn't the palette's. */
async function askSource(source: SearchSource, query: string, signal: AbortSignal): Promise<SearchResult[]> {
  try {
    const results = await source.search(query, { signal });
    return Array.isArray(results) ? results : [];
  } catch {
    return [];
  }
}

/**
 * Ask every registered search for `query`, as the palette does: the
 * sources the user may use (by `can`, now), and long enough for. Each that
 * found something, in the order they were registered.
 */
export async function search(query: string, options: { signal?: AbortSignal } = {}): Promise<SearchGroup[]> {
  const q = query.trim();
  const signal = options.signal ?? new AbortController().signal;
  const groups = await Promise.all(
    sourcesFor(q, abilityCheckNow()).map(async (s) => ({
      id: s.id,
      title: s.title,
      results: await askSource(s, q, signal),
    })),
  );
  return groups.filter((g) => g.results.length > 0);
}

/** Close the command palette if open. */
export function closeCommandPalette(): void {
  if (cmdkOverlay) {
    cmdkOverlay.remove();
    cmdkOverlay = null;
  }
}

/** How long typing settles before the sources are asked, in ms. */
const SEARCH_DELAY = 150;

/**
 * Open the ⌘K command palette over the registered commands, and the
 * registered searches as the user types.
 */
export function openCommandPalette(commands: Command[] = registeredCommands): void {
  if (typeof document === "undefined" || cmdkOverlay) return;
  // The keys, shown (RFC 0085): always there to find.
  commands = [...commands, { id: "elyra.shortcuts", title: say("shortcuts", "title"), keys: "Mod+/", action: () => showShortcuts() }];
  injectUiStyle();
  const overlay = document.createElement("div");
  overlay.className = "elyra-cmdk-overlay";
  const box = document.createElement("div");
  box.className = "elyra-cmdk";
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-label", say("palette", "label"));
  box.innerHTML =
    `<input type="text" placeholder="${escapeHtml(say("palette", "placeholder"))}" role="combobox" aria-label="${escapeHtml(say("palette", "input"))}" ` +
    `aria-expanded="true" aria-controls="elyra-cmdk-list" aria-autocomplete="list" autocomplete="off" spellcheck="false" />` +
    `<div class="elyra-cmdk-list" id="elyra-cmdk-list" role="listbox" aria-label="${escapeHtml(say("palette", "results"))}"></div>`;
  overlay.appendChild(box);

  const input = box.querySelector("input") as HTMLInputElement;
  const list = box.querySelector(".elyra-cmdk-list") as HTMLElement;
  let filtered: Command[] = commands;
  /** Each source's answer to the current query, while it's asked and after. */
  let groups: Array<{ source: SearchSource; results: SearchResult[]; loading: boolean }> = [];
  let items: SearchResult[] = [];
  let active: SearchResult | null = null;
  let allowed: (ability: string) => boolean = () => false;

  // With the app's assistant, a query nothing matches is a question for it.
  let hasAssistant = false;
  const assistantItem = (typed: string): SearchResult => ({
    title: say("palette", "ask", { question: typed }),
    action: () => openAssistant(typed),
  });

  const option = (item: SearchResult, i: number): string =>
    `<div class="elyra-cmdk-item${item === active ? " active" : ""}" role="option" id="elyra-cmdk-${i}" ` +
    `aria-selected="${item === active}" data-i="${i}">` +
    `<span>${escapeHtml(item.title)}${keysHtml((item as Command).keys, "elyra-cmdk-keys")}</span>` +
    (item.subtitle ? `<span class="sub">${escapeHtml(item.subtitle)}</span>` : "") +
    `</div>`;

  const render = (): void => {
    const typed = input.value.trim();
    const found = groups.filter((g) => g.results.length > 0);
    const loading = groups.some((g) => g.loading);
    items = [...filtered, ...found.flatMap((g) => g.results)];
    if (typed && items.length === 0 && !loading && hasAssistant) items = [assistantItem(typed)];
    if (!active || !items.includes(active)) active = items[0] ?? null;

    let html = "";
    let i = 0;
    if (filtered.length || (items.length && !found.length)) {
      for (const item of filtered.length ? filtered : items) html += option(item, i++);
    }
    for (const g of found) {
      html +=
        `<div role="group" aria-label="${escapeHtml(g.source.title)}">` +
        `<div class="elyra-cmdk-heading" aria-hidden="true">${escapeHtml(g.source.title)}</div>`;
      for (const item of g.results) html += option(item, i++);
      html += `</div>`;
    }
    if (loading) html += `<div class="elyra-cmdk-empty" role="status">${escapeHtml(say("palette", "searching"))}</div>`;
    else if (items.length === 0) html += `<div class="elyra-cmdk-empty" role="status">${escapeHtml(say("palette", "nothing"))}</div>`;
    list.innerHTML = html;
    list.querySelectorAll<HTMLElement>(".elyra-cmdk-item").forEach((el) => {
      const item = items[Number(el.dataset.i)]!;
      el.addEventListener("click", () => run(item));
      el.addEventListener("mousemove", () => {
        if (active === item) return;
        active = item;
        highlight();
      });
    });
    highlight();
  };
  const highlight = (): void => {
    const at = active ? items.indexOf(active) : -1;
    list.querySelectorAll<HTMLElement>(".elyra-cmdk-item").forEach((el) => {
      const on = Number(el.dataset.i) === at;
      el.classList.toggle("active", on);
      el.setAttribute("aria-selected", String(on));
      if (on) el.scrollIntoView?.({ block: "nearest" });
    });
    if (at >= 0) input.setAttribute("aria-activedescendant", `elyra-cmdk-${at}`);
    else input.removeAttribute("aria-activedescendant");
  };
  const run = (item: SearchResult | null | undefined): void => {
    close();
    if (item) void item.action();
  };

  // The sources are asked once typing settles; only the latest query's
  // answers count, and an older one is aborted.
  let timer: ReturnType<typeof setTimeout> | undefined;
  let controller: AbortController | null = null;
  let seq = 0;
  const searchNow = (): void => {
    clearTimeout(timer);
    controller?.abort();
    const n = ++seq;
    const typed = input.value.trim();
    const asked = typed ? sourcesFor(typed, allowed) : [];
    groups = asked.map((source) => ({ source, results: [], loading: true }));
    if (asked.length === 0) return;
    timer = setTimeout(() => {
      controller = new AbortController();
      const signal = controller.signal;
      for (const group of groups) {
        void askSource(group.source, typed, signal).then((results) => {
          if (n !== seq) return;
          group.results = results;
          group.loading = false;
          render();
        });
      }
    }, SEARCH_DELAY);
  };

  const close = (): void => {
    document.removeEventListener("keydown", onKey, true);
    clearTimeout(timer);
    controller?.abort();
    seq++;
    stopCan();
    closeCommandPalette();
  };
  const move = (step: number): void => {
    if (items.length === 0) return;
    const at = active ? items.indexOf(active) : -1;
    active = items[Math.min(Math.max(at + step, 0), items.length - 1)] ?? null;
    highlight();
  };
  const onKey = (e: KeyboardEvent): void => {
    if (e.key === "Escape") {
      e.preventDefault();
      close();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      move(1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      move(-1);
    } else if (e.key === "Enter") {
      e.preventDefault();
      // Typed faster than the search: Enter waits for nothing, and runs what's shown.
      run(active);
    }
  };

  const filter = (): void => {
    const q = input.value.trim().toLowerCase();
    filtered = q
      ? commands.filter((c) =>
          `${c.title} ${c.subtitle ?? ""} ${c.keywords ?? ""}`.toLowerCase().includes(q),
        )
      : commands;
    active = null;
    searchNow();
    render();
  };
  input.addEventListener("input", filter);
  void probeAssistant().then((yes) => {
    hasAssistant = yes;
    if (yes && cmdkOverlay === overlay) render();
  });
  // What the user may search follows their abilities, read now if they
  // weren't yet: a source that becomes allowed is asked.
  let opened = false;
  const stopCan = can.subscribe((check) => {
    allowed = check;
    if (opened && input.value.trim()) {
      searchNow();
      render();
    }
  });
  overlay.addEventListener("click", (e) => {
    if (e.target === overlay) close();
  });
  document.addEventListener("keydown", onKey, true);

  document.body.appendChild(overlay);
  cmdkOverlay = overlay;
  opened = true;
  render();
  input.focus();
}

// Auto-wire ⌘K / Ctrl+K when there are commands, searches or an assistant.
if (typeof document !== "undefined") {
  document.addEventListener("keydown", (e) => {
    const anything = registeredCommands.length > 0 || searchSources.size > 0 || assistantAvailable === true;
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k" && anything) {
      e.preventDefault();
      if (cmdkOverlay) closeCommandPalette();
      else openCommandPalette();
    }
  });
}

// --- The keys, shown (RFC 0085) ---------------------------------------------

/** A key and what it does, for the keyboard shortcuts' sheet. */
export interface Shortcut {
  /** `"Mod+D"`, `["Mod+Shift+Z", "Ctrl+Y"]`, `"F2"`: `Mod` is ⌘ on a Mac, Ctrl elsewhere. */
  keys: string | string[];
  /** What it does. */
  label: string;
  /** Where it works, when that isn't everywhere: "On a selected row". */
  when?: string;
}

interface ShortcutGroup {
  title: string;
  items: Shortcut[];
  element: Element | null;
}

const shortcutGroups = new Map<string, ShortcutGroup>();
let shortcutsOverlay: HTMLElement | null = null;

/**
 * Register a group of keys for the sheet (⌘/): `"app"` for the app's own,
 * or a component's, with the `element` it works in. The sheet shows the
 * focused element's nearest group first, then the app's, then the window's.
 * Registering a group again replaces it; the function returned removes it.
 */
export function registerShortcuts(
  group: string,
  items: Shortcut[],
  options: { title?: string; element?: Element | null } = {},
): () => void {
  const entry: ShortcutGroup = { title: options.title ?? "", items, element: options.element ?? null };
  shortcutGroups.set(group, entry);
  return () => {
    if (shortcutGroups.get(group) === entry) shortcutGroups.delete(group);
  };
}

const onApple = (): boolean =>
  typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent || "");

const KEY_NAMES: Record<string, [string, string]> = {
  mod: ["⌘", "Ctrl"],
  cmd: ["⌘", "Cmd"],
  ctrl: ["⌃", "Ctrl"],
  alt: ["⌥", "Alt"],
  shift: ["⇧", "Shift"],
  enter: ["↩", "Enter"],
  esc: ["Esc", "Esc"],
  escape: ["Esc", "Esc"],
  space: ["Space", "Space"],
  tab: ["⇥", "Tab"],
  delete: ["⌫", "Delete"],
  backspace: ["⌫", "Backspace"],
  arrowup: ["↑", "↑"],
  arrowdown: ["↓", "↓"],
  arrowleft: ["←", "←"],
  arrowright: ["→", "→"],
};

/** A key combination as this platform writes it: `"Mod+Shift+Z"` is ⇧⌘Z on a Mac, Ctrl+Shift+Z elsewhere. */
export function keyText(combo: string, apple: boolean = onApple()): string {
  const parts = combo.split("+").map((part) => {
    const named = KEY_NAMES[part.trim().toLowerCase()];
    if (named) return apple ? named[0] : named[1];
    const key = part.trim();
    return key.length === 1 ? key.toUpperCase() : key;
  });
  if (!apple) return parts.join("+");
  // A Mac's order: ⌃⌥⇧⌘, then the key.
  const order = ["⌃", "⌥", "⇧", "⌘"];
  const mods = parts.filter((p) => order.includes(p)).sort((a, b) => order.indexOf(a) - order.indexOf(b));
  return [...mods, ...parts.filter((p) => !order.includes(p))].join("");
}

function keysHtml(keys: string | string[] | undefined, className: string): string {
  if (!keys) return "";
  const list = Array.isArray(keys) ? keys : [keys];
  return ` <span class="${className}">${list.map((k) => `<kbd>${escapeHtml(keyText(k))}</kbd>`).join(" ")}</span>`;
}

/** The window's own keys: the sheet's, the palette's when it's there. */
function windowShortcuts(): Shortcut[] {
  const out: Shortcut[] = [{ keys: ["Mod+/", "?"], label: say("shortcuts", "sheet") }];
  if (registeredCommands.length > 0 || searchSources.size > 0 || assistantAvailable === true) {
    out.push({ keys: "Mod+K", label: say("shortcuts", "palette") });
  }
  return out;
}

/** The groups the sheet shows, in order: the focused element's, the app's, the window's. */
export function shortcutsHere(focused: Element | null = typeof document === "undefined" ? null : document.activeElement): Array<{ title: string; items: Shortcut[] }> {
  let nearest: ShortcutGroup | null = null;
  for (const g of shortcutGroups.values()) {
    if (!g.element || !focused || !g.element.contains(focused)) continue;
    if (!nearest || nearest.element!.contains(g.element)) nearest = g;
  }
  const app = shortcutGroups.get("app");
  const commands = registeredCommands.filter((c) => c.keys).map((c) => ({ keys: c.keys!, label: c.title }));
  const appItems = [...(app?.items ?? []), ...commands];
  const out: Array<{ title: string; items: Shortcut[] }> = [];
  if (nearest && nearest.items.length) out.push({ title: nearest.title || say("shortcuts", "here"), items: nearest.items });
  if (appItems.length) out.push({ title: app?.title || say("shortcuts", "app"), items: appItems });
  out.push({ title: say("shortcuts", "window"), items: windowShortcuts() });
  return out;
}

/** Close the keyboard shortcuts' sheet, if it's open. */
export function closeShortcuts(): void {
  shortcutsOverlay?.dispatchEvent(new Event("elyra:close"));
}

/** Show the keys that work where the focus is (RFC 0085): ⌘/, ?, the palette, the Help menu. */
export function showShortcuts(): void {
  if (typeof document === "undefined" || shortcutsOverlay) return;
  injectUiStyle();
  const back = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const groups = shortcutsHere(back);
  const overlay = document.createElement("div");
  overlay.className = "elyra-cmdk-overlay";
  const box = document.createElement("div");
  box.className = "elyra-cmdk elyra-keys";
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-modal", "true");
  box.setAttribute("aria-label", say("shortcuts", "title"));
  box.innerHTML =
    `<input type="search" placeholder="${escapeHtml(say("shortcuts", "filter"))}" aria-label="${escapeHtml(say("shortcuts", "filter"))}" autocomplete="off" spellcheck="false" />` +
    `<div class="elyra-keys-list"></div>`;
  overlay.appendChild(box);
  const input = box.querySelector("input") as HTMLInputElement;
  const list = box.querySelector(".elyra-keys-list") as HTMLElement;
  const render = (): void => {
    const term = input.value.trim().toLowerCase();
    const shown = groups
      .map((g) => ({ ...g, items: g.items.filter((i) => !term || `${i.label} ${i.when ?? ""} ${[i.keys].flat().join(" ")}`.toLowerCase().includes(term)) }))
      .filter((g) => g.items.length);
    list.innerHTML = shown.length
      ? shown
          .map(
            (g, gi) =>
              `<section aria-labelledby="elyra-keys-${gi}"><h2 class="elyra-cmdk-heading" id="elyra-keys-${gi}">${escapeHtml(g.title)}</h2><dl>` +
              g.items
                .map(
                  (i) =>
                    `<div class="elyra-keys-row"><dt>${keysHtml(i.keys, "elyra-keys-combo").trim()}</dt>` +
                    `<dd>${escapeHtml(i.label)}${i.when ? ` <span class="sub">${escapeHtml(i.when)}</span>` : ""}</dd></div>`,
                )
                .join("") +
              `</dl></section>`,
          )
          .join("")
      : `<div class="elyra-cmdk-empty">${escapeHtml(say("shortcuts", "nothing", { term: input.value.trim() }))}</div>`;
  };
  const close = (): void => {
    document.removeEventListener("keydown", onKey, true);
    overlay.remove();
    shortcutsOverlay = null;
    back?.focus();
  };
  const onKey = (e: KeyboardEvent): void => {
    if (e.key === "Escape" || ((e.metaKey || e.ctrlKey) && e.key === "/")) {
      e.preventDefault();
      e.stopPropagation();
      close();
    }
  };
  input.addEventListener("input", render);
  overlay.addEventListener("click", (e) => {
    if (e.target === overlay) close();
  });
  overlay.addEventListener("elyra:close", close);
  document.addEventListener("keydown", onKey, true);
  document.body.appendChild(overlay);
  shortcutsOverlay = overlay;
  render();
  input.focus();
}

/** Whether the focus is where `?` is a character: a field, an editor. */
function typingIn(target: EventTarget | null): boolean {
  const el = target instanceof Element ? target : null;
  return !!el?.closest('input, textarea, select, [contenteditable=""], [contenteditable="true"]');
}

if (typeof document !== "undefined") {
  // ⌘/ (Ctrl+/) anywhere, ? outside a field: the sheet (RFC 0085).
  document.addEventListener("keydown", (e) => {
    if (e.defaultPrevented || shortcutsOverlay) return;
    const slash = (e.metaKey || e.ctrlKey) && !e.altKey && e.key === "/";
    const question = e.key === "?" && !e.metaKey && !e.ctrlKey && !e.altKey && !typingIn(e.target);
    if (!slash && !question) return;
    e.preventDefault();
    showShortcuts();
  });
  // The menu's Keyboard Shortcuts (`SystemItem::Shortcuts`) asks the window in front.
  (globalThis as { __ELYRA_SHORTCUTS__?: () => void }).__ELYRA_SHORTCUTS__ = () => showShortcuts();
}

// --- Context menu -----------------------------------------------------------

export interface MenuItem {
  label?: string;
  action?: () => void | Promise<void>;
  separator?: boolean;
  disabled?: boolean;
}

let ctxMenu: HTMLElement | null = null;
/** Where focus was when the menu opened, to go back to when it closes. */
let ctxReturn: HTMLElement | null = null;
let ctxCleanup: (() => void) | null = null;
function closeContextMenu(): void {
  if (ctxMenu) {
    ctxMenu.remove();
    ctxMenu = null;
    ctxCleanup?.();
    ctxCleanup = null;
    const back = ctxReturn;
    ctxReturn = null;
    if (back?.isConnected) back.focus();
  }
}

/**
 * Show a context menu at the pointer. Call from an `oncontextmenu` handler,
 * or with a synthetic event from Shift+F10 or the Menu key. It's a menu to a
 * screen reader, and the keyboard's: ↑/↓, Home/End, Enter or Space, and Esc
 * or Tab to close, focus going back where it was.
 */
export function contextMenu(event: MouseEvent, items: MenuItem[]): void {
  if (typeof document === "undefined") return;
  event.preventDefault();
  closeContextMenu();
  injectUiStyle();
  ctxReturn = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const menu = document.createElement("div");
  menu.className = "elyra-ctx";
  menu.setAttribute("role", "menu");
  const entries: HTMLElement[] = [];
  for (const item of items) {
    if (item.separator) {
      const sep = document.createElement("div");
      sep.className = "elyra-ctx-sep";
      sep.setAttribute("role", "separator");
      menu.appendChild(sep);
      continue;
    }
    const el = document.createElement("div");
    el.className = "elyra-ctx-item" + (item.disabled ? " disabled" : "");
    el.setAttribute("role", "menuitem");
    el.tabIndex = -1;
    if (item.disabled) el.setAttribute("aria-disabled", "true");
    el.textContent = item.label ?? "";
    const run = (): void => {
      closeContextMenu();
      if (!item.disabled && item.action) void item.action();
    };
    el.addEventListener("click", run);
    el.addEventListener("mousemove", () => el.focus());
    menu.appendChild(el);
    if (!item.disabled) entries.push(el);
  }
  menu.addEventListener("keydown", (e) => {
    const at = entries.indexOf(document.activeElement as HTMLElement);
    const go = (i: number): void => entries[(i + entries.length) % entries.length]?.focus();
    if (e.key === "ArrowDown") go(at + 1);
    else if (e.key === "ArrowUp") go(at < 0 ? -1 : at - 1);
    else if (e.key === "Home") go(0);
    else if (e.key === "End") go(-1);
    else if (e.key === "Enter" || e.key === " ") (document.activeElement as HTMLElement | null)?.click();
    else if (e.key === "Escape" || e.key === "Tab") closeContextMenu();
    else return;
    e.preventDefault();
  });
  menu.style.left = `${event.clientX}px`;
  menu.style.top = `${event.clientY}px`;
  document.body.appendChild(menu);
  ctxMenu = menu;

  // Keep the menu on-screen.
  const rect = menu.getBoundingClientRect();
  if (rect.right > window.innerWidth) menu.style.left = `${window.innerWidth - rect.width - 8}px`;
  if (rect.bottom > window.innerHeight) menu.style.top = `${window.innerHeight - rect.height - 8}px`;
  entries[0]?.focus();

  const dismiss = (e: MouseEvent): void => {
    if (ctxMenu && !ctxMenu.contains(e.target as Node)) closeContextMenu();
  };
  const timer = setTimeout(() => document.addEventListener("mousedown", dismiss, true), 0);
  ctxCleanup = () => {
    clearTimeout(timer);
    document.removeEventListener("mousedown", dismiss, true);
  };
}

// --- Window control + file drop (framework built-ins, always available) -----

async function winCall<T = boolean>(op: string, arg?: unknown): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__window/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(arg ?? null),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw new Error(`elyra window "${op}" failed: ${await res.text()}`);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

/** Live window state, pushed on resize / move / focus, and show / hide. */
export interface WindowState {
  label: string;
  width: number;
  height: number;
  maximized: boolean;
  fullscreen: boolean;
  focused: boolean;
  /** Shown: a tray popover (RFC 0019) is hidden between clicks. */
  visible: boolean;
}

/** A screen, from {@link appWindow.screens}. Sizes are in CSS pixels. */
export interface ScreenInfo {
  /** What {@link Placement.screen} takes. */
  id: string;
  /** For a person to read: "Built-in Retina Display". */
  name: string;
  primary: boolean;
  /** The one this window is on. */
  current: boolean;
  /** All of it, the menu bar and taskbar included. */
  width: number;
  height: number;
  /** Physical pixels to a CSS pixel: 2 on a Retina screen. */
  scale: number;
}

/** Where a window goes, for {@link appWindow.place}: centered, unless it says. */
export interface Placement {
  /**
   * A {@link ScreenInfo.id}, or `"primary"`, `"other"` (than the one the
   * window is on) or `"cursor"` (the one the pointer is on). Without it, the
   * one the window is on. A screen that's gone is the primary one.
   */
  screen?: "primary" | "other" | "cursor" | (string & {}) | null;
  /** Its top left corner, from the screen's. */
  x?: number | null;
  y?: number | null;
  /** Over the whole screen. */
  fill?: boolean;
}

interface Screens {
  screens: ScreenInfo[];
  placement: Placement | null;
}

/**
 * Control the app window (min/maximize/fullscreen/close/…). Actions target the
 * focused window (or the primary one). Exported as `appWindow` to avoid clashing
 * with the global `window`.
 */
export const appWindow = {
  minimize: () => winCall("minimize"),
  toggleMaximize: () => winCall("toggle_maximize"),
  toggleFullscreen: () => winCall("toggle_fullscreen"),
  close: () => winCall("close"),
  focus: () => winCall("focus"),
  show: () => winCall("show"),
  hide: () => winCall("hide"),
  center: () => winCall("center"),
  setTitle: (title: string) => winCall("set_title", title),
  setSize: (width: number, height: number) => winCall("set_size", [width, height]),
  /** The screens there are (RFC 0113). Ask again when it matters: one may be unplugged. */
  screens: async (): Promise<ScreenInfo[]> => (await winCall<Screens>("screens")).screens,
  /** Move this window to a screen, or elsewhere on its own. Not while it's in fullscreen. */
  place: (placement: Placement) => winCall("place", placement),
  /** Where this window is, to keep and give back to {@link place}. */
  placement: async (): Promise<Placement | null> => (await winCall<Screens>("screens")).placement,
  /** Subscribe to live window state (resize / move / focus). Returns an unsubscribe fn. */
  onState(handler: (state: WindowState) => void): () => void {
    return channel<WindowState>("elyra:window").subscribe((s) => {
      if (s) handler(s);
    });
  },
};

/**
 * End the app, as the tray's Quit item does: the way an app that stays in the
 * tray (RFC 0020) is quit from a button. Under the window capability; a window
 * given less without it can't.
 */
export function quit(): Promise<boolean> {
  return winCall("quit");
}

// --- Printing (RFC 0062) ---------------------------------------------------------

export interface PrintOptions {
  /** Print this part of the page: everything else is hidden while it prints. */
  element?: Element | null;
}

/** Hides what isn't printed, and lets the printed part out of its scroller. */
const PRINT_SHEET = `
@media screen { [data-print="only"] { display: none !important; } }
@media print {
  [data-print="hide"] { display: none !important; }
  .elyra-toast-stack, .elyra-update-toast, .elyra-cmdk-overlay, .elyra-ctx, .elyra-about-overlay,
  .elyra-modal-overlay, [class^="elyra-assistant"], [class^="elyra-inspector"] { display: none !important; }
  html[data-elyra-print-part] [data-elyra-print-path] > :not([data-elyra-print-path]):not([data-elyra-print-target]) { display: none !important; }
  html[data-elyra-print-part] [data-elyra-print-path] {
    display: block !important; position: static !important; overflow: visible !important;
    height: auto !important; max-height: none !important; min-height: 0 !important;
    width: auto !important; max-width: none !important; margin: 0 !important; padding: 0 !important;
    border: 0 !important; transform: none !important; background: none !important;
  }
  html[data-elyra-print-part] [data-elyra-print-target] {
    position: static !important; overflow: visible !important; height: auto !important;
    max-height: none !important; transform: none !important; box-shadow: none !important; margin: 0 !important;
  }
}`;

/** The page's document, when there's a whole one (a test may fake a little of it). */
const page = (): Document | undefined =>
  typeof document === "undefined" ||
  typeof document.getElementById !== "function" ||
  typeof document.createElement !== "function" ||
  !document.documentElement
    ? undefined
    : document;

function addPrintSheet(): void {
  const doc = page();
  if (!doc || doc.getElementById("elyra-print")) return;
  const style = doc.createElement("style");
  style.id = "elyra-print";
  style.textContent = PRINT_SHEET;
  (doc.head ?? doc.documentElement).append(style);
}

/** The browser's own print, before the shell's took its name. */
const browserPrint: (() => void) | undefined =
  typeof window !== "undefined" && typeof window.print === "function" ? window.print.bind(window) : undefined;

/** Undoes the last print's marks and theme; null when nothing is printing. */
let unprint: (() => void) | null = null;

/**
 * Get the page ready for paper: the part marked, the light theme (unless
 * `<html data-print-theme="current">`), and `elyra:beforeprint` for what
 * draws itself (a chart), which then has two frames to do it.
 */
async function preparePrint(element: Element | null | undefined): Promise<void> {
  unprint?.();
  const doc = page();
  if (!doc) return;
  addPrintSheet();
  const html = doc.documentElement;
  const marked: Element[] = [];
  if (element) {
    element.setAttribute("data-elyra-print-target", "");
    marked.push(element);
    for (let up = element.parentElement; up; up = up.parentElement) {
      up.setAttribute("data-elyra-print-path", "");
      marked.push(up);
    }
    html.setAttribute("data-elyra-print-part", "");
  }
  // A report (RFC 0064) is its own pages: the paper its size, no margins but its own.
  const paper = reportPaper(element);
  let pageRule: HTMLStyleElement | null = null;
  if (paper) {
    pageRule = doc.createElement("style");
    pageRule.textContent = `@page { size: ${paper.width}mm ${paper.height}mm; margin: 0; }`;
    (doc.head ?? html).append(pageRule);
  }
  const theme = html.getAttribute("data-theme");
  const light = html.getAttribute("data-print-theme") !== "current";
  if (light) html.setAttribute("data-theme", "light");
  html.setAttribute("data-elyra-printing", "");
  const scope = globalThis as unknown as EventTarget & { removeEventListener?: EventTarget["removeEventListener"] };
  const done = () => {
    if (unprint !== done) return;
    unprint = null;
    for (const el of marked) {
      el.removeAttribute("data-elyra-print-target");
      el.removeAttribute("data-elyra-print-path");
    }
    html.removeAttribute("data-elyra-print-part");
    html.removeAttribute("data-elyra-printing");
    pageRule?.remove();
    if (light) {
      if (theme === null) html.removeAttribute("data-theme");
      else html.setAttribute("data-theme", theme);
    }
    for (const type of ["afterprint", "pointerdown", "keydown"]) scope.removeEventListener?.(type, done, true);
    scope.dispatchEvent?.(new Event("elyra:afterprint"));
  };
  unprint = done;
  scope.dispatchEvent?.(new Event("elyra:beforeprint"));
  await frames(2);
  // The system's dialog doesn't say when it's done: `afterprint` where the
  // webview sends it, else the first touch of the page once it's closed.
  setTimeout(() => {
    if (unprint !== done) return;
    for (const type of ["afterprint", "pointerdown", "keydown"]) scope.addEventListener?.(type, done, true);
  }, 0);
}

/** A report's paper (`@elyra/ui`'s `Report`, RFC 0064), from its `data-elyra-report="a4 portrait"`. */
function reportPaper(
  element: Element | null | undefined,
): { paper: "a4" | "letter"; landscape: boolean; width: number; height: number } | null {
  const said = element?.getAttribute?.("data-elyra-report");
  if (!said) return null;
  const [name, turn] = said.split(" ");
  const paper = name === "letter" ? "letter" : "a4";
  const landscape = turn === "landscape";
  const [w, h] = paper === "letter" ? [215.9, 279.4] : [210, 297];
  return landscape ? { paper, landscape, width: h, height: w } : { paper, landscape, width: w, height: h };
}

function frames(n: number): Promise<void> {
  const raf = (globalThis as { requestAnimationFrame?: (run: () => void) => number }).requestAnimationFrame;
  if (!raf) return Promise.resolve();
  return new Promise((resolve) => {
    const next = (left: number) => (left <= 0 ? resolve() : raf(() => next(left - 1)));
    next(n);
  });
}

/**
 * Print the window, or a part of it (`element`), with the system's print
 * dialog: the same on macOS (where the page's own `window.print()` does
 * nothing), Windows and Linux. The page is printed in the light theme, and
 * `@elyra/ui`'s components in their print form. Resolves once the dialog is
 * up; the page goes back as it was when the user is done with it. In the
 * shell, `window.print()` comes here.
 */
export async function print(options: PrintOptions = {}): Promise<void> {
  await preparePrint(options.element);
  try {
    if (inShell()) await winCall("print");
    else {
      browserPrint?.();
      // A browser's print blocks until its dialog closes.
      unprint?.();
    }
  } catch (error) {
    unprint?.();
    throw error;
  }
}

export interface PdfOptions extends PrintOptions {
  /** `"a4"` (the default) or `"letter"`. */
  paper?: "a4" | "letter";
  /** Turned on its side. */
  landscape?: boolean;
  /** In millimetres, 10 where not said. */
  margins?: { top?: number; right?: number; bottom?: number; left?: number };
}

/**
 * The window's page, or a part of it (`element`), as a PDF, without a
 * dialog: laid out by the webview on pages of the size asked for, as
 * `print()` would print it (the light theme, `@elyra/ui`'s print form). For
 * `files.save`, an attachment, the backend. Only in the shell.
 *
 * ```ts
 * await files.save(await pdf({ element: invoice }), { defaultName: "Invoice 1042.pdf" });
 * ```
 */
export async function pdf(options: PdfOptions = {}): Promise<Uint8Array> {
  if (!inShell()) throw new Error("pdf() is the shell's: a browser makes a PDF only through its print dialog");
  const page: Record<string, unknown> = {};
  // A report's pages are its own: its paper, and no margins but the ones it draws.
  const report = reportPaper(options.element);
  if (report) {
    page.paper = report.paper;
    page.landscape = report.landscape;
    page.margins = { top: 0, right: 0, bottom: 0, left: 0 };
  }
  if (options.paper !== undefined) page.paper = options.paper;
  if (options.landscape !== undefined) page.landscape = options.landscape;
  if (options.margins) {
    page.margins = Object.fromEntries(Object.entries(options.margins).filter(([, v]) => v !== undefined));
  }
  await preparePrint(options.element);
  try {
    const res = await ipcFetch(`${ORIGIN}/__window/pdf`, {
      method: "POST",
      headers: { "content-type": "application/msgpack" },
      body: pack(page),
    });
    if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
      throw new Error(`elyra pdf failed: ${await res.text()}`);
    }
    return new Uint8Array(await res.arrayBuffer());
  } finally {
    unprint?.();
  }
}

const printHandlers = new Set<() => void>();

/**
 * File → Print… (`SystemItem::Print`, ⌘P): the page in front says what's
 * printed, an invoice rather than the list around it. Without a handler, the
 * window prints. Returns the way to stop.
 */
export function onPrint(handler: () => void): () => void {
  printHandlers.add(handler);
  return () => printHandlers.delete(handler);
}

/**
 * In the shell: `window.print()` is the shell's, and Print… in the menu runs
 * `__ELYRA_PRINT__`. The browser's own stays as `__ELYRA_BROWSER_PRINT__`:
 * on Windows, it's the dialog the shell opens.
 */
function listenForPrint(): void {
  if (!inShell()) return;
  addPrintSheet();
  if (typeof window !== "undefined") {
    (globalThis as { __ELYRA_BROWSER_PRINT__?: () => void }).__ELYRA_BROWSER_PRINT__ = browserPrint;
    window.print = () => void print().catch(() => {});
  }
  (globalThis as { __ELYRA_PRINT__?: () => void }).__ELYRA_PRINT__ = () => {
    if (printHandlers.size === 0) void print().catch(() => {});
    else for (const handler of printHandlers) handler();
  };
}
listenForPrint();

/**
 * In the tray's popover (RFC 0019), Esc hides it, unless something on the
 * page handled it first (a dialog, a list, a picker): they mark it with
 * `preventDefault()` or stop it.
 */
function hideOnEscape(): void {
  const scope = globalThis as {
    __ELYRA_POPOVER__?: boolean;
    addEventListener?: (type: string, listener: (event: KeyboardEvent) => void) => void;
  };
  if (!scope.__ELYRA_POPOVER__ || typeof scope.addEventListener !== "function") return;
  scope.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !event.defaultPrevented) {
      void appWindow.hide().catch(() => {});
    }
  });
}
hideOnEscape();

// --- Quick Look (RFC 0041) --------------------------------------------------------

/** The Quick Look window: whether it's shown, and the route it shows. */
export interface QuickLookState {
  open: boolean;
  route: string | null;
}

const quickLookEvents = channel<QuickLookState>("elyra:quick-look");

/**
 * Quick Look (RFC 0041): one of the app's own routes, shown in a read-only
 * window beside this one, which keeps the focus. `$quickLook` says whether
 * it's open and what it shows; `<Table preview>` drives it from the keys.
 */
export const quickLook = {
  subscribe(handler: (value: QuickLookState) => void): () => void {
    return quickLookEvents.subscribe((v) => handler(v ?? { open: false, route: null }));
  },
  /** Show `route` (`/customers/42`) in it, opening it or moving it there. */
  async show(route: string): Promise<void> {
    await winCall("quick-look-show", route);
  },
  async hide(): Promise<void> {
    await winCall("quick-look-hide");
  },
  /** Whether this page is in the Quick Look window itself. */
  here(): boolean {
    return (globalThis as { __ELYRA_QUICK_LOOK__?: boolean }).__ELYRA_QUICK_LOOK__ === true;
  },
};

// In the Quick Look window, Esc and Space close it, as in Finder.
(() => {
  const scope = globalThis as {
    __ELYRA_QUICK_LOOK__?: boolean;
    addEventListener?: (type: string, listener: (event: KeyboardEvent) => void) => void;
  };
  if (!scope.__ELYRA_QUICK_LOOK__ || typeof scope.addEventListener !== "function") return;
  scope.addEventListener("keydown", (event) => {
    const typing = (event.target as { closest?: (s: string) => unknown } | null)?.closest?.(
      "input, textarea, select, [contenteditable]",
    );
    if (event.defaultPrevented || typing) return;
    if (event.key === "Escape" || event.key === " ") {
      event.preventDefault();
      void quickLook.hide().catch(() => {});
    }
  });
})();

/**
 * Events on `name` from now on. A channel is a store: a new subscriber is
 * handed its latest value at once — right for state, wrong for an event,
 * which would then fire twice (a deep link handled again, an old toast).
 * The `on*` helpers listen through this, so they only see what comes next.
 */
function onEvents<T>(name: string, run: (value: T | undefined) => void): () => void {
  let live = false;
  const off = channel<T>(name).subscribe((value) => {
    if (live) run(value);
  });
  live = true;
  return off;
}

/**
 * Subscribe to native file drops onto the window. The handler receives the
 * dropped files, each a {@link ChosenFile} a command can take. Returns an
 * unsubscribe function.
 */
export function onFileDrop(handler: (files: ChosenFile[]) => void): () => void {
  return onEvents<ChosenFile[]>("elyra:file-drop", (files) => {
    if (files) handler(files);
  });
}

/** Files held over the window, from {@link onFileDrag}. */
export interface FileDrag {
  /** Where the pointer is in the page, as `clientX` and `clientY` are. */
  x: number;
  y: number;
  /** What they are, not which: names and paths come with the drop. */
  files: { kind: "open" | "folder"; extension: string | null }[];
}

/**
 * Follow files dragged over the window (RFC 0113), to show where they can be
 * let go. The handler gets the drag as it comes in and moves, and `null` when
 * it's over: dropped (then {@link onFileDrop} has the files) or gone. Only
 * the window it's over hears of it. Returns an unsubscribe function.
 */
export function onFileDrag(handler: (drag: FileDrag | null) => void): () => void {
  return onEvents<(FileDrag & { device_pixels: boolean }) | null>("elyra:file-drag", (drag) => {
    if (!drag) return handler(null);
    const scale = drag.device_pixels ? globalThis.devicePixelRatio || 1 : 1;
    handler({ x: drag.x / scale, y: drag.y / scale, files: drag.files });
  });
}

/**
 * Subscribe to an OS-level global shortcut firing. The handler receives the
 * accelerator string (e.g. `"CmdOrCtrl+Shift+P"`) registered via
 * `App::global_shortcut`. Requires the app's `shortcuts` feature.
 */
export function onShortcut(handler: (accelerator: string) => void): () => void {
  return onEvents<string>("elyra:shortcut", (accel) => {
    if (accel) handler(accel);
  });
}

/**
 * Subscribe to native application-menu item clicks. The handler receives the
 * item id set in `App::menu`. Returns an unsubscribe function.
 */
export function onMenu(handler: (id: string) => void): () => void {
  return onEvents<string>("elyra:menu", (id) => {
    if (id) handler(id);
  });
}

/**
 * A change to a menu item, or to a submenu with an id (RFC 0055): what's set
 * changes, the rest stays.
 */
export interface MenuState {
  /** Clickable, or greyed out. */
  enabled?: boolean;
  /** A check item's mark; ignored on an item that isn't one. */
  checked?: boolean;
  /** The item's label, or the submenu's title. */
  label?: string;
}

/**
 * A menu item, or a submenu with an id, as it is now. `checked` is `null` on
 * anything that isn't a check item.
 */
export interface MenuItemState {
  enabled: boolean;
  checked: boolean | null;
  label: string;
}

async function menuCall<T>(op: string, body: unknown): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__menu/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(body),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw await commandError(`menu.${op}`, res);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

/**
 * The app's menu items at runtime (RFC 0055), declared in Rust with
 * `App::menu(..)`: grey one out, set a check item's mark, relabel one. Every
 * window's menu bar follows. A check item's mark doesn't flip on a click:
 * the app sets it from its own state. A submenu that has an id
 * (`Submenu::id`) changes its title the same way.
 *
 * ```ts
 * menu.set("doc.save", { enabled: dirty });
 * menu.set("doc.track", { checked: tracking });
 * menu.set("doc", { label: "Dokument" });
 * ```
 */
export const menu = {
  /** Change item or submenu `id`. `false` when the menu has neither. */
  set(id: string, state: MenuState): Promise<boolean> {
    return menuCall<boolean>("set", { id, ...state });
  },
  /** Item or submenu `id` as it is now, or `null`. */
  state(id: string): Promise<MenuItemState | null> {
    return menuCall<MenuItemState | null>("state", id);
  },
};

// --- The microphone (RFC 0032) -----------------------------------------------
//
// The shell records, not the page: `getUserMedia` isn't available on
// `elyra://` in WebKit, and each webview records in a format of its own. A
// recording is a 16 kHz mono WAV, handed over as a `ChosenFile`. Needs
// `App::microphone(why)` and elyra's `microphone` feature.

/** What a recording window hears on `elyra:microphone`. */
export type MicrophoneEvent =
  | { type: "level"; level: number }
  | { type: "stopped"; file: ChosenFile }
  | { type: "failed"; message: string };

async function micCall<T>(op: string, body: unknown = null): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__mic/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(body),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw await commandError(`microphone.${op}`, res);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

/**
 * Record from the system's default input, in the shell. One recording at a
 * time for the app; only the window that started it can stop it, and it
 * stops by itself at its longest (`maxSeconds`, at most the app's).
 */
export const microphone = {
  /** Start recording. Fails when there's no input, the user said no, or something records. */
  start(options: { maxSeconds?: number } = {}): Promise<void> {
    return micCall<boolean>("start", { max_seconds: options.maxSeconds ?? null }).then(() => undefined);
  },
  /** Stop, and get what was heard: a WAV a command can take. */
  stop(): Promise<ChosenFile> {
    return micCall<ChosenFile>("stop");
  },
  /** Stop, and keep nothing. */
  cancel(): Promise<void> {
    return micCall<boolean>("cancel").then(() => undefined);
  },
  /**
   * `file` (recorded, or one the user chose) as text, through the app's
   * server (`Backend::transcription()`). `language` is a hint: `"no"`, `"en"`.
   */
  transcribe(file: ChosenFile, options: { language?: string } = {}): Promise<string> {
    return micCall<string>("transcribe", { file, language: options.language ?? null });
  },
};

/** Subscribe to this window's recording: its level, and its end when it stopped by itself or failed. */
export function onMicrophone(handler: (event: MicrophoneEvent) => void): () => void {
  return onEvents<MicrophoneEvent>("elyra:microphone", (e) => {
    if (e) handler(e);
  });
}

// --- Diagnostics (RFC 0033) ----------------------------------------------------
//
// One plain-text file the user can read and send: the app's and Elyra's
// versions, the system, the connection, the outbox, the updates, the windows,
// the page's errors and the end of the log, with every token and secret left
// out. Needs `App::diagnostics()`; nothing is sent by the framework.

async function diagnosticsCall<T>(op: string): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__diagnostics/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(null),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw await commandError(`diagnostics.${op}`, res);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

/** The diagnostics the user can send. */
export const diagnostics = {
  /** What the file would hold: for an app's own "Report a problem" screen. */
  text(): Promise<string> {
    return diagnosticsCall<string>("text");
  },
  /**
   * The save dialog, then the file written where the user chose and shown in
   * Finder or Explorer: its path, or `null` when the user cancelled.
   */
  save(): Promise<string | null> {
    return diagnosticsCall<string | null>("save");
  },
};

/** An uncaught error or unhandled rejection, as the shell keeps it. */
interface PageError {
  message: string;
  at: string | null;
  kind: "error" | "rejection";
}

/** Noise every browser makes, not the app's error. */
const PAGE_NOISE = [/^ResizeObserver loop/, /^Script error\.?$/];
/** At most this many reported a minute: a loop that throws can't flood the log. */
const PAGE_ERRORS_PER_MINUTE = 20;
let pageErrorTimes: number[] = [];
let lastPageError = "";

/** `CustomerCard.svelte:41`: the first frame of a stack that names a place, without the origin or a query. */
function firstFrame(stack: string | undefined, message: string): string | null {
  if (!stack) return null;
  for (const raw of stack.split("\n")) {
    const line = raw.trim();
    if (!line || line === message || line.endsWith(message)) continue;
    // V8: `at fn (url:line:col)` / `at url:line:col`; WebKit: `fn@url:line:col`.
    const where = /\(?((?:[a-z]+:\/\/[^\s)]*?|\/[^\s)]*?)):(\d+):\d+\)?$/i.exec(line);
    if (!where) continue;
    const file = (where[1] ?? "").split(/[?#]/)[0]!.split("/").pop() ?? "";
    if (file) return `${file}:${where[2]}`;
  }
  return null;
}

function describeThrown(value: unknown): { message: string; stack?: string } {
  if (value instanceof Error) {
    return { message: `${value.name}: ${value.message}`, stack: value.stack };
  }
  if (typeof value === "string") return { message: value };
  try {
    return { message: JSON.stringify(value) ?? String(value) };
  } catch {
    return { message: String(value) };
  }
}

function reportPageError(error: PageError): void {
  if (PAGE_NOISE.some((noise) => noise.test(error.message))) return;
  const now = Date.now();
  const key = `${error.message}@${error.at}`;
  pageErrorTimes = pageErrorTimes.filter((t) => now - t < 60_000);
  if (key === lastPageError && pageErrorTimes.length > 0 && now - pageErrorTimes[pageErrorTimes.length - 1]! < 2_000) {
    return;
  }
  if (pageErrorTimes.length >= PAGE_ERRORS_PER_MINUTE) return;
  pageErrorTimes.push(now);
  lastPageError = key;
  try {
    void ipcFetch(`${ORIGIN}/__page-error`, {
      method: "POST",
      headers: { "content-type": "application/msgpack" },
      body: pack(error),
    }).catch(() => {});
  } catch {
    // Reporting an error must never be one.
  }
}

/** @internal An `error` event, as the window hands it over. */
export function __onPageError(event: {
  error?: unknown;
  message?: string;
  filename?: string;
  lineno?: number;
}): void {
  const { message, stack } =
    event.error !== undefined && event.error !== null ? describeThrown(event.error) : { message: event.message ?? "an error" };
  let at = firstFrame(stack, message);
  if (!at && event.filename) {
    const file = event.filename.split(/[?#]/)[0]!.split("/").pop();
    if (file) at = event.lineno ? `${file}:${event.lineno}` : file;
  }
  reportPageError({ message, at, kind: "error" });
}

/** @internal An `unhandledrejection`'s reason. */
export function __onRejection(reason: unknown): void {
  const { message, stack } = describeThrown(reason);
  reportPageError({ message, at: firstFrame(stack, message), kind: "rejection" });
}

/** @internal Forget what was reported, for tests. */
export function __resetPageErrors(): void {
  pageErrorTimes = [];
  lastPageError = "";
}

// In a release build the webview's console can't be opened: the shell keeps
// the page's errors for the diagnostics, and logs them with the target `page`.
if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
  window.addEventListener("error", (event) => __onPageError(event));
  window.addEventListener("unhandledrejection", (event) => __onRejection(event.reason));
}

// --- Settings store (framework built-in, always available) ------------------

async function storeCall<T>(op: string, arg?: unknown): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__store/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(arg ?? null),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw new Error(`elyra store "${op}" failed: ${await res.text()}`);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

/**
 * A persistent key-value settings store (JSON on disk, in the OS config dir).
 * Values are any JSON-serializable data.
 */
export const store = {
  get<T = unknown>(key: string): Promise<T | null> {
    return storeCall<T | null>("get", key);
  },
  set(key: string, value: unknown): Promise<void> {
    return storeCall<void>("set", { key, value });
  },
  delete(key: string): Promise<boolean> {
    return storeCall<boolean>("delete", key);
  },
  all(): Promise<Record<string, unknown>> {
    return storeCall<Record<string, unknown>>("all");
  },
  clear(): Promise<void> {
    return storeCall<void>("clear");
  },
};

// --- A list's saved views (RFC 0076) -----------------------------------------

/** A list's saved view: RFC 0070's keys, and whose it is. */
export interface SavedView {
  /** The server's id; on the machine, its name. */
  id: string;
  name: string;
  filters?: Record<string, unknown> | null;
  search?: string | null;
  sort?: string | null;
  direction?: "asc" | "desc" | null;
  group?: string | null;
  columns?: { hidden?: string[]; order?: string[]; pinned?: string[] } | null;
  /** Shared with the team (RFC 0076). */
  shared: boolean;
  /** Made by this user. */
  mine: boolean;
  /** Who made it, for a shared view of someone else's. */
  owner: string | null;
  /** Whether this user may rename, save again or delete it. */
  editable: boolean;
}

/** A list's views, and whether the user may share one. */
export interface SavedViews {
  data: SavedView[];
  /** Whether the user may share a view with the team (`elyra.views.share`). */
  can_share: boolean;
  /** Whether they're kept on a server, else on this machine. */
  server: boolean;
}

async function viewsCall<T>(op: string, arg: Record<string, unknown>): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__views/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(arg),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw await commandError(`views.${op}`, res);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

/** A view's own keys, as it's saved. */
function viewDefinition(view: Partial<SavedView>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const key of ["filters", "search", "sort", "direction", "group", "columns"] as const) {
    if (view[key] !== undefined && view[key] !== null) out[key] = view[key];
  }
  return out;
}

/**
 * A list's saved views (RFC 0076): on the server when the app keeps them
 * there (`Backend::views()`, the package's `Route::elyraViews()`), the
 * user's on every machine and the team's shared; else in the settings
 * store, on this machine. A `Table` with `views` and `persist` keeps its
 * views here.
 */
export const views = {
  list(list: string): Promise<SavedViews> {
    return viewsCall<SavedViews>("list", { list });
  },
  /** Save a new view; `shared` for the team, when the user may share. */
  save(list: string, view: Partial<SavedView> & { name: string }, options: { shared?: boolean } = {}): Promise<SavedView> {
    return viewsCall<SavedView>("save", { list, name: view.name, view: viewDefinition(view), shared: !!options.shared });
  },
  /** Rename a view, save what it asks again (`view`), or share it. */
  update(list: string, id: string, change: { name?: string; view?: Partial<SavedView>; shared?: boolean }): Promise<SavedView> {
    const arg: Record<string, unknown> = { list, id };
    if (change.name !== undefined) arg.name = change.name;
    if (change.view !== undefined) arg.view = viewDefinition(change.view);
    if (change.shared !== undefined) arg.shared = change.shared;
    return viewsCall<SavedView>("update", arg);
  },
  remove(list: string, id: string): Promise<void> {
    return viewsCall<void>("remove", { list, id });
  },
  /** `run(list)` when a list's views changed on another machine. */
  onChange(run: (list: string) => void): () => void {
    return onEvents<{ list?: string }>("elyra:views", (change) => {
      if (change?.list) run(change.list);
    });
  },
};

// --- Autostart (the `autostart` feature) ------------------------------------

async function autostartCall<T>(op: string): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__autostart/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(null),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw new Error(`elyra autostart "${op}" failed: ${await res.text()}`);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

/** Launch-at-login control (requires the app's `autostart` feature). */
export const autostart = {
  enable(): Promise<void> {
    return autostartCall<void>("enable");
  },
  disable(): Promise<void> {
    return autostartCall<void>("disable");
  },
  isEnabled(): Promise<boolean> {
    return autostartCall<boolean>("status");
  },
};

// --- Sidecar processes (the `sidecar` feature) ------------------------------

async function sidecarCall<T>(op: string, arg?: unknown): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__sidecar/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(arg ?? null),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw new Error(`elyra sidecar "${op}" failed: ${await res.text()}`);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

/** An event from a sidecar process (on the `elyra:sidecar` channel). */
export interface SidecarEvent {
  id: number;
  kind: "data" | "exit";
  stream?: "stdout" | "stderr";
  line?: string;
  code?: number | null;
}

/** Spawn and manage sidecar child processes (requires the `sidecar` feature). */
export const sidecar = {
  /** Spawn a process; resolves to its id (used by `write` / `kill` and events). */
  spawn(program: string, args: string[] = []): Promise<number> {
    return sidecarCall<number>("spawn", { program, args });
  },
  /** Write to a sidecar's stdin. */
  write(id: number, data: string): Promise<boolean> {
    return sidecarCall<boolean>("write", { id, data });
  },
  /** Ask a sidecar to terminate. */
  kill(id: number): Promise<boolean> {
    return sidecarCall<boolean>("kill", id);
  },
};

/** Subscribe to sidecar output + exit events. Returns an unsubscribe function. */
export function onSidecar(handler: (event: SidecarEvent) => void): () => void {
  return onEvents<SidecarEvent>("elyra:sidecar", (e) => {
    if (e) handler(e);
  });
}

// --- AI agents (MCP) -----------------------------------------------------------

/** What an AI agent is doing in the app, on the `elyra:mcp` channel. */
export interface AgentActivity {
  /** The command the agent runs. */
  tool: string;
  /** The MCP client's name, as it gave it. */
  client: string;
  phase: "started" | "finished";
  /** On `finished`: whether it succeeded. */
  ok: boolean | null;
}

/**
 * Subscribe to what AI agents do in the app over MCP — for an indicator like
 * "Claude is adding a customer…". Returns an unsubscribe function.
 */
export function onAgent(handler: (activity: AgentActivity) => void): () => void {
  return onEvents<AgentActivity>("elyra:mcp", (a) => {
    if (a) handler(a);
  });
}

// --- The app's assistant (RFC 0011) ---------------------------------------------

/** What happens in this window's conversation, on `elyra:assistant`. */
export type AssistantEvent =
  | {
      type: "tool";
      tool: string;
      phase: "started" | "finished";
      ok: boolean | null;
      /** On a step that succeeded: where its record is in the app (RFC 0013). */
      link?: string | null;
    }
  | { type: "confirm"; id: string; tool: string; description: string; arguments: unknown }
  /** A piece of what the model is writing, in step `step` (RFC 0018). */
  | { type: "text"; step: number; text: string }
  /** The answer, with the pages it cites when the assistant may search the web. */
  | { type: "answer"; text: string; citations?: AssistantCitation[] }
  | { type: "error"; message: string }
  | { type: "stopped" }
  /**
   * Code the model runs in Anthropic's sandbox (RFC 0027, code mode):
   * `started` with its `code`, then `finished` with `ok` and its `output`.
   * The tool steps between are its calls.
   */
  | { type: "script"; id: string; phase: "started" | "finished"; code?: string; ok?: boolean; output?: string };

/**
 * A page an answer cites (RFC 0051): `start` to `end` is the part of the
 * answer's text it backs, as a string's indices count.
 */
export interface AssistantCitation {
  url: string;
  title?: string;
  start: number;
  end: number;
}

/** One line of the conversation, as the panel shows it. */
export type AssistantItem =
  | { kind: "user"; text: string }
  /**
   * What the model said. While it's being written (RFC 0018), `streaming`
   * and its `step`: the text grows until a tool step, or the answer, ends it.
   */
  | { kind: "answer"; text: string; step?: number; streaming?: boolean; citations?: AssistantCitation[] }
  | { kind: "error"; text: string }
  /**
   * A command the assistant ran; `ok` is `null` while it runs. `link` is the
   * app path of the record it touched, from `#[command(link = "..")]`.
   */
  | { kind: "tool"; tool: string; ok: boolean | null; link?: string }
  /**
   * Code the model ran (RFC 0027): its code, each call it made (as a tool
   * step), what it printed; `ok` is `null` while it runs.
   */
  | {
      kind: "script";
      id: string;
      code: string;
      ok: boolean | null;
      output?: string;
      calls: Array<{ tool: string; ok: boolean | null; link?: string }>;
    }
  | { kind: "stopped" };

/** This window's conversation with the app's assistant. */
export interface AssistantState {
  /** Whether the built-in panel is open. */
  open: boolean;
  /** Whether a turn is running. */
  busy: boolean;
  items: AssistantItem[];
}

/** Where the assistant reaches its model: the backend, the user's own key, `AiProvider`, or none. */
export type AssistantSource = "backend" | "keychain" | "environment" | "none";

/** A question the assistant asks before a command runs (`Assistant::confirm`). */
export interface AssistantConfirmation {
  id: string;
  tool: string;
  description: string;
  arguments: unknown;
}

let assistantCurrent: AssistantState = { open: false, busy: false, items: [] };
const assistantSubscribers = new Set<(state: AssistantState) => void>();
let assistantFollowing = false;
/** Whether this app has an assistant, once asked. */
let assistantAvailable: boolean | undefined;

function assistantSet(next: Partial<AssistantState>): void {
  assistantCurrent = { ...assistantCurrent, ...next };
  for (const run of assistantSubscribers) run(assistantCurrent);
  renderAssistant();
}

async function assistantCall<T>(op: string, body: unknown = null): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__assistant/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(body),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw await commandError(`assistant.${op}`, res);
  }
  assistantAvailable = true;
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

/** The default answer to a question: the themed dialog. */
async function askToConfirm(c: AssistantConfirmation): Promise<boolean> {
  if (typeof document === "undefined") return false;
  const args =
    c.arguments && typeof c.arguments === "object" && Object.keys(c.arguments).length > 0
      ? `\n\n${JSON.stringify(c.arguments, null, 2)}`
      : "";
  return confirm(`${c.description || humanTool(c.tool)}${args}`, {
    title: say("assistant", "confirmTitle", { tool: humanTool(c.tool) }),
    confirmLabel: say("assistant", "allow"),
    cancelLabel: say("assistant", "deny"),
    danger: true,
  });
}

let confirming: (c: AssistantConfirmation) => Promise<boolean> | boolean = askToConfirm;

/** @internal Test hook: answer the assistant's questions without a dialog. */
export function __assistantConfirm(
  answer: ((c: AssistantConfirmation) => Promise<boolean> | boolean) | null,
): void {
  confirming = answer ?? askToConfirm;
}

/** `customers_destroy` → `customers destroy`. */
/** Whether `link` is a path in this app (`/customers/42`), not another site's. */
function appPath(link: unknown): link is string {
  return typeof link === "string" && link.startsWith("/") && !link.startsWith("//") && !/[\s\\]/.test(link);
}

function humanTool(tool: string): string {
  return tool.replace(/_/g, " ");
}

/** `items` with the answer being written, if any, ended. */
function ended(items: AssistantItem[], text?: string, citations?: AssistantCitation[]): AssistantItem[] {
  const last = items[items.length - 1];
  if (last?.kind !== "answer" || !last.streaming) return items;
  return [...items.slice(0, -1), answerItem(text ?? last.text, citations)];
}

/** A whole answer, with its citations when it has any. */
function answerItem(text: string, citations?: AssistantCitation[]): AssistantItem {
  return citations?.length ? { kind: "answer", text, citations } : { kind: "answer", text };
}

function onAssistantEvent(event: AssistantEvent | undefined): void {
  if (!event) return;
  const items = assistantCurrent.items;
  switch (event.type) {
    case "text": {
      // A piece after the turn ended (it was stopped meanwhile) is dropped.
      if (!assistantCurrent.busy) break;
      const last = items[items.length - 1];
      if (last?.kind === "answer" && last.streaming && last.step === event.step) {
        assistantSet({ items: [...items.slice(0, -1), { ...last, text: last.text + event.text }] });
      } else {
        assistantSet({ items: [...ended(items), { kind: "answer", text: event.text, step: event.step, streaming: true }] });
      }
      break;
    }
    case "script": {
      if (event.phase === "started") {
        const script: AssistantItem = { kind: "script", id: event.id, code: event.code ?? "", ok: null, calls: [] };
        assistantSet({ items: [...ended(items), script] });
      } else {
        assistantSet({
          items: items.map((i) =>
            i.kind === "script" && i.id === event.id ? { ...i, ok: event.ok ?? false, output: event.output ?? "" } : i,
          ),
        });
      }
      break;
    }
    case "tool": {
      // A call made while code runs is the code's: under its script.
      const running = items[items.length - 1];
      if (running?.kind === "script" && running.ok === null) {
        const calls = running.calls.slice();
        if (event.phase === "started") {
          calls.push({ tool: event.tool, ok: null });
        } else {
          const at = calls.map((c) => c.tool === event.tool && c.ok === null).lastIndexOf(true);
          if (at >= 0) {
            const link = event.ok && appPath(event.link) ? event.link! : undefined;
            calls[at] = { tool: event.tool, ok: event.ok ?? false, ...(link ? { link } : {}) };
          }
        }
        assistantSet({ items: [...items.slice(0, -1), { ...running, calls }] });
        break;
      }
      if (event.phase === "started") {
        assistantSet({ items: [...ended(items), { kind: "tool", tool: event.tool, ok: null }] });
      } else {
        // The latest running step of that tool is the one that finished.
        const at = items.map((i) => i.kind === "tool" && i.tool === event.tool && i.ok === null).lastIndexOf(true);
        const next = items.slice();
        if (at >= 0) {
          const link = event.ok && appPath(event.link) ? event.link! : undefined;
          next[at] = { kind: "tool", tool: event.tool, ok: event.ok ?? false, ...(link ? { link } : {}) };
        }
        assistantSet({ items: next });
      }
      break;
    }
    case "confirm": {
      const question: AssistantConfirmation = {
        id: event.id,
        tool: event.tool,
        description: event.description,
        arguments: event.arguments,
      };
      void Promise.resolve(confirming(question))
        .catch(() => false)
        .then((accept) => assistantCall("confirm", { id: question.id, accept }))
        .catch(() => {});
      break;
    }
    case "answer": {
      // The answer as written ends it, whole; one that wasn't streamed (an
      // older shell, a model that doesn't) is added.
      const last = items[items.length - 1];
      const streamed = last?.kind === "answer" && last.streaming;
      assistantSet({
        busy: false,
        items: streamed
          ? ended(items, event.text, event.citations)
          : [...items, answerItem(event.text, event.citations)],
      });
      break;
    }
    case "error":
      assistantSet({ busy: false, items: [...ended(items), { kind: "error", text: event.message }] });
      break;
    case "stopped":
      // What was written stays, ended.
      assistantSet({ busy: false, items: [...ended(items), { kind: "stopped" }] });
      break;
  }
}

/** Listen on `elyra:assistant` from the first use on: a turn's events must arrive. */
function followAssistant(): void {
  if (assistantFollowing) return;
  assistantFollowing = true;
  channel<AssistantEvent>("elyra:assistant").subscribe(onAssistantEvent);
}

/**
 * This window's conversation with the app's assistant (`App::assistant`), as
 * a Svelte store — `$assistant` — for an app that draws its own panel; or use
 * the built-in one, {@link openAssistant}. A command the assistant may only
 * run once the user agrees asks with the themed dialog.
 */
export const assistant = {
  subscribe(run: (state: AssistantState) => void): () => void {
    followAssistant();
    assistantSubscribers.add(run);
    run(assistantCurrent);
    return () => {
      assistantSubscribers.delete(run);
    };
  },
  /**
   * Send the user's `text`; the answer arrives in the store. The window's
   * route goes with it, for the assistant's note of the window (RFC 0013).
   */
  async ask(text: string): Promise<void> {
    const message = text.trim();
    if (!message || assistantCurrent.busy) return;
    followAssistant();
    assistantSet({ busy: true, items: [...assistantCurrent.items, { kind: "user", text: message }] });
    try {
      await assistantCall("prompt", { text: message, route: routeText() });
    } catch (e) {
      const why = e instanceof CommandError ? e.detail : String(e);
      assistantSet({ busy: false, items: [...assistantCurrent.items, { kind: "error", text: why }] });
    }
  },
  /**
   * Tell the assistant what's selected in this window (RFC 0013):
   * `assistant.selected("customers", [4, 7])`, and `[]` to clear it. Only
   * the kind and the ids go, into the next turn's note, and only while the
   * window stays on this route. Does nothing in an app without an assistant.
   * `total` says how many are selected when `ids` are only the first of
   * them (a table sends at most 1,000, RFC 0077).
   */
  async selected(kind: string, ids: readonly (string | number)[], options: { total?: number } = {}): Promise<void> {
    if (!(await probeAssistant())) return;
    const body: Record<string, unknown> = { kind, ids: [...ids], route: routeText() };
    if (typeof options.total === "number" && options.total > ids.length) body.total = options.total;
    await assistantCall("selected", body);
  },
  /** Stop the turn that's running; a command already running finishes. */
  stop(): Promise<boolean> {
    return assistantCall<boolean>("stop");
  },
  /** Start a new conversation. */
  async reset(): Promise<void> {
    await assistantCall("reset");
    assistantSet({ busy: false, items: [] });
  },
  /** The commands the signed-in user's assistant may use now. */
  tools(): Promise<string[]> {
    return assistantCall<string[]>("tools");
  },
  /**
   * The app's suggestions for an empty conversation (`Assistant::prompt`):
   * those the signed-in user may do in this window.
   */
  prompts(): Promise<AssistantPrompt[]> {
    return assistantCall<AssistantPrompt[]>("prompts");
  },
  /**
   * Suggestions for `argument` of suggestion `prompt` as the user has typed
   * `value` (`Prompt::complete`): its source, run as the user in this
   * window. None for an argument without one.
   */
  complete(prompt: string, argument: string, value: string): Promise<string[]> {
    return assistantCall<string[]>("complete", { prompt, argument, value });
  },
  /** Where the model is reached. */
  source(): Promise<AssistantSource> {
    return assistantCall<AssistantSource>("source");
  },
  /**
   * Keep the user's own Anthropic key in the OS keychain, or forget it with
   * `null`. Write-only: it is never read back. Resolves whether one is kept.
   */
  setKey(key: string | null): Promise<boolean> {
    return assistantCall<boolean>("key", key);
  },
};

/** A suggestion for an empty conversation, as the app defined it. */
export interface AssistantPrompt {
  name: string;
  /** The suggestion's label. */
  title: string;
  description?: string;
  /** What it asks; `{name}` is an argument the user fills in. */
  text: string;
  /** `completes`: the panel suggests values as it's typed (`assistant.complete`). */
  arguments: { name: string; description: string; required: boolean; completes?: boolean }[];
}

/** Whether the app has an assistant (asked once, then remembered). */
function probeAssistant(): Promise<boolean> {
  if (assistantAvailable !== undefined) return Promise.resolve(assistantAvailable);
  return assistantCall("source").then(
    () => true,
    () => {
      assistantAvailable = false;
      return false;
    },
  );
}

const ASSISTANT_STYLE = `
.elyra-assistant{position:fixed;top:0;right:0;bottom:0;z-index:2147483000;width:380px;max-width:100vw;display:flex;flex-direction:column;background:var(--elyra-raised,var(--surface,var(--panel,#1e2030)));color:var(--elyra-text,var(--text,#c0caf5));border-left:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.1)));box-shadow:var(--elyra-shadow,-20px 0 50px rgba(0,0,0,.35));font:14px/1.5 system-ui,-apple-system,sans-serif}
.elyra-assistant header{display:flex;align-items:center;gap:8px;padding:12px 14px;border-bottom:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.08)))}
.elyra-assistant header strong{flex:1;font-size:14px}
.elyra-assistant header button,.elyra-assistant .link{background:none;border:0;color:var(--elyra-muted,var(--muted,var(--text-dim,#8387a2)));font:inherit;font-size:12px;cursor:pointer;padding:2px 4px}
.elyra-assistant header button:hover,.elyra-assistant .link:hover{color:var(--elyra-text,var(--text,#c0caf5))}
.elyra-assistant-log{flex:1;overflow:auto;padding:14px;display:flex;flex-direction:column;gap:10px}
.elyra-assistant-empty{color:var(--elyra-muted,var(--muted,var(--text-dim,#8387a2)));font-size:13px}
.elyra-assistant-suggestions{display:flex;flex-wrap:wrap;gap:6px}
.elyra-assistant-suggestions button{padding:5px 10px;border-radius:999px;border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.14)));background:transparent;color:var(--elyra-text,var(--text,#c0caf5));font:inherit;font-size:12px;cursor:pointer}
.elyra-assistant-suggestions button:hover,.elyra-assistant-suggestions button:focus-visible{border-color:var(--elyra-accent,var(--accent,#7aa2f7));outline:none}
.elyra-assistant-msg{padding:8px 11px;border-radius:10px;white-space:pre-wrap;word-wrap:break-word;max-width:92%}
.elyra-assistant-msg.user{align-self:flex-end;background:var(--elyra-accent,var(--accent,#7aa2f7));color:var(--elyra-on-accent,#0b0b12)}
.elyra-assistant-msg.answer{align-self:flex-start;background:var(--elyra-bg,var(--bg,#16161e))}
.elyra-assistant-answer{margin:0;white-space:pre-wrap}
.elyra-assistant-cite{margin-left:1px;color:var(--elyra-accent,#7aa2f7);font-size:.75em;font-variant-numeric:tabular-nums}
.elyra-assistant-sources{margin:8px 0 0;padding:6px 0 0 18px;border-top:1px solid var(--elyra-border,#2a2b3d);font-size:.85em;color:var(--elyra-muted,#8b8fa3)}
.elyra-assistant-sources li{margin:2px 0;overflow-wrap:anywhere}
.elyra-assistant-msg.streaming::after{content:"▍";margin-left:1px;opacity:.6;animation:elyra-caret 1s steps(2,start) infinite}
@keyframes elyra-caret{to{visibility:hidden}}
.elyra-assistant-msg.error{align-self:flex-start;background:color-mix(in srgb,var(--elyra-danger,#f7768e) 12%,transparent);color:var(--elyra-danger,#f7768e)}
.elyra-assistant-step{align-self:flex-start;font-size:12px;color:var(--elyra-muted,var(--muted,var(--text-dim,#8387a2)))}
.elyra-assistant-link{color:inherit;text-decoration:underline;text-decoration-color:color-mix(in srgb,currentColor 40%,transparent);text-underline-offset:2px}
.elyra-assistant-link:hover{color:var(--elyra-accent,var(--accent,#7aa2f7))}
.elyra-assistant-step.failed{color:var(--elyra-danger,#f7768e)}
.elyra-assistant-script{align-self:stretch}
.elyra-assistant-script summary{cursor:pointer}
.elyra-assistant-script .elyra-assistant-step{margin-left:12px}
.elyra-assistant-code{margin:6px 0;padding:8px 10px;max-height:220px;overflow:auto;border-radius:8px;background:var(--elyra-bg,var(--bg,#16161e));color:var(--elyra-text,var(--text,#c0caf5));font:12px/1.45 var(--elyra-font-mono,ui-monospace,monospace);white-space:pre-wrap;word-break:break-word}
.elyra-assistant-code.output{color:var(--elyra-muted,var(--muted,var(--text-dim,#8387a2)))}
.elyra-assistant form{display:flex;gap:8px;padding:12px 14px;border-top:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.08)))}
.elyra-assistant textarea,.elyra-assistant input{flex:1;resize:none;box-sizing:border-box;padding:8px 10px;border-radius:8px;border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.14)));background:var(--elyra-bg,var(--bg,#16161e));color:var(--elyra-text,var(--text,#c0caf5));font:inherit}
.elyra-assistant textarea:focus,.elyra-assistant input:focus{outline:none;border-color:var(--elyra-accent,var(--accent,#7aa2f7))}
.elyra-assistant form button{padding:7px 14px;border-radius:8px;border:1px solid var(--elyra-accent,var(--accent,#7aa2f7));background:var(--elyra-accent,var(--accent,#7aa2f7));color:var(--elyra-on-accent,#0b0b12);font:inherit;font-weight:600;cursor:pointer}
.elyra-assistant form button.stop{background:transparent;color:var(--elyra-text,var(--text,#c0caf5));border-color:var(--elyra-border,var(--border,rgba(255,255,255,.2)))}
.elyra-assistant-key{padding:12px 14px;border-top:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.08)));font-size:13px;color:var(--elyra-muted,var(--muted,var(--text-dim,#8387a2)))}
.elyra-assistant-key form{padding:8px 0 0;border:0}
.elyra-assistant-ask{position:relative}
.elyra-assistant-complete{position:absolute;left:14px;right:14px;bottom:100%;margin:0 0 4px;padding:4px;list-style:none;max-height:200px;overflow:auto;border-radius:8px;border:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.14)));background:var(--elyra-raised,var(--surface,var(--panel,#1e2030)));box-shadow:var(--elyra-shadow,0 8px 24px rgba(0,0,0,.3))}
.elyra-assistant-complete li{padding:5px 8px;border-radius:6px;cursor:pointer;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.elyra-assistant-complete li[aria-selected=true],.elyra-assistant-complete li:hover{background:color-mix(in srgb,var(--elyra-accent,var(--accent,#7aa2f7)) 18%,transparent)}
.elyra-assistant{animation:elyra-from-right var(--elyra-duration-slow,260ms) var(--elyra-ease,cubic-bezier(.2,0,0,1))}
@keyframes elyra-from-right{from{opacity:0;transform:translateX(24px)}}
@media (prefers-reduced-motion:reduce){.elyra-assistant{animation:none}.elyra-assistant-msg.streaming::after{animation:none}}
`;

let assistantStyleInjected = false;
let assistantPanel: HTMLElement | null = null;
/** Where the model comes from, for the panel's key field. */
let assistantSource: AssistantSource | undefined;

/** Build a node with a class and, optionally, text (never HTML: the model's words are text). */
function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
  text?: string,
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function renderItem(item: AssistantItem): HTMLElement {
  switch (item.kind) {
    case "user":
      return el("div", "elyra-assistant-msg user", item.text);
    case "answer": {
      if (item.citations?.length && !item.streaming) return renderCited(item.text, item.citations);
      const bubble = el("div", `elyra-assistant-msg answer${item.streaming ? " streaming" : ""}`, item.text);
      // Read once, whole, not a piece at a time.
      if (item.streaming) bubble.setAttribute("aria-busy", "true");
      return bubble;
    }
    case "error":
      return el("div", "elyra-assistant-msg error", item.text);
    case "stopped":
      return el("div", "elyra-assistant-step", say("assistant", "stopped"));
    case "tool":
      return renderStep(item);
    case "script": {
      // One step that opens: the code, its calls, what it printed.
      const mark = item.ok === null ? "…" : item.ok ? " ✓" : say("assistant", "scriptFailed");
      const box = el("details", `elyra-assistant-step elyra-assistant-script${item.ok === false ? " failed" : ""}`);
      box.appendChild(el("summary", "", `${say("assistant", "script", { count: item.calls.length })}${mark}`));
      box.appendChild(el("pre", "elyra-assistant-code", item.code));
      for (const call of item.calls) box.appendChild(renderStep(call));
      if (item.output) box.appendChild(el("pre", "elyra-assistant-code output", item.output));
      return box;
    }
  }
}

/**
 * An answer from the web (RFC 0051): the text, a mark where each cited part
 * ends (`[1]`), and the sources below, numbered as they're first cited. A
 * page's address is a link only when it's `http(s)`; it opens in the
 * browser, never in the panel.
 */
function renderCited(text: string, citations: AssistantCitation[]): HTMLElement {
  const { parts, sources } = citedParts(text, citations);
  const wrap = el("div", "elyra-assistant-msg answer cited");
  const body = el("p", "elyra-assistant-answer");
  for (const part of parts) {
    if ("text" in part) {
      body.appendChild(document.createTextNode(part.text));
    } else {
      const sup = el("sup", "elyra-assistant-cite", part.marks.map((n) => `[${n}]`).join(""));
      sup.setAttribute("aria-label", say("assistant", "sourcesMarked", { marks: part.marks.join(", ") }));
      body.appendChild(sup);
    }
  }
  wrap.appendChild(body);
  if (sources.length) {
    const list = el("ol", "elyra-assistant-sources");
    list.setAttribute("aria-label", say("assistant", "sources"));
    for (const source of sources) {
      const li = el("li");
      if (source.href) {
        const a = el("a", "elyra-assistant-link", source.name) as HTMLAnchorElement;
        a.setAttribute("href", source.href);
        a.title = source.href;
        li.appendChild(a);
      } else {
        li.textContent = source.name;
      }
      list.appendChild(li);
    }
    wrap.appendChild(list);
  }
  return wrap;
}

/**
 * @internal An answer's text in pieces, with a mark of source numbers where
 * each cited part ends, and its sources in the order first cited (one per
 * page): what the panel draws. `href` is set for an `http(s)` page alone.
 */
export function citedParts(
  text: string,
  citations: AssistantCitation[],
): {
  parts: Array<{ text: string } | { marks: number[] }>;
  sources: Array<{ name: string; href: string | null }>;
} {
  const pages: AssistantCitation[] = [];
  const numberOf = (c: AssistantCitation): number => {
    const at = pages.findIndex((s) => s.url === c.url);
    if (at >= 0) return at + 1;
    pages.push(c);
    return pages.length;
  };
  const valid = citations
    .filter((c) => c.start >= 0 && c.end <= text.length && c.start < c.end)
    .sort((a, b) => a.end - b.end || a.start - b.start);
  const parts: Array<{ text: string } | { marks: number[] }> = [];
  let at = 0;
  for (let i = 0; i < valid.length; ) {
    const end = valid[i]!.end;
    if (end > at) parts.push({ text: text.slice(at, end) });
    const marks: number[] = [];
    while (i < valid.length && valid[i]!.end === end) {
      const n = numberOf(valid[i++]!);
      if (!marks.includes(n)) marks.push(n);
    }
    parts.push({ marks });
    at = end;
  }
  if (at < text.length || parts.length === 0) parts.push({ text: text.slice(at) });
  const sources = pages.map((page) => ({
    name: page.title || hostOf(page.url) || page.url,
    href: /^https?:\/\//i.test(page.url) ? page.url : null,
  }));
  return { parts, sources };
}

/** `https://snl.no/x` → `snl.no`, for a source with no title. */
function hostOf(url: string): string | null {
  try {
    return new URL(url).host || null;
  } catch {
    return null;
  }
}

/** A command the assistant ran, with its link into the app when it has one. */
function renderStep(item: { tool: string; ok: boolean | null; link?: string }): HTMLElement {
  const mark = item.ok === null ? "…" : item.ok ? " ✓" : " — failed";
  const text = `${humanTool(item.tool)}${mark}`;
  if (item.link && appPath(item.link)) {
    // Into the app, through the router: only ever a `#/…` link.
    const step = el("div", "elyra-assistant-step");
    const a = el("a", "elyra-assistant-link", text) as HTMLAnchorElement;
    a.setAttribute("href", `#${item.link}`);
    a.title = item.link;
    step.appendChild(a);
    return step;
  }
  return el("div", `elyra-assistant-step${item.ok === false ? " failed" : ""}`, text);
}

/** Redraw the built-in panel from the store, keeping what the user is typing. */
function renderAssistant(): void {
  const panel = assistantPanel;
  if (!panel) return;
  const log = panel.querySelector(".elyra-assistant-log") as HTMLElement;
  log.replaceChildren(
    ...(assistantCurrent.items.length
      ? assistantCurrent.items.map(renderItem)
      : [el("div", "elyra-assistant-empty", say("assistant", "empty")), ...suggestions(panel)]),
  );
  const last = assistantCurrent.items[assistantCurrent.items.length - 1];
  const writing = last?.kind === "answer" && last.streaming;
  if (assistantCurrent.busy && !writing) log.appendChild(el("div", "elyra-assistant-step", say("assistant", "thinking")));
  log.scrollTop = log.scrollHeight;
  const send = panel.querySelector(".elyra-assistant-send") as HTMLButtonElement;
  send.textContent = assistantCurrent.busy ? say("assistant", "stop") : say("assistant", "send");
  send.classList.toggle("stop", assistantCurrent.busy);

  const key = panel.querySelector(".elyra-assistant-key") as HTMLElement;
  key.hidden = assistantSource !== "none";
  const forget = panel.querySelector(".elyra-assistant-forget") as HTMLElement;
  forget.hidden = assistantSource !== "keychain";
}

/** The app's suggestions for this window, read when the panel opens. */
let assistantPrompts: AssistantPrompt[] = [];

/** The suggestions, as buttons under the empty conversation. */
function suggestions(panel: HTMLElement): HTMLElement[] {
  if (assistantPrompts.length === 0) return [];
  const list = el("div", "elyra-assistant-suggestions");
  list.setAttribute("role", "group");
  list.setAttribute("aria-label", say("assistant", "suggestions"));
  for (const prompt of assistantPrompts) {
    const button = el("button", "", prompt.title);
    button.type = "button";
    if (prompt.description) button.title = prompt.description;
    button.addEventListener("click", () => usePrompt(panel, prompt));
    list.appendChild(button);
  }
  return [list];
}

/**
 * A suggestion chosen: asked at once, or, when it takes arguments, put in
 * the input with the first `{argument}` selected to type over.
 */
function usePrompt(panel: HTMLElement, prompt: AssistantPrompt): void {
  if (prompt.arguments.length === 0) {
    void assistant.ask(prompt.text);
    return;
  }
  const input = panel.querySelector(".elyra-assistant-input") as HTMLTextAreaElement;
  input.value = prompt.text;
  input.focus();
  selectArgument(panel, prompt, input, 0);
}

/**
 * The argument being typed over, when it has suggestions: what's before and
 * after it in the input stay as they were, so what's between is its value.
 */
interface Filling {
  prompt: AssistantPrompt;
  argument: string;
  before: string;
  after: string;
}
let filling: Filling | null = null;
/** The suggestions shown, and the one ↑ ↓ are on (-1: none). */
let completions: { values: string[]; active: number } = { values: [], active: -1 };
let completing: ReturnType<typeof setTimeout> | undefined;
/** Each ask's number: an answer to an older one is dropped. */
let completeAsked = 0;
const COMPLETE_LIST = "elyra-assistant-complete";

/** Select the first `{argument}` from `from` on, to type over; follow it if it completes. */
function selectArgument(panel: HTMLElement, prompt: AssistantPrompt, input: HTMLTextAreaElement, from: number): boolean {
  const text = input.value;
  const next = prompt.arguments
    .map((a) => ({ argument: a, at: text.indexOf(`{${a.name}}`, from) }))
    .filter((p) => p.at >= 0)
    .sort((a, b) => a.at - b.at)[0];
  showCompletions(panel, []);
  filling = null;
  if (!next) return false;
  const end = next.at + next.argument.name.length + 2;
  input.setSelectionRange(next.at, end);
  if (next.argument.completes) {
    filling = { prompt, argument: next.argument.name, before: text.slice(0, next.at), after: text.slice(end) };
  }
  return true;
}

/** What's typed for the argument being filled, or `null` once the rest was changed. */
function typedArgument(input: HTMLTextAreaElement): string | null {
  if (!filling) return null;
  const { before, after } = filling;
  const text = input.value;
  if (text.length < before.length + after.length || !text.startsWith(before) || !text.endsWith(after)) return null;
  const typed = text.slice(before.length, text.length - after.length);
  return typed.includes("\n") ? null : typed;
}

/** Ask for suggestions for what's typed, a moment after the last key. */
function onArgumentInput(panel: HTMLElement, input: HTMLTextAreaElement): void {
  clearTimeout(completing);
  const typed = typedArgument(input);
  if (typed === null || !filling) {
    filling = null;
    showCompletions(panel, []);
    return;
  }
  const { prompt, argument } = filling;
  const asked = ++completeAsked;
  completing = setTimeout(() => {
    void assistant.complete(prompt.name, argument, typed).then(
      (values) => {
        if (asked === completeAsked && filling) showCompletions(panel, values);
      },
      () => {},
    );
  }, 150);
}

/** Show `values` over the input as a list to pick from, or nothing. */
function showCompletions(panel: HTMLElement, values: string[]): void {
  completions = { values, active: -1 };
  const input = panel.querySelector(".elyra-assistant-input") as HTMLTextAreaElement | null;
  panel.querySelector(`.${COMPLETE_LIST}`)?.remove();
  input?.removeAttribute("aria-activedescendant");
  if (!input || values.length === 0) {
    input?.removeAttribute("aria-controls");
    return;
  }
  const list = el("ul", COMPLETE_LIST);
  list.id = COMPLETE_LIST;
  list.setAttribute("role", "listbox");
  list.setAttribute(
    "aria-label",
    filling?.argument ? say("assistant", "suggestionsFor", { argument: filling.argument }) : say("assistant", "suggestions"),
  );
  values.forEach((value, i) => {
    const item = el("li", "", value);
    item.id = `${COMPLETE_LIST}-${i}`;
    item.setAttribute("role", "option");
    item.setAttribute("aria-selected", "false");
    // Keep the focus in the input.
    item.addEventListener("mousedown", (e) => e.preventDefault());
    item.addEventListener("click", () => chooseCompletion(panel, input, value));
    list.appendChild(item);
  });
  input.setAttribute("aria-controls", COMPLETE_LIST);
  input.closest("form")?.prepend(list);
}

function moveCompletion(panel: HTMLElement, input: HTMLTextAreaElement, by: number): void {
  const n = completions.values.length;
  completions.active = completions.active < 0 ? (by > 0 ? 0 : n - 1) : (completions.active + by + n) % n;
  panel.querySelectorAll(`.${COMPLETE_LIST} [role=option]`).forEach((item, i) => {
    item.setAttribute("aria-selected", String(i === completions.active));
    if (i === completions.active) item.scrollIntoView?.({ block: "nearest" });
  });
  input.setAttribute("aria-activedescendant", `${COMPLETE_LIST}-${completions.active}`);
}

/** Put `value` in for the argument, and go on to the next one. */
function chooseCompletion(panel: HTMLElement, input: HTMLTextAreaElement, value: string): void {
  if (!filling) return;
  const { prompt, before, after } = filling;
  input.value = before + value + after;
  const at = before.length + value.length;
  input.focus();
  if (!selectArgument(panel, prompt, input, at)) input.setSelectionRange(at, at);
}

/**
 * The input's keys while suggestions show: ↑ ↓ move, Enter takes the one
 * moved to, Tab that one or the first, Esc closes them (not the panel).
 * Whether the key was theirs.
 */
function completionKey(panel: HTMLElement, input: HTMLTextAreaElement, e: KeyboardEvent): boolean {
  if (completions.values.length === 0) return false;
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    moveCompletion(panel, input, e.key === "ArrowDown" ? 1 : -1);
  } else if ((e.key === "Enter" && !e.shiftKey && completions.active >= 0) || e.key === "Tab") {
    chooseCompletion(panel, input, completions.values[Math.max(completions.active, 0)]!);
  } else if (e.key === "Escape") {
    e.stopPropagation();
    showCompletions(panel, []);
  } else {
    return false;
  }
  e.preventDefault();
  return true;
}

function readPrompts(): void {
  void assistant.prompts().then(
    (prompts) => {
      assistantPrompts = prompts;
      renderAssistant();
    },
    // An app older than prompts: none.
    () => {},
  );
}

function readSource(): void {
  void assistant.source().then(
    (source) => {
      assistantSource = source;
      renderAssistant();
    },
    () => {},
  );
}

function onAssistantKeydown(e: KeyboardEvent): void {
  if (e.key === "Escape" && assistantPanel && !document.querySelector(".elyra-modal-overlay")) {
    e.preventDefault();
    closeAssistant();
  }
}

/** Close the built-in assistant panel; the conversation stays. */
export function closeAssistant(): void {
  if (!assistantPanel) return;
  document.removeEventListener("keydown", onAssistantKeydown);
  assistantPanel.remove();
  assistantPanel = null;
  assistantSet({ open: false });
}

/**
 * Open the built-in assistant panel, optionally sending `prompt` at once.
 * Needs `App::assistant(..)`. The model's answers are shown as text.
 */
export function openAssistant(prompt?: string): void {
  if (typeof document === "undefined") return;
  followAssistant();
  if (!assistantPanel) {
    if (!assistantStyleInjected) {
      assistantStyleInjected = true;
      const style = document.createElement("style");
      style.textContent = ASSISTANT_STYLE;
      document.head.appendChild(style);
    }
    const panel = el("aside", "elyra-assistant");
    panel.setAttribute("aria-label", say("assistant", "label"));

    const header = el("header");
    header.append(el("strong", "", say("assistant", "label")));
    const forget = el("button", "elyra-assistant-forget", say("assistant", "forgetKey"));
    forget.type = "button";
    forget.hidden = true;
    forget.addEventListener("click", () => {
      void assistant.setKey(null).then(readSource, () => {});
    });
    const fresh = el("button", "elyra-assistant-new", say("assistant", "new"));
    fresh.type = "button";
    fresh.title = say("assistant", "newTitle");
    fresh.addEventListener("click", () => void assistant.reset().catch(() => {}));
    const close = el("button", "elyra-assistant-close", say("assistant", "close"));
    close.type = "button";
    close.addEventListener("click", closeAssistant);
    header.append(forget, fresh, close);

    const log = el("div", "elyra-assistant-log");
    log.setAttribute("aria-live", "polite");

    // Without a model: the user's own key, kept in the keychain.
    const key = el("div", "elyra-assistant-key", say("assistant", "needsKey"));
    key.hidden = true;
    const keyForm = el("form");
    const keyInput = el("input");
    keyInput.type = "password";
    keyInput.placeholder = "sk-ant-…";
    keyInput.autocomplete = "off";
    const keySave = el("button", "", say("assistant", "save"));
    keySave.type = "submit";
    keyForm.append(keyInput, keySave);
    keyForm.addEventListener("submit", (e) => {
      e.preventDefault();
      const value = keyInput.value;
      keyInput.value = "";
      void assistant.setKey(value).then(readSource, () => {});
    });
    key.append(keyForm);

    const form = el("form", "elyra-assistant-ask");
    const input = el("textarea", "elyra-assistant-input");
    input.rows = 2;
    input.placeholder = say("assistant", "placeholder");
    const send = el("button", "elyra-assistant-send", say("assistant", "send"));
    send.type = "submit";
    form.append(input, send);
    form.addEventListener("submit", (e) => {
      e.preventDefault();
      if (assistantCurrent.busy) {
        void assistant.stop().catch(() => {});
        return;
      }
      const text = input.value;
      input.value = "";
      filling = null;
      showCompletions(panel, []);
      void assistant.ask(text);
    });
    input.addEventListener("input", () => onArgumentInput(panel, input));
    input.setAttribute("aria-autocomplete", "list");
    input.addEventListener("keydown", (e) => {
      if (completionKey(panel, input, e)) return;
      if (e.key === "Enter" && !e.shiftKey) {
        e.preventDefault();
        form.requestSubmit();
      }
    });

    panel.append(header, log, key, form);
    document.body.appendChild(panel);
    document.addEventListener("keydown", onAssistantKeydown);
    assistantPanel = panel;
    assistantSet({ open: true });
    readSource();
    readPrompts();
    input.focus();
  }
  if (prompt) void assistant.ask(prompt);
}

// --- Signing in to the Laravel backend (RFC 0005) -----------------------------

/** Whether the user is signed in to the app's backend, and as whom. */
export interface AuthState {
  signedIn: boolean;
  /** The user as the backend's `/api/user` answered. */
  user: unknown | null;
  /** Why the user is signed out: `"signed-out"` (they asked), `"expired"` (a `401`). */
  reason: string | null;
  /**
   * The server requests go to: the active one (RFC 0022). `null` while signed
   * out of a server chosen at sign-in. Absent from a backend older than 0.35.
   */
  server?: string | null;
}

const signedOut: AuthState = { signedIn: false, user: null, reason: null };
let authCurrent: AuthState | undefined;
const authSubscribers = new Set<(state: AuthState) => void>();
let authFollowing: (() => void) | undefined;

function authSet(state: AuthState): void {
  authCurrent = state;
  for (const run of authSubscribers) run(state);
}

async function authCall(op: string, body: unknown): Promise<AuthState> {
  const res = await ipcFetch(`${ORIGIN}/__auth/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(body),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw await commandError(`auth.${op}`, res);
  }
  const state = unpack(new Uint8Array(await res.arrayBuffer())) as AuthState;
  authSet(state);
  return state;
}

/**
 * Signing in to the app's Laravel backend. The token stays in the OS keychain
 * on the Rust side; the page never sees it. Also a Svelte store: `$auth` is
 * the current {@link AuthState}.
 */
export const auth = {
  /** Sign in. A wrong password is a `ValidationError`, per field, like a form. */
  signIn(email: string, password: string): Promise<AuthState> {
    return authCall("sign-in", { email, password });
  },
  /**
   * Sign out: the token is revoked on the server when it can be, and
   * forgotten. Refused with kind `pending_changes` while writes wait in the
   * {@link outbox} — ask the user, then {@link auth.signOutDiscarding}.
   */
  signOut(): Promise<AuthState> {
    return authCall("sign-out", null);
  },
  /** Sign out, dropping the writes that haven't been sent. */
  signOutDiscarding(): Promise<AuthState> {
    return authCall("sign-out-discarding", null);
  },
  /**
   * Make another server the user is signed in to the active one (RFC 0022):
   * nothing is revoked. `$auth` and {@link accounts} follow.
   */
  switchTo(server: string): Promise<AuthState> {
    return authCall("switch", { server });
  },
  /**
   * Sign out of one server: its token is revoked there. The active one: the
   * next server becomes active, and only the last one leaves the user signed
   * out. Refused with kind `pending_changes` while its writes wait.
   */
  signOutOf(server: string): Promise<AuthState> {
    return authCall("sign-out-of", { server });
  },
  /** {@link auth.signOutOf}, dropping that server's writes that haven't been sent. */
  signOutOfDiscarding(server: string): Promise<AuthState> {
    return authCall("sign-out-of-discarding", { server });
  },
  /**
   * Put another workspace's token in use (RFC 0031; a backend with
   * `.token_per_workspace(..)`): on the active server, or on another, which
   * becomes active. Nothing is revoked. `$auth` and {@link accounts} follow.
   */
  switchWorkspace(server: string, workspace: string): Promise<AuthState> {
    return authCall("switch-workspace", { server, workspace });
  },
  /**
   * Sign out of one workspace: its token is revoked. The one in use: the
   * server's next takes its place; the server's last: {@link auth.signOutOf}.
   * Refused with kind `pending_changes` while its writes wait.
   */
  signOutOfWorkspace(server: string, workspace: string): Promise<AuthState> {
    return authCall("sign-out-of-workspace", { server, workspace });
  },
  /** Sign out of every server. Refused with kind `pending_changes` while any writes wait. */
  signOutAll(): Promise<AuthState> {
    return authCall("sign-out-all", null);
  },
  /** Sign out of every server, dropping every write that hasn't been sent. */
  signOutAllDiscarding(): Promise<AuthState> {
    return authCall("sign-out-all-discarding", null);
  },
  /** The state now (reading the user once, for a sign-in from an earlier run). */
  state(): Promise<AuthState> {
    return authCall("state", null);
  },
  /** Svelte's store contract: called now, and on every sign-in and sign-out. */
  subscribe(run: (state: AuthState) => void): () => void {
    authSubscribers.add(run);
    run(authCurrent ?? signedOut);
    if (!authFollowing) {
      authFollowing = channel<AuthState>("elyra:auth").subscribe((state) => {
        if (state) authSet(state);
      });
      void authCall("state", null).catch(() => {});
    }
    return () => {
      authSubscribers.delete(run);
      if (authSubscribers.size === 0 && authFollowing) {
        authFollowing();
        authFollowing = undefined;
      }
    };
  },
};

/**
 * Called when the user is signed out without asking — the backend said the
 * token is gone (`"expired"`) — or when they sign out (`"signed-out"`).
 */
export function onSignedOut(handler: (reason: string) => void): () => void {
  return onEvents<AuthState>("elyra:auth", (state) => {
    if (state && !state.signedIn) handler(state.reason ?? "signed-out");
  });
}

/** A server the user is signed in to (RFC 0022). */
export interface Account {
  /** `https://acme.example.com`. */
  server: string;
  /** The user's id there, as kept beside the token. */
  userId: string | null;
  /** The user as that server described them, when known this run. */
  user: unknown | null;
  /** Whether requests go there now. */
  active: boolean;
  /**
   * Its writes waiting to be sent: its outbox, counted whether it's active
   * or not. `0` without `.offline()`; absent from an app before 0.41.
   */
  pending?: number;
  /** Its writes the server refused, waiting for the user. */
  failed?: number;
  /**
   * Its workspaces, each with a token of its own (RFC 0031): empty unless
   * the backend has `.token_per_workspace(..)`; absent before 0.45.
   */
  workspaces?: Workspace[];
}

/** A workspace on a server, with a token of its own (RFC 0031). */
export interface Workspace {
  /** Its id, as the user value says it. */
  id: string;
  /** Who the user is there (the workspace's name with it), kept across restarts. */
  user: unknown | null;
  /** Whether its token is the one in use on the server. */
  active: boolean;
  pending: number;
  failed: number;
}

/** What {@link accounts} holds: the servers, and the active one. */
export interface AccountsState {
  accounts: Account[];
  active: string | null;
  /** The server just left, on the event that says so. */
  signedOutOf: string | null;
  /** Why: `"signed-out"` or `"expired"`. */
  reason: string | null;
  /**
   * The workspace left on `signedOutOf`, when it was one and the server is
   * still signed in to (RFC 0031); absent before 0.45.
   */
  signedOutOfWorkspace?: string | null;
}

const noAccounts: AccountsState = {
  accounts: [],
  active: null,
  signedOutOf: null,
  reason: null,
  signedOutOfWorkspace: null,
};

const accountsStore = followedStore<AccountsState>(
  "elyra:accounts",
  "accounts",
  noAccounts,
  (payload) => accountsStore.set(payload as AccountsState),
);

/**
 * The servers the user is signed in to (RFC 0022), as a Svelte store:
 * `$accounts.accounts`, each with `active`. One at most unless the app's
 * backend has `.multiple_servers()`. Switch with {@link auth.switchTo}.
 */
export const accounts = { subscribe: accountsStore.subscribe };

/**
 * Called when the user is signed out of a server (RFC 0022) — `"expired"` (a
 * `401`) or `"signed-out"` — whether another stays active or not. When it was
 * the last one, {@link onSignedOut} is called too.
 */
export function onSignedOutOf(handler: (server: string, reason: string) => void): () => void {
  return onEvents<AccountsState>("elyra:accounts", (state) => {
    if (state?.signedOutOf && !state.signedOutOfWorkspace) {
      handler(state.signedOutOf, state.reason ?? "signed-out");
    }
  });
}

/**
 * Called when one workspace is left on a server still signed in to (RFC
 * 0031) — `"expired"` (its token got a `401`) or `"signed-out"` — the
 * server's next workspace in use when it was the one in use.
 */
export function onSignedOutOfWorkspace(
  handler: (server: string, workspace: string, reason: string) => void,
): () => void {
  return onEvents<AccountsState>("elyra:accounts", (state) => {
    if (state?.signedOutOf && state.signedOutOfWorkspace) {
      handler(state.signedOutOf, state.signedOutOfWorkspace, state.reason ?? "signed-out");
    }
  });
}

// --- Laravel's broadcasting (RFC 0006) -----------------------------------------

/** An event a followed channel carried, as the backend broadcast it. */
export interface BackendEvent {
  /** The followed channel's name (`customers`, not `private-customers`). */
  channel: string;
  /** Laravel's event name: `CustomerUpdated`, the event's class, or its `broadcastAs`. */
  event: string;
  /** The payload, as the server sent it — data, not trusted input. */
  data: unknown;
}

/**
 * Called for each event on a channel the app follows
 * (`Backend::follow`) — `event` narrows it to one name, `null` takes them all.
 * The live queries that read the channel's resource re-run on their own; this
 * is for the rest (a toast: "Ada updated Acme"). Returns unsubscribe.
 */
export function onBackendEvent(
  channel: string,
  event: string | null,
  handler: (data: unknown, e: BackendEvent) => void,
): () => void {
  return onEvents<BackendEvent>("elyra:backend", (e) => {
    if (e && e.channel === channel && (event === null || e.event === event)) handler(e.data, e);
  });
}

/** The broadcasting connection: changes from others arrive while `connected`. */
export type BroadcastingState = "connecting" | "connected" | "offline";

let broadcastingCurrent: BroadcastingState = "offline";
const broadcastingSubscribers = new Set<(state: BroadcastingState) => void>();
let broadcastingFollowing: (() => void) | undefined;

function broadcastingSet(state: BroadcastingState): void {
  broadcastingCurrent = state;
  for (const run of broadcastingSubscribers) run(state);
}

/**
 * The broadcasting connection's state, as a Svelte store — `$broadcasting` —
 * for a "live" dot, or "changes from others will show when you're back online".
 */
export const broadcasting = {
  subscribe(run: (state: BroadcastingState) => void): () => void {
    broadcastingSubscribers.add(run);
    run(broadcastingCurrent);
    if (!broadcastingFollowing) {
      broadcastingFollowing = channel<{ state: BroadcastingState }>("elyra:broadcasting").subscribe(
        (s) => {
          if (s) broadcastingSet(s.state);
        },
      );
      void ipcFetch(`${ORIGIN}/__auth/broadcasting`, {
        method: "POST",
        headers: { "content-type": "application/msgpack" },
        body: pack(null),
      })
        .then(async (res) => {
          if (res.ok && res.headers.get("x-elyra-status") !== "error") {
            const s = unpack(new Uint8Array(await res.arrayBuffer())) as { state: BroadcastingState };
            broadcastingSet(s.state);
          }
        })
        .catch(() => {});
    }
    return () => {
      broadcastingSubscribers.delete(run);
      if (broadcastingSubscribers.size === 0 && broadcastingFollowing) {
        broadcastingFollowing();
        broadcastingFollowing = undefined;
      }
    };
  },
};

// --- Working offline (RFC 0007) ------------------------------------------------

/**
 * Whether the backend answers, since when it hasn't, and the writes waiting
 * in the outbox (`pending`) or refused by the server (`failed`).
 */
export interface ConnectionState {
  state: "online" | "offline";
  /** When it went offline, in milliseconds since the epoch. */
  since: number | null;
  pending: number;
  failed: number;
  /**
   * Offline because the inspector's switch says so (a debug build). Absent
   * from an older app.
   */
  simulated?: boolean;
}

const online: ConnectionState = { state: "online", since: null, pending: 0, failed: 0, simulated: false };

async function offlineCall<T>(op: string, body: unknown): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__auth/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(body),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw await commandError(`auth.${op}`, res);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

/**
 * A store over a channel, read once through `op` when first subscribed.
 * `alongside` runs while anything is subscribed (its result stops it).
 */
function followedStore<T>(
  name: string,
  op: string,
  initial: T,
  fromEvent: (payload: unknown, read: () => void) => void,
  alongside?: () => () => void,
  /** What a new value keeps of the one before. */
  adopt?: (next: T, previous: T) => T,
) {
  let current = initial;
  const subscribers = new Set<(value: T) => void>();
  let following: (() => void) | undefined;
  const set = (value: T) => {
    current = adopt ? adopt(value, current) : value;
    value = current;
    for (const run of subscribers) run(value);
  };
  const read = () => {
    void offlineCall<T>(op, null)
      .then(set)
      .catch(() => {});
  };
  return {
    set,
    read,
    subscribe(run: (value: T) => void): () => void {
      subscribers.add(run);
      run(current);
      if (!following) {
        const off = channel<unknown>(name).subscribe((payload) => {
          if (payload) fromEvent(payload, read);
        });
        const stop = alongside?.();
        following = () => {
          off();
          stop?.();
        };
        read();
      }
      return () => {
        subscribers.delete(run);
        if (subscribers.size === 0 && following) {
          following();
          following = undefined;
        }
      };
    },
  };
}

const connectionStore = followedStore<ConnectionState>(
  "elyra:connection",
  "connection",
  online,
  (payload) => connectionStore.set(payload as ConnectionState),
);

/**
 * The backend connection, as a Svelte store — `$connection` — for a banner:
 * "Offline since 10:42 — 3 changes waiting". Always `online` for an app that
 * doesn't work offline (`Backend::offline()`).
 */
export const connection = { subscribe: connectionStore.subscribe };

/** A write in the outbox: waiting for the network, or refused by the server. */
export interface OutboxItem {
  id: number;
  method: string;
  /** The path and query, relative to the backend. */
  path: string;
  body: unknown;
  status: "pending" | "failed";
  /** Times the server couldn't take it yet. */
  attempts: number;
  /** Why the server refused it, in its words. */
  error: string | null;
  /** A refused form's errors, per field — as a `ValidationError` has them. */
  errors: Record<string, string[]> | null;
  /** `validation`, `conflict`, `denied`, `not-found` or `refused`. */
  reason: string | null;
  createdAt: number;
}

const outboxStore = followedStore<OutboxItem[]>("elyra:outbox", "outbox", [], (_payload, read) =>
  read(),
);

// --- What the user may do (RFC 0010) --------------------------------------------

/** The signed-in user's abilities, as Laravel listed them. */
export interface AbilitiesState {
  /** Whether the list has been read since the user signed in. */
  loaded: boolean;
  /** `customers.view`, …; a trailing `*` covers a namespace. */
  abilities: string[];
  /**
   * Turned off in the inspector (RFC 0014), in a debug build: `can` says
   * no to these, whatever `abilities` says.
   */
  masked?: string[];
  /**
   * This window's limits (RFC 0016), when it has any: `can` says no to an
   * ability `deny` covers, and, with `only`, to one it doesn't cover.
   */
  window?: WindowAbilities;
}

/** A window's ability limits (RFC 0016), from its `WindowConfig`. */
export interface WindowAbilities {
  /** Only abilities these cover; absent when the window has no such limit. */
  only?: string[];
  /** Abilities these cover are refused in this window. */
  deny: string[];
}

const abilitiesStore = followedStore<AbilitiesState>(
  "elyra:abilities",
  "abilities",
  { loaded: false, abilities: [] },
  (payload) => abilitiesStore.set(payload as AbilitiesState),
  undefined,
  // A change of the user's list goes to every window without the window's
  // own limits: they don't change, so they're kept.
  (next, previous) =>
    next.window === undefined && previous.window !== undefined ? { ...next, window: previous.window } : next,
);

/** Whether this window's limits allow `ability` (RFC 0016). */
function windowAllows(limits: WindowAbilities | undefined, ability: string): boolean {
  if (!limits) return true;
  if (limits.deny.some((denied) => covers(denied, ability))) return false;
  return !limits.only || limits.only.some((pattern) => covers(pattern, ability));
}

/** Whether `granted` (`customers.*`, `*`, `customers.view`) covers `ability`. */
function covers(granted: string, ability: string): boolean {
  return granted.endsWith("*") ? ability.startsWith(granted.slice(0, -1)) : granted === ability;
}

/**
 * The signed-in user's abilities, as a Svelte store — `$abilities` — from
 * Laravel (`Backend::abilities()`), kept current. Without it the app's own
 * grants are all there is, and the list is `["*"]`.
 */
export const abilities = {
  subscribe: abilitiesStore.subscribe,
  /** Read them from Laravel again now. */
  async refresh(): Promise<void> {
    abilitiesStore.set(await offlineCall<AbilitiesState>("abilities-refresh", null));
  },
};

/**
 * Whether the signed-in user may do something, as a Svelte store of a
 * function — `$can("customers.delete")` — kept current. `false` until the
 * list is read and while signed out. The server still decides: this is for
 * hiding what it would refuse.
 */
export const can = {
  subscribe(run: (check: (ability: string) => boolean) => void): () => void {
    return abilitiesStore.subscribe((state) =>
      run(
        (ability: string) =>
          state.abilities.some((granted) => covers(granted, ability)) &&
          !(state.masked ?? []).some((off) => covers(off, ability)) &&
          windowAllows(state.window, ability),
      ),
    );
  },
};

// --- Presence (RFC 0015) --------------------------------------------------------

/** Someone in a presence channel: Laravel's user id, and what its channel rule shows. */
export interface PresenceMember {
  id: string;
  /** What `routes/channels.php` returned for them: a name, an avatar. */
  info: { name?: string; avatar?: string; [key: string]: unknown };
  /** Whether they said they're editing it (Echo's `whisper('editing', …)`). Not a lock. */
  editing: boolean;
}

/** A presence channel, as this window sees it. */
export interface PresenceState {
  channel: string;
  /** Whether the server has said who's there. `false` offline or signed out. */
  joined: boolean;
  /** Everyone there, the signed-in user included. */
  members: PresenceMember[];
  /** The signed-in user's id, to leave them out. */
  me: string | null;
}

const PRESENCE_CHANNEL = "elyra:presence";

/** A quick unmount and mount (a route change) doesn't leave and join again. */
const PRESENCE_LEAVE_AFTER = 300;

interface PresenceEntry {
  state: PresenceState;
  subscribers: Set<(state: PresenceState) => void>;
  leaving?: ReturnType<typeof setTimeout>;
  stop?: () => void;
  /** The stores saying this window is editing it. */
  editors: Set<object>;
  /** What the shell was last told. */
  editing: boolean;
  /** The join, then each `editing` in turn: in order, and never before the join. */
  queue: Promise<unknown>;
}

const presences = new Map<string, PresenceEntry>();

async function presenceCall<T>(op: string, body: unknown, keepalive = false): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__presence/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(body),
    keepalive,
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw await commandError(`presence.${op}`, res);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

function setPresence(entry: PresenceEntry, state: PresenceState): void {
  entry.state = state;
  for (const run of entry.subscribers) run(state);
}

/** Tell the shell whether this window is editing `name`, when that changed. */
function syncEditing(name: string, e: PresenceEntry): void {
  const editing = e.editors.size > 0;
  if (editing === e.editing) return;
  e.editing = editing;
  e.queue = e.queue.then(() => presenceCall("editing", { channel: name, editing })).catch(() => {});
}

/**
 * Who else is in Laravel presence channel `name` (`customers.42`), as a
 * Svelte store: `$here.members`, `$here.me`, `$here.joined`, and each
 * member's `editing`. The first subscriber joins it, the last one leaves;
 * the app joins it once for all its windows. The channel must be one
 * `Backend::presence(..)` lists, and Laravel's channel rule decides who may
 * join. In an app without it, the store stays `joined: false` with nobody
 * in it.
 *
 * `editing(true)` tells the others in the channel this user is editing
 * what it's about (as Echo's `whisper('editing', { editing: true })`),
 * while the store is subscribed; `editing(false)`, or the store's last
 * unsubscribe, says they stopped. It's what the user says, not a lock.
 */
export function presence(name: string): {
  subscribe: (run: (state: PresenceState) => void) => () => void;
  editing: (editing: boolean) => void;
  /** Ask to follow member `id` here (RFC 0042): true once they allow it. */
  follow: (id: string) => Promise<boolean>;
} {
  startFollowing();
  let subscriptions = 0;
  const store = {
    subscribe(run: (state: PresenceState) => void): () => void {
      let entry = presences.get(name);
      if (!entry) {
        entry = {
          state: { channel: name, joined: false, members: [], me: null },
          subscribers: new Set(),
          editors: new Set(),
          editing: false,
          queue: Promise.resolve(),
        };
        presences.set(name, entry);
      }
      const e = entry;
      subscriptions++;
      e.subscribers.add(run);
      run(e.state);
      if (e.leaving) {
        clearTimeout(e.leaving);
        e.leaving = undefined;
      } else if (!e.stop) {
        // The channel replays its last event at once, which may be another
        // channel's, or this one's from before: only what comes after counts.
        let live = false;
        e.stop = channel<PresenceState>(PRESENCE_CHANNEL).subscribe((state) => {
          if (live && state && state.channel === name) setPresence(e, state);
        });
        live = true;
        e.queue = presenceCall<PresenceState>("join", { channel: name }).then(
          // An event may have come first: don't go back to "not joined".
          (state) => {
            if (presences.get(name) === e && (state.joined || !e.state.joined)) setPresence(e, state);
          },
          () => {},
        );
      }
      let subscribed = true;
      return () => {
        if (!subscribed) return;
        subscribed = false;
        subscriptions--;
        // This store's last subscriber: it isn't editing any more.
        if (subscriptions === 0) setMine(false);
        e.subscribers.delete(run);
        if (e.subscribers.size > 0 || e.leaving) return;
        // A new subscriber meanwhile clears this.
        e.leaving = setTimeout(() => {
          e.leaving = undefined;
          e.stop?.();
          e.stop = undefined;
          presences.delete(name);
          void presenceCall("leave", { channel: name }).catch(() => {});
        }, PRESENCE_LEAVE_AFTER);
      };
    },
    editing(editing: boolean): void {
      // Only while subscribed: the channel is joined for it.
      if (subscriptions > 0) setMine(editing);
    },
    follow(id: string): Promise<boolean> {
      return askToFollow(name, id);
    },
  };
  function setMine(editing: boolean): void {
    const e = presences.get(name);
    if (!e) return;
    if (editing) e.editors.add(store);
    else e.editors.delete(store);
    syncEditing(name, e);
  }
  return store;
}

// The window goes: leave what it joined now, rather than when the app
// notices it stopped polling.
if (typeof window !== "undefined") {
  window.addEventListener("pagehide", () => {
    for (const name of presences.keys()) {
      void presenceCall("leave", { channel: name }, true).catch(() => {});
    }
  });
}

// --- Following a colleague (RFC 0042) -------------------------------------------

/** Whom this window follows, on which channel; `away` while they're somewhere the app doesn't share. */
export interface Following {
  channel: string;
  leader: string;
  allowed: boolean;
  away?: boolean;
}

/** Someone following this user, and on which channel. */
export interface Follower {
  channel: string;
  id: string;
}

type FollowEvent =
  | { kind: "asked"; channel: string; from: string; info: Record<string, unknown> | null }
  | { kind: "following"; channel: string; leader: string }
  | { kind: "refused"; channel: string; leader: string }
  | { kind: "stopped"; channel: string; leader: string }
  | { kind: "route"; route: string | null }
  | { kind: "followers"; followers: Follower[] };

const FOLLOW_CHANNEL = "elyra:follow";

function valueStore<T>(initial: T) {
  let value = initial;
  const runs = new Set<(v: T) => void>();
  return {
    get: () => value,
    set(next: T) {
      value = next;
      for (const run of runs) run(value);
    },
    subscribe(run: (v: T) => void): () => void {
      startFollowing();
      runs.add(run);
      run(value);
      return () => runs.delete(run);
    },
  };
}

const followingNow = valueStore<Following | null>(null);
const followersNow = valueStore<Follower[]>([]);
let shareRoute: (route: string) => boolean = () => true;
let routeFromLeader: string | null = null;
let followStarted = false;
let lastSaid: string | null | undefined;
const asking = new Map<string, (allowed: boolean) => void>();

function hasFocus(): boolean {
  return typeof document !== "undefined" && typeof document.hasFocus === "function" && document.hasFocus();
}

/** This user's route, when this window has the focus: what followers go to. */
function sayRoute(): void {
  if (!hasFocus()) return;
  const text = routeText();
  const said = text !== null && shareRoute(text) ? text : null;
  if (said === lastSaid) return;
  lastSaid = said;
  void presenceCall("route", { route: said }).catch(() => {});
}

function startFollowing(): void {
  const scope = globalThis as { addEventListener?: (type: string, run: () => void) => void };
  if (followStarted || typeof scope.addEventListener !== "function") return;
  followStarted = true;
  void presenceCall<{ following: Following | null; followers: Follower[] }>("follow-state", {})
    .then((state) => {
      followingNow.set(state.following);
      followersNow.set(state.followers);
    })
    .catch(() => {});
  let live = false;
  channel<FollowEvent>(FOLLOW_CHANNEL).subscribe((e) => {
    if (live && e) onFollowEvent(e);
  });
  live = true;
  route.subscribe(() => {
    const now = followingNow.get();
    // Going somewhere yourself ends following; the leader's routes don't.
    if (now?.allowed && routeText() !== routeFromLeader) {
      void following.stop();
    }
    sayRoute();
  });
  scope.addEventListener("focus", () => sayRoute());
}

function onFollowEvent(e: FollowEvent): void {
  switch (e.kind) {
    case "asked": {
      if (!hasFocus()) return;
      const name = typeof e.info?.name === "string" ? e.info.name : e.from;
      void confirm(say("follow", "asked", { name }), {
        title: say("follow", "title"),
        confirmLabel: say("follow", "allow"),
        cancelLabel: say("follow", "deny"),
      }).then((allow) =>
        presenceCall("follow-answer", { channel: e.channel, user: e.from, allow }).catch(() => {}),
      );
      return;
    }
    case "following":
      followingNow.set({ channel: e.channel, leader: e.leader, allowed: true });
      asking.get(e.leader)?.(true);
      asking.delete(e.leader);
      return;
    case "refused":
    case "stopped":
      followingNow.set(null);
      routeFromLeader = null;
      asking.get(e.leader)?.(false);
      asking.delete(e.leader);
      return;
    case "route": {
      const now = followingNow.get();
      if (!now?.allowed) return;
      if (e.route === null) {
        followingNow.set({ ...now, away: true });
        return;
      }
      followingNow.set({ ...now, away: false });
      routeFromLeader = e.route;
      navigate(e.route);
      return;
    }
    case "followers":
      followersNow.set(e.followers);
      return;
  }
}

function askToFollow(channel: string, id: string): Promise<boolean> {
  return new Promise<boolean>((resolve) => {
    asking.get(id)?.(false);
    asking.set(id, resolve);
    presenceCall<{ following: Following | null }>("follow", { channel, user: id })
      .then((state) => followingNow.set(state.following))
      .catch(() => {
        asking.delete(id);
        resolve(false);
      });
  });
}

/**
 * Whom this window follows (RFC 0042), as a Svelte store — `$following`, or
 * null. `presence(channel).follow(id)` asks; the leader's routes move this
 * window until `following.stop()`, the leader stopping, or this window going
 * somewhere itself.
 */
export const following = {
  subscribe: followingNow.subscribe,
  /** Stop following, as the bar's Stop does. */
  async stop(): Promise<void> {
    routeFromLeader = null;
    followingNow.set(null);
    await presenceCall("unfollow", {}).catch(() => {});
  },
  /** Stop everyone following this user. */
  async stopFollowers(): Promise<void> {
    await presenceCall("stop-followers", {}).catch(() => {});
  },
  /** Which of this app's routes may be followed; all by default. */
  share(allow: (route: string) => boolean): void {
    shareRoute = allow;
    lastSaid = undefined;
    sayRoute();
  },
};

/** Who follows this user now (RFC 0042), as a Svelte store — `$followers`. */
export const followers = { subscribe: followersNow.subscribe };

// --- Private channels a window listens to (RFC 0023) ----------------------------

/** A private channel this window listens to, as the `listening(..)` store holds it. */
export interface ListeningState {
  /** The app's name for it (`task.01JD…`), not the wire's `private-…`. */
  channel: string;
  /**
   * Whether the server took the subscription, so its events reach this
   * window. `false` while signed out, offline, before the server answers,
   * or when Laravel's channel rule said no.
   */
  joined: boolean;
  /** The last event heard on it while listened to; `null` before the first. */
  last: BackendEvent | null;
}

const LISTENING_CHANNEL = "elyra:listening";

/** A quick unmount and mount (a route change) doesn't unsubscribe and subscribe again. */
const LISTEN_LEAVE_AFTER = 300;

interface ListenEntry {
  state: ListeningState;
  /** Handlers and store subscribers: the channel is listened to while there's any. */
  holders: number;
  handlers: Set<(e: BackendEvent) => void>;
  subscribers: Set<(state: ListeningState) => void>;
  leaving?: ReturnType<typeof setTimeout>;
  stop?: () => void;
}

const listens = new Map<string, ListenEntry>();

async function listenCall<T>(op: string, body: unknown, keepalive = false): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__listen/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(body),
    keepalive,
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw await commandError(`listen.${op}`, res);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

function setListening(e: ListenEntry, state: ListeningState): void {
  e.state = state;
  for (const run of [...e.subscribers]) run(state);
}

/** One more holder of `name`: the first listens (or keeps a leaving one). */
function holdListen(name: string): ListenEntry {
  let entry = listens.get(name);
  if (!entry) {
    entry = {
      state: { channel: name, joined: false, last: null },
      holders: 0,
      handlers: new Set(),
      subscribers: new Set(),
    };
    listens.set(name, entry);
  }
  const e = entry;
  e.holders++;
  if (e.leaving) {
    clearTimeout(e.leaving);
    e.leaving = undefined;
  } else if (!e.stop) {
    // Each channel replays its last event at once, which may be another
    // channel's, or this one's from before: only what comes after counts.
    let live = false;
    const offEvents = channel<BackendEvent>("elyra:backend").subscribe((event) => {
      if (!live || !event || event.channel !== name) return;
      // An event came: the server took it.
      setListening(e, { channel: name, joined: true, last: event });
      for (const handler of [...e.handlers]) {
        try {
          handler(event);
        } catch (err) {
          console.error(err);
        }
      }
    });
    const offState = channel<{ channel: string; joined: boolean }>(LISTENING_CHANNEL).subscribe((s) => {
      if (live && s && s.channel === name) setListening(e, { ...e.state, joined: s.joined });
    });
    live = true;
    e.stop = () => {
      offEvents();
      offState();
    };
    void listenCall<{ channel: string; joined: boolean }>("join", { channel: name }).then(
      // An event may have come first: don't go back to "not joined".
      (s) => {
        if (listens.get(name) === e && (s.joined || !e.state.joined)) {
          setListening(e, { ...e.state, joined: s.joined });
        }
      },
      // Not a channel `Backend::listen(..)` lists, or no `listen` at all.
      (err) => console.error(err),
    );
  }
  return e;
}

/** One holder of `name` fewer: the last one stops listening, a moment later. */
function releaseListen(name: string, e: ListenEntry): void {
  e.holders--;
  if (e.holders > 0 || e.leaving) return;
  // A new holder meanwhile clears this.
  e.leaving = setTimeout(() => {
    e.leaving = undefined;
    e.stop?.();
    e.stop = undefined;
    listens.delete(name);
    void listenCall("leave", { channel: name }).catch(() => {});
  }, LISTEN_LEAVE_AFTER);
}

/**
 * Listen to Laravel private channel `name` (`task.01JD…`; `private-task.01JD…`
 * on the wire) while this window shows what it's about, and hear its
 * events: `handler(data, event)`, as `onBackendEvent` calls it. With
 * `event`, only that one (`"RunOutput"`); `null` takes them all.
 *
 * The app subscribes to the channel once, however many windows and
 * components listen, and unsubscribes a moment after the last stops (or its
 * window closes). The channel must be one `Backend::listen(..)` lists, and
 * Laravel's channel rule (`routes/channels.php`) decides who may listen.
 * Nothing is heard while signed out or offline; it's joined again when the
 * connection is back, and events sent meanwhile are lost, so read what you
 * show again when `listening(name)` says `joined` once more.
 *
 * Returns unsubscribe.
 *
 * ```ts
 * const stop = listen(`task.${run.id}`, (data, e) => {
 *   if (e.event === "RunOutput") append(data);
 * });
 * ```
 */
export function listen(name: string, handler: (data: unknown, e: BackendEvent) => void): () => void;
export function listen(
  name: string,
  event: string | null,
  handler: (data: unknown, e: BackendEvent) => void,
): () => void;
export function listen(
  name: string,
  eventOrHandler: string | null | ((data: unknown, e: BackendEvent) => void),
  maybeHandler?: (data: unknown, e: BackendEvent) => void,
): () => void {
  const [only, handler] =
    typeof eventOrHandler === "function" ? [null, eventOrHandler] : [eventOrHandler, maybeHandler!];
  const e = holdListen(name);
  const run = (event: BackendEvent) => {
    if (only === null || event.event === only) handler(event.data, event);
  };
  e.handlers.add(run);
  let listening = true;
  return () => {
    if (!listening) return;
    listening = false;
    e.handlers.delete(run);
    releaseListen(name, e);
  };
}

/**
 * Laravel private channel `name`, listened to while the store is
 * subscribed, as a Svelte store: `$run.joined` (whether its events reach
 * this window now) and `$run.last` (the last event heard). It shares the
 * subscription with {@link listen}: `listening(name)` in the template and
 * `listen(name, ..)` for each event cost one subscription.
 *
 * ```svelte
 * <script>
 *   const run = listening(`task.${id}`);
 * </script>
 * {#if !$run.joined}<small>Not live: refreshing every few seconds</small>{/if}
 * ```
 */
export function listening(name: string): {
  subscribe: (run: (state: ListeningState) => void) => () => void;
} {
  return {
    subscribe(run: (state: ListeningState) => void): () => void {
      const e = holdListen(name);
      e.subscribers.add(run);
      run(e.state);
      let subscribed = true;
      return () => {
        if (!subscribed) return;
        subscribed = false;
        e.subscribers.delete(run);
        releaseListen(name, e);
      };
    },
  };
}

// The window goes: stop listening now, rather than when the app notices it
// stopped polling.
if (typeof window !== "undefined") {
  window.addEventListener("pagehide", () => {
    for (const name of listens.keys()) {
      void listenCall("leave", { channel: name }, true).catch(() => {});
    }
  });
}

// --- Files (RFC 0009) -----------------------------------------------------------

/** An upload to the backend or a download from it, while it runs and for a minute after. */
export interface Transfer {
  id: string;
  direction: "upload" | "download";
  /** Its label, or the file's name. */
  name: string;
  /** Bytes sent or received so far. */
  sent: number;
  total: number | null;
  /** `queued` waits in the outbox for the network. */
  state: "queued" | "running" | "done" | "failed" | "cancelled";
  /** Why it failed. */
  error: string | null;
}

const transfersStore = followedStore<Transfer[]>("elyra:transfers", "transfers", [], (payload) =>
  transfersStore.set(payload as Transfer[]),
);

/**
 * Uploads and downloads with the backend, as a Svelte store — `$transfers` —
 * oldest first: what's running or queued, and what finished in the last
 * minute. A command that attaches a file or downloads one shows here by
 * itself.
 */
export const transfers = {
  subscribe: transfersStore.subscribe,
  /**
   * Stop one: the command that started it fails with kind `cancelled`, and
   * a queued upload leaves the outbox.
   */
  async cancel(id: string): Promise<void> {
    transfersStore.set(await offlineCall<Transfer[]>("transfer-cancel", { id }));
  },
};

// --- Edit it in its own app (RFC 0038) -------------------------------------------

/** A file on a record, open in the user's own app for it and sent back on each save. */
export interface Editing {
  id: string;
  /** The file's name, as its app shows it. */
  name: string;
  /**
   * `open`: nothing to send. `saving`: a save is being sent. `saved`: the
   * last save reached the server. `waiting`: a save waits for the server or
   * a sign-in. `conflict`: it changed on the server too; keep mine or take
   * theirs. `denied`: the server said no. `failed`: the server refused it.
   */
  state: "open" | "saving" | "saved" | "waiting" | "conflict" | "denied" | "failed";
  /** When the last save reached the server, in milliseconds since 1970. */
  savedAt: number | null;
  /** Why it waits, was refused, or is a conflict. */
  error: string | null;
}

const editingStore = followedStore<Editing[]>("elyra:editing", "editing", [], (payload) =>
  editingStore.set(payload as Editing[]),
);

async function editingDo(op: string, id: string): Promise<void> {
  editingStore.set(await offlineCall<Editing[]>(op, { id }));
}

/**
 * The files being edited in their own apps, as a Svelte store — `$editing`
 * — oldest first. A command that calls `Backend::edit(..).open()` adds one;
 * each save in its app is sent back, and shows here.
 */
export const editing = {
  subscribe: editingStore.subscribe,
  /** Open it in its app again. */
  show(id: string): Promise<void> {
    return editingDo("editing-show", id);
  },
  /** Show its folder, in Finder or Explorer. */
  reveal(id: string): Promise<void> {
    return editingDo("editing-reveal", id);
  },
  /**
   * Stop editing it: its copy is removed. Refused with kind
   * `pending_changes` while a save of it hasn't reached the server, unless
   * `discard` is set.
   */
  finish(id: string, options: { discard?: boolean } = {}): Promise<void> {
    return editingDo(options.discard ? "editing-discard" : "editing-finish", id);
  },
  /** A conflict, resolved as keep mine: the save replaces the server's version. */
  keepMine(id: string): Promise<void> {
    return editingDo("editing-keep-mine", id);
  },
  /**
   * A conflict, resolved as take theirs: the server's version is put beside
   * the user's file, never over it, and opened.
   */
  takeTheirs(id: string): Promise<void> {
    return editingDo("editing-take-theirs", id);
  },
};

// --- Shown at once (RFC 0039) ----------------------------------------------------

/**
 * The records with a write not yet confirmed by the server, per resource
 * path (`customers`, `customers/42/notes`): shown already, on their way or
 * waiting in the outbox.
 */
export type Pending = Record<string, Array<string | number>>;

const pendingStore = followedStore<Pending>("elyra:pending", "pending", {}, (payload) =>
  pendingStore.set(payload as Pending),
);

/**
 * Which records have a change not yet sent, as a Svelte store — `$pending`
 * — for a write made with `.optimistic()`: `$pending.customers` lists the
 * customers' keys. `<Table pending={$pending.customers}>` marks those rows.
 */
export const pending = {
  subscribe: pendingStore.subscribe,
};

async function outboxDo(op: string, id: number, body?: unknown): Promise<void> {
  const items = await offlineCall<OutboxItem[]>(op, { id, body: body ?? null });
  outboxStore.set(items);
}

/**
 * The writes waiting for the network and those the server refused, as a
 * Svelte store — `$outbox` — oldest first. A write saved offline answers with
 * kind `queued`; it shows here until it's sent.
 */
export const outbox = {
  subscribe: outboxStore.subscribe,
  /** Send a refused write again — with a fixed `body`, from its form. */
  retry(id: number, body?: unknown): Promise<void> {
    return outboxDo("outbox-retry", id, body);
  },
  /** Drop a write: it's never sent. */
  discard(id: number): Promise<void> {
    return outboxDo("outbox-discard", id);
  },
  /** A conflict: send it again, overwriting what changed meanwhile. */
  keepMine(id: number): Promise<void> {
    return outboxDo("outbox-keep-mine", id);
  },
  /** A conflict: drop it, and show the server's version. */
  takeTheirs(id: number): Promise<void> {
    return outboxDo("outbox-take-theirs", id);
  },
};

// --- Laravel's notifications (RFC 0008) ---------------------------------------

/** A notification, as Laravel keeps it (`$user->notify(..)`). */
export interface BackendNotification {
  /** Laravel's UUID for it. */
  id: string;
  /** Its `type`: the notification's class, or its `broadcastType()`. */
  kind: string;
  /** What `toArray` returned — the server's data, not trusted input. */
  data: Record<string, unknown>;
  readAt: string | null;
  createdAt: string | null;
}

/** How a notification is shown: `title`, `body` and `url` from its data. */
export interface PresentedNotification {
  title: string;
  body: string | null;
  /** An in-app path (`/invoices/7`) is opened by a click; anything else isn't. */
  url: string | null;
}

/** A notification as it arrived. */
export interface NotificationEvent {
  notification: BackendNotification;
  presented: PresentedNotification;
  /**
   * `native` when the OS showed it (no window was in front), `toast` when
   * the app should — this window, or another of the app's, has focus.
   */
  shown: "native" | "toast";
}

/** The list, newest first, and the unread count — the server's. */
export interface NotificationsState {
  unread: number;
  items: BackendNotification[];
  hasMore: boolean;
}

/** A path in the app, never a full or protocol-relative URL. */
function inAppPath(url: unknown): url is string {
  return typeof url === "string" && url.startsWith("/") && !url.startsWith("//");
}

const notificationsStore = followedStore<NotificationsState>(
  "elyra:notifications",
  "notifications",
  { unread: 0, items: [], hasMore: false },
  (payload) => notificationsStore.set(payload as NotificationsState),
  // A click on a notification opens its path in the app.
  () =>
    onEvents<string>("elyra:navigate", (path) => {
      if (inAppPath(path)) navigate(path);
    }),
);

async function notificationsDo(op: string, body: unknown = null): Promise<void> {
  notificationsStore.set(await offlineCall<NotificationsState>(op, body));
}

/**
 * The signed-in user's notifications, as a Svelte store — `$notifications` —
 * for a bell: `$notifications.unread`, `$notifications.items`. Read from the
 * server when first subscribed, then kept up to date as they arrive and are
 * read, here or on the web. While it's subscribed, a click on a notification
 * in the OS opens its path in the app.
 */
export const notifications = {
  subscribe: notificationsStore.subscribe,
  /** Read the first page again. */
  refresh(): Promise<void> {
    return notificationsDo("notifications-refresh");
  },
  /** The next page, after those read so far (`$notifications.hasMore`). */
  more(): Promise<void> {
    return notificationsDo("notifications-more");
  },
  /** Mark one read — here at once, and on the server (later, if offline). */
  markRead(id: string): Promise<void> {
    return notificationsDo("notifications-read", { id });
  },
  /** Mark every one read. */
  markAllRead(): Promise<void> {
    return notificationsDo("notifications-read-all");
  },
};

/**
 * Called for each notification as it arrives. When `e.shown` is `toast`, the
 * app is in front and nothing was shown in the OS: show it yourself —
 * `toast(e.presented.title)`. Returns unsubscribe.
 */
export function onNotification(handler: (e: NotificationEvent) => void): () => void {
  return onEvents<NotificationEvent>("elyra:notification", (e) => {
    if (e) handler(e);
  });
}

/**
 * The kinds of notice that change a user's inbox (RFC 0099): asked to
 * approve, assigned, a reminder due, work escalated to them (RFC 0109).
 */
function changesInbox(n: BackendNotification): boolean {
  const data = n.data ?? {};
  return data.action === "approval" || data.action === "assigned" || data.action === "escalated" || "reminder" in data;
}

/** A count the app's navigation shows: a store, read again on `refresh()`. */
export interface CountStore {
  subscribe(run: (count: number) => void): () => void;
  /** Read it again: after the page acts on one of its items. */
  refresh(): Promise<void>;
}

/**
 * The user's open work as one number (RFC 0099), for `<NavItem count>`:
 * `read()` (the app's `inbox_counts` command, `{ waiting, assigned,
 * reminders }`) when first subscribed, and again when a notice that changes
 * it arrives (asked to approve, assigned, a reminder due, escalated) or on
 * `refresh()`. Not polled: work that ends elsewhere is seen at the next
 * notice or the next read. A failed read keeps the last count.
 */
export function inboxCount(read: () => Promise<Record<string, number> | null | undefined>): CountStore {
  let count = 0;
  const listeners = new Set<(count: number) => void>();
  let stop: (() => void) | null = null;
  // Each read numbered, so an earlier answer arriving late doesn't win.
  let asked = 0;
  const refresh = async () => {
    const mine = ++asked;
    try {
      const counts = (await read()) ?? {};
      if (mine !== asked) return;
      count = Object.values(counts).reduce((sum, n) => sum + (Number(n) || 0), 0);
      for (const listener of listeners) listener(count);
    } catch {
      // Offline, or signed out: the last count stands.
    }
  };
  return {
    subscribe(run) {
      listeners.add(run);
      run(count);
      if (listeners.size === 1) {
        void refresh();
        stop = onNotification((e) => {
          if (changesInbox(e.notification)) void refresh();
        });
      }
      return () => {
        listeners.delete(run);
        if (listeners.size === 0) {
          stop?.();
          stop = null;
        }
      };
    },
    refresh,
  };
}

/**
 * Called when the user clicks a notification in the OS. An in-app `url` is
 * opened already (while `notifications` is subscribed); a full URL is the
 * app's to open, or not. Returns unsubscribe.
 */
export function onNotificationClicked(
  handler: (e: { notification: BackendNotification; presented: PresentedNotification }) => void,
): () => void {
  return onEvents<{ notification: BackendNotification; presented: PresentedNotification }>(
    "elyra:notification-clicked",
    (e) => {
      if (e) handler(e);
    },
  );
}

// --- Single-instance + deep-linking -----------------------------------------

async function deeplinkInitial(): Promise<string | null> {
  const res = await ipcFetch(`${ORIGIN}/__deeplink/initial`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(null),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw new Error(`elyra deeplink failed: ${await res.text()}`);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as string | null;
}

/** Deep-link (custom URL scheme) access. */
export const deepLink = {
  /** The `<scheme>://…` URL the app was launched with, if any. */
  initial(): Promise<string | null> {
    return deeplinkInitial();
  },
};

/** Subscribe to deep-link URLs delivered while running. Returns unsubscribe. */
export function onDeepLink(handler: (url: string) => void): () => void {
  return onEvents<string>("elyra:deep-link", (u) => {
    if (u) handler(u);
  });
}

// --- Documents the OS opens (RFC 0052) ---------------------------------------

async function documentsInitial(): Promise<ChosenFile[]> {
  const res = await ipcFetch(`${ORIGIN}/__documents/initial`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(null),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw new Error(`elyra documents failed: ${await res.text()}`);
  }
  return (unpack(new Uint8Array(await res.arrayBuffer())) as ChosenFile[] | null) ?? [];
}

/**
 * The documents the OS opens with the app (RFC 0052): double-clicked in
 * Finder or Explorer, dropped on its icon, chosen in "Open With", or named
 * on its command line, for the types `App::opens([..])` takes. Each is a
 * {@link ChosenFile} of kind `document`: pass it to a command, which may
 * read it and save it back.
 *
 * Subscribe with `onOpen` first, then take the launch's files with
 * `initial()`, so none falls between the two:
 *
 * ```ts
 * documents.onOpen((files) => files.forEach(openTab));
 * for (const file of await documents.initial()) openTab(file);
 * ```
 */
export const documents = {
  /**
   * The files the app was launched with, handed out once: a second call,
   * or another window's, gets `[]`. Files opened after the first call
   * arrive on {@link documents.onOpen}.
   */
  initial(): Promise<ChosenFile[]> {
    return documentsInitial();
  },
  /** Each batch of files opened while the app runs. Returns unsubscribe. */
  onOpen(handler: (files: ChosenFile[]) => void): () => void {
    return onEvents<ChosenFile[]>("elyra:open-documents", (files) => {
      if (files && files.length > 0) handler(files);
    });
  },
};

/**
 * Subscribe to second-launch payloads (single-instance mode). Returns
 * unsubscribe. The primary window is focused automatically.
 */
export function onSecondInstance(handler: (payload: string) => void): () => void {
  return onEvents<string>("elyra:second-instance", (p) => {
    if (p) handler(p);
  });
}

// --- Cache facade (needs the app's CacheProvider) ---------------------------

async function cacheCall<T>(op: string, arg?: unknown): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__cache/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(arg ?? null),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw new Error(`elyra cache "${op}" failed: ${await res.text()}`);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

/**
 * An in-process key-value cache with TTLs — the same surface as Laravel's
 * `Cache::` (and Askr's shared cache), shared with the Rust `Cache`.
 */
export const cache = {
  get<T = unknown>(key: string): Promise<T | null> {
    return cacheCall<T | null>("get", key);
  },
  /** Store `value`, optionally expiring after `ttlSeconds`. */
  put(key: string, value: unknown, ttlSeconds?: number): Promise<void> {
    return cacheCall<void>("put", { key, value, ttl: ttlSeconds ?? null });
  },
  /** Store only if absent (atomic). Returns whether it was stored. */
  add(key: string, value: unknown, ttlSeconds?: number): Promise<boolean> {
    return cacheCall<boolean>("add", { key, value, ttl: ttlSeconds ?? null });
  },
  has(key: string): Promise<boolean> {
    return cacheCall<boolean>("has", key);
  },
  forget(key: string): Promise<boolean> {
    return cacheCall<boolean>("forget", key);
  },
  increment(key: string, by = 1): Promise<number> {
    return cacheCall<number>("increment", { key, by });
  },
  decrement(key: string, by = 1): Promise<number> {
    return cacheCall<number>("decrement", { key, by });
  },
  flush(): Promise<void> {
    return cacheCall<void>("flush");
  },
};

// --- Storage facade (needs the app's StorageProvider) -----------------------

async function storageCall<T>(op: string, arg?: unknown): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__storage/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(arg ?? null),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw new Error(`elyra storage "${op}" failed: ${await res.text()}`);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

/**
 * A local filesystem disk — the same surface as Laravel's `Storage::`, jailed to
 * the app's disk root. Text content; use the Rust `Storage` for binary.
 */
export const storage = {
  put(path: string, contents: string): Promise<void> {
    return storageCall<void>("put", { path, contents });
  },
  get(path: string): Promise<string> {
    return storageCall<string>("get", path);
  },
  exists(path: string): Promise<boolean> {
    return storageCall<boolean>("exists", path);
  },
  delete(path: string): Promise<void> {
    return storageCall<void>("delete", path);
  },
  size(path: string): Promise<number> {
    return storageCall<number>("size", path);
  },
  /** A `file://` URL for the path (to open in the OS). */
  url(path: string): Promise<string> {
    return storageCall<string>("url", path);
  },
  /** File names directly inside `dir` (non-recursive). */
  files(dir = ""): Promise<string[]> {
    return storageCall<string[]>("files", dir);
  },
};

// --- Queue facade (needs the app's QueueProvider; handlers are Rust-side) ----

/** Enqueue a background job. Handlers run in Rust; status arrives on `onQueue`. */
export const queue = {
  push(job: string, payload: unknown = null): Promise<void> {
    return (async () => {
      const res = await ipcFetch(`${ORIGIN}/__queue/push`, {
        method: "POST",
        headers: { "content-type": "application/msgpack" },
        body: pack({ job, payload }),
      });
      if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
        throw new Error(`elyra queue push failed: ${await res.text()}`);
      }
    })();
  },
};

/** A queue status event (on the `elyra:queue` channel). */
export interface QueueEvent {
  job: string;
  status: "processing" | "processed" | "failed" | "unhandled";
  error?: string;
}

/** Subscribe to queue status updates. Returns an unsubscribe function. */
export function onQueue(handler: (event: QueueEvent) => void): () => void {
  return onEvents<QueueEvent>("elyra:queue", (e) => {
    if (e) handler(e);
  });
}

// --- i18n --------------------------------------------------------------------
//
// The same catalogs as the Rust `Translator` (`I18nProvider`), served at
// `/__i18n` already resolved for the current locale (fallback underneath).
// `$t` / `$tc` are Svelte-readable stores whose value is a translate function,
// so markup re-renders when the locale changes — from `setLocale` here, or from
// Rust (`Translator::set_locale`), which announces it on `elyra:locale`.

/** Placeholder values for `:name`-style parameters. */
export type TranslationParams = Record<string, string | number>;

interface I18nPayload {
  locale: string;
  fallback: string;
  messages: Record<string, string>;
}

let catalog: I18nPayload | null = null;
let loading: Promise<void> | null = null;
const i18nListeners = new Set<() => void>();
let stopLocaleChannel: (() => void) | null = null;

function notifyI18n() {
  for (const listener of i18nListeners) listener();
}

async function fetchCatalog(path: string, body?: ReturnType<typeof encode>): Promise<void> {
  const res = await ipcFetch(`${ORIGIN}${path}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack", accept: "application/msgpack" },
    body,
  });
  if (!res.ok || res.headers.get("x-elyra-status") === "error") {
    throw new Error(`i18n: ${await res.text()}`);
  }
  catalog = unpack(new Uint8Array(await res.arrayBuffer())) as I18nPayload;
  notifyI18n();
}

/**
 * Load the catalog now (the stores do this on first use). Resolves once the
 * messages are available; `translate` returns keys until then.
 */
export function loadTranslations(): Promise<void> {
  if (!loading) {
    loading = fetchCatalog("/__i18n").catch((err) => {
      loading = null; // let a later call retry
      throw err;
    });
  }
  return loading;
}

/** Switch the app's locale (remembered across launches) and reload the catalog. */
export async function setLocale(locale: string): Promise<void> {
  await fetchCatalog("/__i18n/locale", pack(locale));
  loading = Promise.resolve();
}

/** Fill `:name`, `:Name` and `:NAME`; longer names first. */
function fill(message: string, params: TranslationParams = {}): string {
  let out = message;
  const names = Object.keys(params).sort((a, b) => b.length - a.length);
  for (const name of names) {
    const value = String(params[name]);
    const cap = (s: string) => (s ? s[0]!.toUpperCase() + s.slice(1) : s);
    out = out
      .split(`:${name.toUpperCase()}`).join(value.toUpperCase())
      .split(`:${cap(name)}`).join(cap(value))
      .split(`:${name}`).join(value);
  }
  return out;
}

/**
 * The message for `key` in the current locale, or the key itself — the
 * non-store form of `$t`, for code outside components.
 */
export function translate(key: string, params?: TranslationParams): string {
  if (!catalog) void loadTranslations().catch(() => {});
  const message = catalog?.messages[key];
  return message === undefined ? key : fill(message, params);
}

/** The plural form of `key` for `count` (also filled in as `:count`). */
export function choice(key: string, count: number, params: TranslationParams = {}): string {
  if (!catalog) void loadTranslations().catch(() => {});
  const message = catalog?.messages[key];
  if (message === undefined) return key;
  return fill(selectPlural(message, count, catalog?.locale ?? "en"), { count, ...params });
}

/** `{0} none` -> ["0", " none"]; `[2,*] many` -> ["2,*", " many"]. */
function condition(segment: string): [string, string] | null {
  const s = segment.trimStart();
  const close = s[0] === "{" ? "}" : s[0] === "[" ? "]" : null;
  if (!close) return null;
  const end = s.indexOf(close);
  return end < 0 ? null : [s.slice(1, end), s.slice(end + 1)];
}

function matchesCondition(cond: string, count: number): boolean {
  const bound = (s: string) => (s.trim() === "*" ? null : Number(s));
  if (cond.includes(",")) {
    const [from, to] = cond.split(",").map(bound);
    if (Number.isNaN(from) || Number.isNaN(to)) return false;
    return (from === null || count >= from!) && (to === null || count <= to!);
  }
  return Number(cond) === count;
}

/** @internal Exported for tests: pick the plural segment (mirrors Rust). */
export function selectPlural(message: string, count: number, locale: string): string {
  const segments = message.split("|");
  for (const segment of segments) {
    const c = condition(segment);
    if (c && matchesCondition(c[0], count)) return c[1].trim();
  }
  const plain = segments.map((s) => (condition(s)?.[1] ?? s).trim());
  const index = Math.min(pluralIndex(locale, count), plain.length - 1);
  return plain[index] ?? "";
}

/** Laravel's plural rules by language — the same table as the Rust side. */
function pluralIndex(locale: string, count: number): number {
  const n = Math.abs(Math.trunc(count));
  const lang = locale.split("-")[0]!;
  const m10 = n % 10;
  const m100 = n % 100;
  const isIn = (list: string) => list.split(" ").includes(lang);
  if (locale === "pt-br") return n > 1 ? 1 : 0;
  if (isIn("az bo dz id ja jv ka km kn ko ms th tr vi zh")) return 0;
  if (isIn("am bh fil fr gun hi hy ln mg nso ti wa")) return n > 1 ? 1 : 0;
  if (isIn("be bs hr ru sh sr uk"))
    return m10 === 1 && m100 !== 11 ? 0 : m10 >= 2 && m10 <= 4 && (m100 < 12 || m100 > 14) ? 1 : 2;
  if (isIn("cs sk")) return n === 1 ? 0 : n >= 2 && n <= 4 ? 1 : 2;
  if (lang === "ga") return n === 1 ? 0 : n === 2 ? 1 : 2;
  if (lang === "lt") return m10 === 1 && m100 !== 11 ? 0 : m10 >= 2 && (m100 < 10 || m100 >= 20) ? 1 : 2;
  if (lang === "sl") return m100 === 1 ? 0 : m100 === 2 ? 1 : m100 === 3 || m100 === 4 ? 2 : 3;
  if (lang === "mk") return m10 === 1 ? 0 : 1;
  if (lang === "lv") return n === 0 ? 0 : m10 === 1 && m100 !== 11 ? 1 : 2;
  if (lang === "pl") return n === 1 ? 0 : m10 >= 2 && m10 <= 4 && (m100 < 12 || m100 > 14) ? 1 : 2;
  if (lang === "ro") return n === 1 ? 0 : n === 0 || (m100 > 0 && m100 < 20) ? 1 : 2;
  if (lang === "ar")
    return n === 0 ? 0 : n === 1 ? 1 : n === 2 ? 2 : m100 >= 3 && m100 <= 10 ? 3 : m100 >= 11 ? 4 : 5;
  return n === 1 ? 0 : 1;
}

/** A Svelte-readable store over the catalog; loads it and follows `elyra:locale`. */
function i18nStore<T>(
  value: () => T,
  quiet = false,
): { subscribe: (run: (value: T) => void) => () => void } {
  return {
    subscribe(run) {
      run(value());
      const listener = () => run(value());
      i18nListeners.add(listener);
      if (quiet) loadQuietly();
      else if (!catalog) void loadTranslations().catch((e) => console.error(e));
      if (!stopLocaleChannel) {
        // A locale switched elsewhere (Rust, another window): reload.
        stopLocaleChannel = channel<string>("elyra:locale").subscribe((changed) => {
          if (changed !== undefined && changed !== catalog?.locale) {
            loading = null;
            void loadTranslations().catch((e) => console.error(e));
          }
        });
      }
      return () => {
        i18nListeners.delete(listener);
        if (i18nListeners.size === 0 && stopLocaleChannel) {
          stopLocaleChannel();
          stopLocaleChannel = null;
        }
      };
    },
  };
}

/**
 * Translate in markup: `{$t("welcome", { name })}`. Re-renders when the
 * catalog loads or the locale changes.
 */
export const t = i18nStore(() => (key: string, params?: TranslationParams) => translate(key, params));

/** Plurals in markup: `{$tc("files", count)}`. */
export const tc = i18nStore(
  () => (key: string, count: number, params?: TranslationParams) => choice(key, count, params),
);

/** The current locale (`""` until the catalog has loaded). */
export const locale = i18nStore(() => catalog?.locale ?? "");

// --- The framework's own words (RFC 0056) -------------------------------------
//
// `@elyra/ui` and the runtime's panels say their words in the app's language:
// the catalog's `elyra.*` message when there is one (the app's own, or the
// framework's English and Norwegian under it), else the English they carry.
// Without an `I18nProvider` that's always the English, and nothing is logged.

let triedQuietly = false;

/** Load the catalog once, saying nothing if the app has no translations. */
function loadQuietly(): void {
  if (catalog || triedQuietly) return;
  triedQuietly = true;
  // Outside the shell there's no catalog to ask for: the English stands.
  if (!inShell()) return;
  void loadTranslations().catch(() => {});
}

/** What the framework's words are looked up in: the locale, and a message by key. */
export interface FrameworkWords {
  /** The app's locale, `""` until (or unless) its catalog has loaded. */
  locale: string;
  /** The catalog's message for `key`, placeholders unfilled, or `undefined`. */
  message(key: string): string | undefined;
}

const currentWords = (): FrameworkWords => {
  const loaded = catalog;
  return { locale: loaded?.locale ?? "", message: (key) => loaded?.messages[key] };
};

/**
 * A store of the catalog as `@elyra/ui` reads it: re-read when it loads or the
 * locale changes, and quiet when the app has no `I18nProvider`.
 */
export const frameworkWords = i18nStore(currentWords, true);

/**
 * Fill a message: the plural segment for `params.count` first (in `locale`'s
 * rule, English when it's `""`), then `:placeholders`.
 */
export function phrase(message: string, params: TranslationParams = {}, locale = ""): string {
  const count = params.count;
  const picked = typeof count === "number" ? selectPlural(message, count, locale || "en") : message;
  return fill(picked, params);
}

/** A framework word, for the runtime's own panels: the catalog's message or `english`, filled. */
export function word(key: string, english: string, params: TranslationParams = {}): string {
  loadQuietly();
  const words = currentWords();
  const message = words.message(key);
  return phrase(message ?? english, params, message === undefined ? "en" : words.locale);
}

/**
 * The words the runtime's panels show, in English; each is also
 * `elyra.<panel>.<word>` in `framework/lang/en.json` (a test keeps them the
 * same). The developer's tools (the Inspector, Theme Studio, Point at it)
 * stay English.
 *
 * @internal
 */
export const RUNTIME_WORDS = {
  about: {
    version: "Version :version",
    website: "Website",
    github: "GitHub",
    developedBy: "Developed by",
    close: "Close",
    copied: "Copied",
  },
  dialog: {
    ok: "OK",
    cancel: "Cancel",
  },
  shortcuts: {
    title: "Keyboard shortcuts",
    filter: "Find a shortcut",
    here: "Here",
    app: "This app",
    window: "Everywhere",
    sheet: "Show the keyboard shortcuts",
    palette: "Open the command palette",
    nothing: "No shortcut for “:term”",
  },
  palette: {
    label: "Command palette",
    placeholder: "Type a command…",
    input: "Command or search",
    results: "Results",
    ask: "Ask the assistant: “:question”",
    searching: "Searching…",
    nothing: "Nothing matches",
  },
  assistant: {
    label: "Assistant",
    forgetKey: "Forget my key",
    new: "New",
    newTitle: "Start a new conversation",
    close: "Close",
    needsKey: "The assistant needs an Anthropic API key. It's kept in your keychain.",
    save: "Save",
    placeholder: "Ask the assistant…",
    send: "Send",
    stop: "Stop",
    empty: "Ask about anything in the app.",
    thinking: "Thinking…",
    stopped: "Stopped.",
    script: "{1} Ran a script, 1 call|[0,*] Ran a script, :count calls",
    scriptFailed: " — failed",
    sources: "Sources",
    sourcesMarked: "Sources :marks",
    suggestions: "Suggestions",
    suggestionsFor: "Suggestions for :argument",
    confirmTitle: "Let the assistant run “:tool”?",
    allow: "Allow",
    deny: "Don't",
  },
  follow: {
    asked: ":name wants to follow you: their window goes where yours goes until one of you stops.",
    title: "Follow",
    allow: "Allow",
    deny: "Don't",
  },
  /** The update toast's, which `setUpdateTexts` can also replace. */
  update: defaultUpdateTexts,
} as const;

/** One of the panels' words, in the app's language. */
function say<P extends keyof typeof RUNTIME_WORDS>(
  panel: P,
  name: keyof (typeof RUNTIME_WORDS)[P],
  params: TranslationParams = {},
): string {
  const english = (RUNTIME_WORDS[panel] as Record<string, string>)[name as string]!;
  return word(`elyra.${panel}.${String(name)}`, english, params);
}

/** @internal Test hook: forget the loaded catalog. */
export function __resetI18n(): void {
  catalog = null;
  loading = null;
  triedQuietly = false;
}

// --- Router -------------------------------------------------------------------
//
// Hash-based (`#/customers/12`), so it needs nothing from the shell: every page
// is still the app's origin's `/`, and reload / back / forward work as in a browser.
// Framework-agnostic primitives; the scaffold's `Router.svelte` renders with them.

/** The current location: `path` (`/customers/12`), and the `?query` after it. */
export interface Route {
  path: string;
  query: Record<string, string>;
}

/** A matched route: the table entry, and the `:params` it captured. */
export interface Resolved<T> {
  pattern: string;
  value: T;
  params: Record<string, string>;
}

interface RouterWindow {
  location: { hash: string; replace?(url: string): void };
  history?: { replaceState(data: unknown, unused: string, url?: string): void };
  addEventListener(type: string, listener: () => void): void;
  removeEventListener(type: string, listener: () => void): void;
}

function routerWindow(): RouterWindow | null {
  const w = globalThis as unknown as Partial<RouterWindow>;
  return w.location && typeof w.addEventListener === "function" ? (w as RouterWindow) : null;
}

/** Parse `#/path?query` (or a bare `/path?query`) into a [`Route`]. */
export function parseRoute(hash: string): Route {
  const raw = hash.replace(/^#/, "") || "/";
  const [pathPart = "/", queryPart = ""] = raw.split("?", 2);
  const path = "/" + pathPart.split("/").filter(Boolean).map(decodeURIComponent).join("/");
  const query: Record<string, string> = {};
  for (const [key, value] of new URLSearchParams(queryPart)) query[key] = value;
  return { path, query };
}

/** The `#…` href for `path` — for `<a href={href("/customers")}>`. */
export function href(path: string, query?: Record<string, string | number>): string {
  const clean = "/" + path.split("/").filter(Boolean).map(encodeURIComponent).join("/");
  const qs = query ? new URLSearchParams(Object.entries(query).map(([k, v]) => [k, String(v)])).toString() : "";
  return `#${clean}${qs ? `?${qs}` : ""}`;
}

/**
 * Match `path` against one pattern: `/customers/:id` captures `id`; a trailing
 * `/*` matches the rest. Returns the params, or `null`.
 */
export function matchRoute(pattern: string, path: string): Record<string, string> | null {
  const want = pattern.split("/").filter(Boolean);
  const have = path.split("/").filter(Boolean);
  const params: Record<string, string> = {};
  for (let i = 0; i < want.length; i++) {
    const seg = want[i]!;
    if (seg === "*") {
      params["*"] = have.slice(i).join("/");
      return params;
    }
    const value = have[i];
    if (value === undefined) return null;
    if (seg.startsWith(":")) params[seg.slice(1)] = value;
    else if (seg !== value) return null;
  }
  return want.length === have.length ? params : null;
}

/** How specific a pattern is: static segments beat `:params`, which beat `*`. */
function specificity(pattern: string): number[] {
  return pattern
    .split("/")
    .filter(Boolean)
    .map((seg) => (seg === "*" ? 0 : seg.startsWith(":") ? 1 : 2));
}

/**
 * Find the best match for `path` in a route table — the most specific pattern
 * wins, so `/customers/new` beats `/customers/:id` whatever the table's order.
 */
export function resolveRoute<T>(routes: Record<string, T>, path: string): Resolved<T> | null {
  const candidates = Object.entries(routes)
    .map(([pattern, value]) => ({ pattern, value, params: matchRoute(pattern, path) }))
    .filter((c): c is Resolved<T> => c.params !== null);
  candidates.sort((a, b) => {
    // A pattern with a wildcard only ever wins when nothing exact matches.
    const wild = (p: string) => (p.split("/").includes("*") ? 1 : 0);
    const byWild = wild(a.pattern) - wild(b.pattern);
    if (byWild !== 0) return byWild;
    const [sa, sb] = [specificity(a.pattern), specificity(b.pattern)];
    for (let i = 0; i < Math.max(sa.length, sb.length); i++) {
      const d = (sb[i] ?? -1) - (sa[i] ?? -1);
      if (d !== 0) return d;
    }
    return 0;
  });
  return candidates[0] ?? null;
}

const routeListeners = new Set<(route: Route) => void>();
let stopHashListener: (() => void) | null = null;

function currentRoute(): Route {
  return parseRoute(routerWindow()?.location.hash ?? "");
}

/** The window's route as one string, `/customers?search=acme`, or null outside a window. */
function routeText(): string | null {
  if (!routerWindow()) return null;
  const { path, query } = currentRoute();
  const search = new URLSearchParams(query).toString();
  return search ? `${path}?${search}` : path;
}

function emitRoute() {
  const r = currentRoute();
  for (const listener of routeListeners) listener(r);
}

/**
 * The current route, as a Svelte-readable store: `$route.path`, `$route.query`.
 * Updates on navigation, back/forward, and a hand-edited hash.
 */
export const route = {
  subscribe(run: (value: Route) => void): () => void {
    run(currentRoute());
    routeListeners.add(run);
    const w = routerWindow();
    if (w && !stopHashListener) {
      w.addEventListener("hashchange", emitRoute);
      stopHashListener = () => w.removeEventListener("hashchange", emitRoute);
    }
    return () => {
      routeListeners.delete(run);
      if (routeListeners.size === 0 && stopHashListener) {
        stopHashListener();
        stopHashListener = null;
      }
    };
  },
};

/**
 * Go to `path` (`navigate("/customers/12")`). `replace: true` swaps the current
 * history entry instead of adding one — for redirects, so Back skips them.
 */
export function navigate(
  path: string,
  options: { replace?: boolean; query?: Record<string, string | number> } = {},
): void {
  const w = routerWindow();
  if (!w) return;
  const target = href(path, options.query);
  if (options.replace && w.history) {
    w.history.replaceState(null, "", target);
    emitRoute(); // replaceState fires no hashchange
    matrixTell?.();
  } else {
    w.location.hash = target;
  }
}

/**
 * The router path a deep link points at: `myapp://customers/12?tab=notes` →
 * `/customers/12?tab=notes`, ready for `navigate`. Pair with the
 * `elyra:deep-link` channel.
 */
export function deepLinkPath(url: string): string {
  const rest = url.replace(/^[a-z][a-z0-9+.-]*:\/*/i, "");
  return "/" + rest.replace(/^\/+/, "");
}

// --- The inspector (RFC 0014) ---------------------------------------------------
//
// A drawer for the developer, in a debug build: a switch that unplugs the
// backend, the abilities (with a switch that takes one away), the window as
// the assistant sees it, its live queries and its calls. A release build has
// no `/__inspector/*`, so the hotkey does nothing there.

/** One ability, as the inspector lists it. */
export interface InspectorAbility {
  ability: string;
  /** Whether the app grants it to the frontend. */
  granted: boolean;
  /** Whether the signed-in user has it, by Laravel; `null` without its list. */
  user: boolean | null;
  /** Whether the inspector turned it off. */
  masked: boolean;
  /** Whether this window allows it (RFC 0016); absent when it has no ability limits. */
  window?: boolean | null;
}

/** This window's limits (RFC 0016), as the inspector shows them. */
export interface InspectorScope {
  /** The window's label; `null` outside a window. */
  label: string | null;
  /** The capabilities the app grants that this window doesn't. */
  denied: string[];
  abilities: WindowAbilities | null;
}

/** Whether the matrix's frames are open (RFC 0034), and their names. */
export interface InspectorMatrix {
  open: boolean;
  frames: string[];
}

/** What a frame's page is told (RFC 0034); `null` outside a frame. */
export interface MatrixFrame {
  name: string;
  theme: "dark" | "light" | null;
  contrast: boolean;
  abilities: WindowAbilities | null;
}

/** What the assistant would see of this window, or `{ assistant: false }`. */
export type InspectorWindow =
  | { note: string | null; rules: string; tools: string[] }
  | { assistant: false };

/** One of the window's live queries. */
export interface InspectorLive {
  command: string;
  arguments: unknown;
  reads: string[];
  /** How often it ran again; those not pushed found the result as it was. */
  reruns: number;
  pushes: number;
  pushed_ago_ms: number | null;
}

/** The database's change capture (RFC 0043), as the inspector shows it. */
export interface InspectorCapture {
  on: boolean;
  every_ms: number;
  tables: string[];
  last_look_ms: number | null;
  error: string | null;
}

/** The inspector's offline switch. */
export interface InspectorOffline {
  /** Whether the app has a backend to unplug. */
  backend: boolean;
  /** Whether it's unplugged now. */
  on: boolean;
  /**
   * Whether the app works offline (`Backend::offline()`): reads from its
   * copy, writes to the outbox. Without it, an unplugged call is an
   * `offline` error.
   */
  copy: boolean;
}

/** The presence channels the windows want (RFC 0015), as the inspector lists them. */
export interface InspectorPresence {
  /** Whether the app has presence (`Backend::presence(..)`). */
  enabled: boolean;
  /** The signed-in user's id. */
  me: string | null;
  channels: Array<{
    channel: string;
    joined: boolean;
    members: PresenceMember[];
    /** How many windows want it. */
    windows: number;
    /** Whether this window is one of them. */
    here: boolean;
    /** Whether a window of this app is editing it. */
    editing: boolean;
  }>;
}

/** The private channels the windows listen to (RFC 0023), as the inspector lists them. */
export interface InspectorListening {
  /** Whether the app listens to private channels (`Backend::listen(..)`). */
  enabled: boolean;
  channels: Array<{
    channel: string;
    /** Whether the server took the subscription. */
    joined: boolean;
    /** How many windows listen. */
    windows: number;
    /** Whether this window is one of them. */
    here: boolean;
  }>;
}

/** One call the window made: names, outcome, time and sizes, never contents. */
export interface InspectorCall {
  /** Milliseconds since the Unix epoch. */
  at: number;
  command: string;
  outcome: string;
  ms: number;
  sent: number;
  received: number;
  ability: string | null;
}

async function inspectorCall<T>(op: string, body: unknown = null): Promise<T> {
  const res = await ipcFetch(`${ORIGIN}/__inspector/${op}`, {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body: pack(body),
  });
  if (res.headers.get("x-elyra-status") === "error" || !res.ok) {
    throw await commandError(`inspector.${op}`, res);
  }
  return unpack(new Uint8Array(await res.arrayBuffer())) as T;
}

/** The inspector's routes, for a tool of your own; the drawer uses them. */
export const inspector = {
  /** Whether this build has an inspector (a debug build that didn't turn it off). */
  available(): Promise<boolean> {
    return inspectorCall("abilities").then(
      () => true,
      () => false,
    );
  },
  abilities(): Promise<InspectorAbility[]> {
    return inspectorCall<InspectorAbility[]>("abilities");
  },
  /** Take `ability` away for this run (`off`), or give it back. */
  mask(ability: string, off: boolean): Promise<InspectorAbility[]> {
    return inspectorCall<InspectorAbility[]>("mask", { ability, off });
  },
  window(): Promise<InspectorWindow> {
    return inspectorCall<InspectorWindow>("window", { route: routeText() });
  },
  live(): Promise<InspectorLive[]> {
    return inspectorCall<InspectorLive[]>("live");
  },
  /** The database's change capture (RFC 0043); `null` without a database. */
  capture(): Promise<InspectorCapture | null> {
    return inspectorCall<InspectorCapture | null>("capture");
  },
  calls(): Promise<InspectorCall[]> {
    return inspectorCall<InspectorCall[]>("calls");
  },
  /**
   * Unplug the backend (`true`) — every request to it answers as a network
   * with no server would — or plug it back in; without `on`, whether it is.
   */
  offline(on?: boolean): Promise<InspectorOffline> {
    return inspectorCall<InspectorOffline>("offline", on === undefined ? {} : { on });
  },
  /** The presence channels the windows want, and who's in each. */
  presence(): Promise<InspectorPresence> {
    return inspectorCall<InspectorPresence>("presence");
  },
  /** The private channels the windows listen to, and whether each is joined. */
  listening(): Promise<InspectorListening> {
    return inspectorCall<InspectorListening>("listening");
  },
  /** This window's label and limits (RFC 0016). */
  scope(): Promise<InspectorScope> {
    return inspectorCall<InspectorScope>("scope");
  },
  /**
   * Open the matrix's frames on this window's route (RFC 0034), or close
   * them if they're open. ⌘⌥⇧E (Ctrl+Alt+Shift+E) does the same.
   */
  /**
   * The Theme Studio's draft (RFC 0037): with a change, set one token for
   * a look (`value: null` puts it back) or `{ reset: true }`; without, read
   * it. Every window draws it.
   */
  theme(change?: { look: ThemeLook; token: string; value: string | null } | { reset: true }): Promise<ThemeDraft> {
    return inspectorCall<ThemeDraft>("theme", change ?? null);
  },
  async matrix(): Promise<InspectorMatrix> {
    const state = await inspectorCall<InspectorMatrix>("matrix", { route: routeText() ?? "/" });
    followingMatrix(state.open);
    return state;
  },
};

/** A rectangle of the page, in CSS pixels. */
interface PointRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** A UI task handed off (RFC 0035), as the shell answers. */
export interface HandedTask {
  id: number;
  /** Whether the shell put it on the clipboard. */
  copied: boolean;
  markdown: string;
  /** Where its Markdown was written, if anywhere. */
  file: string | null;
}

const POINT_STYLE = `
.elyra-point{position:fixed;inset:0;z-index:2147483002;cursor:crosshair;background:transparent}
.elyra-point.chosen{background:rgba(0,0,0,.28);cursor:default}
.elyra-point-box{position:fixed;border:2px solid var(--elyra-accent,#7aa2f7);background:color-mix(in srgb,var(--elyra-accent,#7aa2f7) 14%,transparent);border-radius:4px;pointer-events:none}
.elyra-point-note{position:fixed;z-index:2147483003;width:340px;max-width:calc(100vw - 16px);display:flex;flex-direction:column;gap:8px;padding:10px;border-radius:8px;background:var(--elyra-raised,#1e2030);color:var(--elyra-text,#c0caf5);border:1px solid var(--elyra-border,rgba(255,255,255,.12));box-shadow:var(--elyra-shadow,0 12px 40px rgba(0,0,0,.4));font:13px/1.45 system-ui,-apple-system,sans-serif}
.elyra-point-note textarea{min-height:64px;resize:vertical;font:inherit;color:inherit;background:var(--elyra-bg,#16161e);border:1px solid var(--elyra-border,rgba(255,255,255,.12));border-radius:6px;padding:6px 8px}
.elyra-point-note div{display:flex;gap:6px;justify-content:flex-end;align-items:center}
.elyra-point-note small{flex:1;color:var(--elyra-muted,#8387a2)}
.elyra-point-note button{font:inherit;font-size:12px;padding:4px 10px;border-radius:6px;border:1px solid var(--elyra-border,rgba(255,255,255,.15));background:none;color:inherit;cursor:pointer}
.elyra-point-note button[type=submit]{background:var(--elyra-accent,#7aa2f7);border-color:transparent;color:var(--elyra-on-accent,#16161e)}
.elyra-point-notice{position:fixed;right:16px;bottom:16px;z-index:2147483003;max-width:420px;padding:8px 12px;border-radius:8px;background:var(--elyra-raised,#1e2030);color:var(--elyra-text,#c0caf5);border:1px solid var(--elyra-border,rgba(255,255,255,.12));box-shadow:var(--elyra-shadow,0 12px 40px rgba(0,0,0,.4));font:13px/1.45 system-ui,-apple-system,sans-serif}
`;

let pointOverlay: HTMLElement | null = null;
let pointNote: HTMLElement | null = null;
/** Pointing because ⌘⌥ (Ctrl+Alt) is held: letting go ends it, unless a rectangle was drawn. */
let pointingByKeys = false;
let pointDragging = false;
/** Throws away the note's dictation, if one is going on. */
let pointDictation: (() => void) | null = null;
let pointArm: ReturnType<typeof setTimeout> | null = null;
let pointStyled = false;
let hasInspectorPromise: Promise<boolean> | null = null;
const hasInspector = () => (hasInspectorPromise ??= inspector.available());

function isMac(): boolean {
  return typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent || "");
}

/** ⌘⌥ on a Mac, Ctrl+Alt elsewhere, but not AltGr (which is Ctrl+Alt on Windows, typing `@`). */
function pointKeys(e: KeyboardEvent): boolean {
  if (!e.altKey || e.shiftKey) return false;
  if (isMac()) return e.metaKey && !e.ctrlKey;
  return e.ctrlKey && !e.metaKey && !e.getModifierState?.("AltGraph");
}

/** What the note's dictation shows. */
interface DictationView {
  state(state: "idle" | "listening" | "transcribing"): void;
  text(text: string): void;
  failed(message: string): void;
}

/**
 * @internal Exported for tests: hold to dictate into the note (RFC 0035).
 * `begin` when held, `end` when let go: it waits for the start, so a press
 * shorter than the start is still a recording, and a start that failed
 * says why and nothing else; `cancel` throws a recording away, one still
 * starting too, and nothing more is shown.
 */
export function holdToDictate(
  mic: Pick<typeof microphone, "start" | "stop" | "cancel" | "transcribe">,
  view: DictationView,
): { begin(): void; end(): Promise<void>; cancel(): void } {
  let starting: Promise<boolean> | null = null;
  let over = false;
  const why = (err: unknown) => (err as Error)?.message ?? String(err);
  return {
    begin() {
      if (starting || over) return;
      view.state("listening");
      starting = mic.start({ maxSeconds: 60 }).then(
        () => true,
        (err) => {
          view.failed(`No microphone: ${why(err)}`);
          return false;
        },
      );
    },
    async end() {
      const started = starting;
      if (!started) return;
      starting = null;
      if (!(await started)) {
        if (!over) view.state("idle");
        return;
      }
      // Thrown away while it started.
      if (over) {
        await mic.cancel().catch(() => {});
        return;
      }
      view.state("transcribing");
      try {
        const text = await mic.transcribe(await mic.stop());
        if (!over) view.text(text);
      } catch (err) {
        if (!over) view.failed(`Dictation failed: ${why(err)}`);
      }
      if (!over) view.state("idle");
    },
    cancel() {
      over = true;
      const started = starting;
      starting = null;
      void started?.then((ok) => (ok ? mic.cancel().catch(() => {}) : undefined));
    },
  };
}

/**
 * Point at part of this window for a coding agent (RFC 0035): drag a
 * rectangle, or click an element, then say what to change. ⌘⌥-drag
 * (Ctrl+Alt-drag) does the same; Esc lets go. Debug builds only: without an
 * inspector it does nothing.
 */
export async function startPointing(): Promise<void> {
  if (await hasInspector()) openPointer(false);
}

/** Stop pointing, and throw away what was pointed at: a dictation going on too. */
export function stopPointing(): void {
  pointDictation?.();
  pointDictation = null;
  pointOverlay?.remove();
  pointNote?.remove();
  pointOverlay = null;
  pointNote = null;
  pointDragging = false;
  pointingByKeys = false;
}

function openPointer(byKeys: boolean): void {
  if (pointOverlay || typeof document === "undefined" || !document.body) return;
  if (!pointStyled) {
    pointStyled = true;
    const style = document.createElement("style");
    style.textContent = POINT_STYLE;
    document.head.appendChild(style);
  }
  pointingByKeys = byKeys;
  const overlay = el("div", "elyra-point");
  overlay.setAttribute("aria-hidden", "true");
  const box = el("div", "elyra-point-box");
  box.hidden = true;
  overlay.append(box);
  let start: { x: number; y: number } | null = null;
  const rectTo = (e: PointerEvent): PointRect => ({
    x: Math.min(start!.x, e.clientX),
    y: Math.min(start!.y, e.clientY),
    width: Math.abs(e.clientX - start!.x),
    height: Math.abs(e.clientY - start!.y),
  });
  const show = (r: PointRect) => {
    box.hidden = false;
    Object.assign(box.style, { left: `${r.x}px`, top: `${r.y}px`, width: `${r.width}px`, height: `${r.height}px` });
  };
  // The page gets none of it: pointing never presses a button.
  for (const type of ["click", "dblclick", "contextmenu", "mousedown", "mouseup"]) {
    overlay.addEventListener(type, (e) => {
      e.preventDefault();
      e.stopPropagation();
    });
  }
  overlay.addEventListener("pointerdown", (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (pointNote) return;
    start = { x: e.clientX, y: e.clientY };
    pointDragging = true;
    overlay.setPointerCapture?.(e.pointerId);
    show(rectTo(e));
  });
  overlay.addEventListener("pointermove", (e) => {
    if (start) show(rectTo(e));
  });
  overlay.addEventListener("pointerup", (e) => {
    if (!start) return;
    let rect = rectTo(e);
    let at = rect;
    start = null;
    pointDragging = false;
    if (rect.width < 4 && rect.height < 4) {
      // A click: the element under it.
      overlay.style.pointerEvents = "none";
      const under = document.elementFromPoint(e.clientX, e.clientY);
      overlay.style.pointerEvents = "";
      const r = under?.getBoundingClientRect();
      at = { x: e.clientX, y: e.clientY, width: 0, height: 0 };
      rect = r ? { x: r.left, y: r.top, width: r.width, height: r.height } : at;
    }
    show(rect);
    overlay.classList.add("chosen");
    openNote(rect, at);
  });
  document.body.append(overlay);
  pointOverlay = overlay;
}

function openNote(rect: PointRect, at: PointRect): void {
  const note = el("form", "elyra-point-note");
  note.setAttribute("aria-label", "What should change here");
  const field = el("textarea");
  field.placeholder = "What should change here? Enter hands it to your agent.";
  field.setAttribute("aria-label", "What should change here");
  const row = el("div");
  const hint = el("small", "", "Esc throws it away");
  const cancel = el("button", "", "Cancel");
  cancel.type = "button";
  cancel.addEventListener("click", stopPointing);
  const send = el("button", "", "Hand off");
  send.type = "submit";
  row.append(hint, cancel, send);
  note.append(field, row);
  // Dictation, when the app transcribes (RFC 0032).
  void inspectorCall<{ dictation: boolean }>("point").then(
    ({ dictation }) => {
      if (!dictation || !note.isConnected) return;
      const mic = el("button", "", "Hold to dictate");
      mic.type = "button";
      mic.setAttribute("aria-pressed", "false");
      const hold = holdToDictate(microphone, {
        state(state) {
          mic.textContent =
            state === "listening" ? "Listening…" : state === "transcribing" ? "Transcribing…" : "Hold to dictate";
          mic.setAttribute("aria-pressed", String(state === "listening"));
          if (state === "idle") field.focus();
        },
        text(text) {
          field.value = field.value ? `${field.value} ${text}` : text;
        },
        failed(message) {
          hint.textContent = message;
        },
      });
      const letGo = () => void hold.end();
      // Held with the pointer, Space or Enter, as `<Microphone>` is; let go
      // anywhere, or by the window losing the focus.
      mic.addEventListener("pointerdown", (e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        hold.begin();
        window.addEventListener("pointerup", letGo, { once: true });
      });
      mic.addEventListener("keydown", (e) => {
        if (e.key !== " " && e.key !== "Enter") return;
        e.preventDefault();
        if (!e.repeat) hold.begin();
      });
      mic.addEventListener("keyup", (e) => {
        if (e.key !== " " && e.key !== "Enter") return;
        e.preventDefault();
        letGo();
      });
      mic.addEventListener("blur", letGo);
      window.addEventListener("blur", letGo);
      pointDictation = () => {
        hold.cancel();
        window.removeEventListener("pointerup", letGo);
        window.removeEventListener("blur", letGo);
      };
      row.insertBefore(mic, cancel);
    },
    () => {},
  );
  note.addEventListener("submit", (e) => {
    e.preventDefault();
    void handOff(field.value, rect, at);
  });
  field.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      void handOff(field.value, rect, at);
    }
  });
  // Below the selection if there's room, else above it, inside the window.
  const width = 340;
  const below = rect.y + rect.height + 8;
  const top = below + 150 < window.innerHeight ? below : Math.max(8, rect.y - 158);
  const left = Math.min(Math.max(8, rect.x), Math.max(8, window.innerWidth - width - 8));
  Object.assign(note.style, { left: `${left}px`, top: `${top}px` });
  document.body.append(note);
  pointNote = note;
  field.focus();
}

const nextFrame = () => new Promise<void>((done) => requestAnimationFrame(() => done()));

/** Make a task of it: the overlay goes first, so the window's picture is the page's. */
async function handOff(note: string, rect: PointRect, at: PointRect): Promise<void> {
  stopPointing();
  await nextFrame();
  await nextFrame();
  const agent = (globalThis as { __elyraAgent?: { describe?: (r: PointRect) => unknown } }).__elyraAgent;
  const described = (agent?.describe?.(at) as { elements: unknown[]; sources: boolean } | undefined) ?? {
    elements: [],
    sources: false,
  };
  try {
    const handed = await inspectorCall<HandedTask>("task", {
      note,
      route: routeText() ?? "/",
      rect,
      viewport: { x: 0, y: 0, width: window.innerWidth, height: window.innerHeight },
      elements: described.elements,
      sources: described.sources,
    });
    let copied = handed.copied;
    if (!copied) {
      try {
        await navigator.clipboard?.writeText(handed.markdown);
        copied = !!navigator.clipboard;
      } catch {
        // The task is there for `rata mcp dev` all the same.
      }
    }
    pointNotice(
      copied
        ? `Task ${handed.id} copied for your agent: paste it, or ask it for the UI tasks.`
        : `Task ${handed.id} is ready: rata mcp dev's ui_tasks has it.`,
    );
    watchTasksDone();
  } catch (err) {
    pointNotice(`Couldn't hand it off: ${(err as Error)?.message ?? err}`);
  }
}

let pointNoticeTimer: ReturnType<typeof setTimeout> | null = null;

function pointNotice(text: string): void {
  if (typeof document === "undefined" || !document.body) return;
  document.querySelector(".elyra-point-notice")?.remove();
  if (pointNoticeTimer) clearTimeout(pointNoticeTimer);
  const notice = el("div", "elyra-point-notice", text);
  notice.setAttribute("role", "status");
  document.body.append(notice);
  pointNoticeTimer = setTimeout(() => notice.remove(), 6000);
}

let watchingTasks = false;
let myLabel: Promise<string | null> | null = null;

/** Once a task went from this window, the agent's "done" is shown here. */
function watchTasksDone(): void {
  if (watchingTasks) return;
  watchingTasks = true;
  channel<{ id?: number; summary?: string; window?: string }>("elyra:task-done").subscribe((done) => {
    if (!done?.window) return;
    myLabel ??= inspector.scope().then(
      (s) => s.label,
      () => null,
    );
    void myLabel.then((label) => {
      if (label === done.window) pointNotice(`Task ${done.id} done: ${done.summary ?? ""}`);
    });
  });
}

if (typeof document !== "undefined") {
  document.addEventListener(
    "keydown",
    (e) => {
      if (pointOverlay) {
        if (e.key === "Escape") {
          e.preventDefault();
          stopPointing();
        } else if (pointingByKeys && !pointDragging && !pointNote && !["Meta", "Alt", "Control"].includes(e.key)) {
          // ⌘⌥ and another key: a shortcut (⌘⌥E), not pointing.
          stopPointing();
        }
        return;
      }
      if (pointArm) clearTimeout(pointArm);
      pointArm = null;
      if (pointKeys(e) && ["Meta", "Alt", "Control"].includes(e.key)) {
        // Held, not a shortcut on its way: a moment before the crosshair.
        pointArm = setTimeout(() => {
          pointArm = null;
          void hasInspector().then((there) => there && openPointer(true));
        }, 300);
      }
    },
    true,
  );
  const letGo = () => {
    if (pointArm) clearTimeout(pointArm);
    pointArm = null;
    if (pointOverlay && pointingByKeys && !pointDragging && !pointNote) stopPointing();
  };
  document.addEventListener("keyup", (e) => {
    if (["Meta", "Alt", "Control"].includes(e.key)) letGo();
  });
  if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
    window.addEventListener("blur", letGo);
  }
}


// ---------------------------------------------------------------------------
// Theme Studio (RFC 0037): the design tokens tried in every window at once,
// each readable pair checked as they change. Debug builds only.
// ---------------------------------------------------------------------------

/** Which look a token's value is for; `all` is the shape, space and fonts. */
export type ThemeLook = "all" | "dark" | "light" | "dark-more" | "light-more";

/** The Theme Studio's draft: per look, token → value. */
export interface ThemeDraft {
  looks: Partial<Record<ThemeLook, Record<string, string>>>;
}

/** `#rgb`, `#rrggbb` or `rgb()` as `[r, g, b]`, or `null`. As `@elyra/ui`'s `parseColor`. */
function themeColor(text: string): [number, number, number] | null {
  const value = String(text ?? "").trim().toLowerCase();
  let m = value.match(/^#([0-9a-f]{3})$/);
  if (m) return [...m[1]!].map((c) => parseInt(c + c, 16)) as [number, number, number];
  m = value.match(/^#([0-9a-f]{6})(?:[0-9a-f]{2})?$/);
  if (m) return [0, 2, 4].map((i) => parseInt(m![1]!.slice(i, i + 2), 16)) as [number, number, number];
  m = value.match(/^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)/);
  if (m) return [m[1], m[2], m[3]].map((n) => Math.round(Number(n))) as [number, number, number];
  return null;
}

function themeLuminance([r, g, b]: [number, number, number]): number {
  const f = (c: number) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
}

/** WCAG 2's contrast ratio of two colours, or `null` when one isn't a colour. As `@elyra/ui`'s `contrast`. */
export function themeContrast(a: string, b: string): number | null {
  const ca = themeColor(a);
  const cb = themeColor(b);
  if (!ca || !cb) return null;
  const [hi, lo] = [themeLuminance(ca), themeLuminance(cb)].sort((x, y) => y - x);
  return (hi! + 0.05) / (lo! + 0.05);
}

/** The colour nearest `color`, its lightness moved, with `ratio` against every one of `on`. */
function themeNearest(color: string, on: string[], ratio: number): string | null {
  const rgb = themeColor(color);
  const backs = on.map(themeColor);
  if (!rgb || backs.some((b) => !b)) return null;
  const meets = (c: [number, number, number]) =>
    backs.every((b) => {
      const [hi, lo] = [themeLuminance(c), themeLuminance(b!)].sort((x, y) => y - x);
      return (hi! + 0.05) / (lo! + 0.05) >= ratio;
    });
  const dark = backs.reduce((sum, b) => sum + themeLuminance(b!), 0) / backs.length < 0.18;
  // Towards white on dark backgrounds, towards black on light ones.
  const target = dark ? 255 : 0;
  for (let t = 0; t <= 1; t += 0.005) {
    const c = rgb.map((v) => Math.round(v + (target - v) * t)) as [number, number, number];
    if (meets(c)) return `#${c.map((v) => v.toString(16).padStart(2, "0")).join("")}`;
  }
  return null;
}

const SURFACE_TOKENS = ["--elyra-bg", "--elyra-surface", "--elyra-raised", "--elyra-inset"];

/** The pairs a look has to make readable, and the ratio each needs (RFC 0037). */
function themeNeeds(more: boolean): Array<[string, number]> {
  return [
    ["--elyra-text", more ? 7 : 4.5],
    ["--elyra-muted", more ? 7 : 4.5],
    ["--elyra-focus", 3],
    ["--elyra-danger", more ? 4.5 : 3],
    ["--elyra-success", more ? 4.5 : 3],
    ["--elyra-warning", more ? 4.5 : 3],
    ...(more ? ([["--elyra-border", 3]] as Array<[string, number]>) : []),
  ];
}

/** One readable pair, checked. */
export interface ThemeCheck {
  token: string;
  on: string;
  ratio: number | null;
  needs: number;
  /** The nearest colour that would meet it, when it falls short. */
  nearest: string | null;
}

/** Every pair of a look's tokens, checked; the shortfalls first. */
export function themeChecks(tokens: Record<string, string>, more: boolean): ThemeCheck[] {
  const out: ThemeCheck[] = [];
  for (const [token, needs] of themeNeeds(more)) {
    for (const on of SURFACE_TOKENS) {
      const ratio = themeContrast(tokens[token] ?? "", tokens[on] ?? "");
      out.push({ token, on, ratio, needs, nearest: null });
    }
  }
  out.push({
    token: "--elyra-on-accent",
    on: "--elyra-accent",
    ratio: themeContrast(tokens["--elyra-on-accent"] ?? "", tokens["--elyra-accent"] ?? ""),
    needs: 4.5,
    nearest: null,
  });
  for (const check of out) {
    if (check.ratio !== null && check.ratio < check.needs) {
      const on = check.on === "--elyra-accent" ? [tokens[check.on]!] : SURFACE_TOKENS.map((t) => tokens[t]!);
      check.nearest = themeNearest(tokens[check.token]!, on, check.needs);
    }
  }
  return out.sort((a, b) => Number((b.ratio ?? 99) < b.needs) - Number((a.ratio ?? 99) < a.needs));
}

const NOT_LIGHT = ':root:not([data-theme="light"])';
const LIGHT = ':root[data-theme="light"]';
const MORE_DARK = ':root[data-contrast="more"]:not([data-theme="light"])';
const MORE_LIGHT = ':root[data-contrast="more"][data-theme="light"]';
/** Light, but not with more contrast: where a light change to a token more contrast sets goes. */
const LIGHT_ONLY = ':root[data-theme="light"]:not([data-contrast="more"])';
const DARK_ONLY = ':root:not([data-theme="light"]):not([data-contrast="more"])';
const MEDIA_MORE = "@media (prefers-contrast: more)";
const MEDIA_NOT_MORE = "@media not all and (prefers-contrast: more)";

const declarations = (tokens: Record<string, string> | undefined, indent = "  ") =>
  Object.entries(tokens ?? {})
    .map(([name, value]) => `${indent}${name}: ${value};`)
    .join("\n");

/** Where a rule applies: always, only with more contrast asked of the OS, or only without. */
type ThemeWhen = "always" | "more" | "notMore";

interface ThemeBlock {
  when: ThemeWhen;
  selector: string;
  tokens: Record<string, string>;
}

/** Each selector's specificity, as CSS counts it: `:root` is one, each attribute one more. */
const THEME_SPECIFICITY: Record<string, number> = {
  ":root": 1,
  [NOT_LIGHT]: 2,
  [LIGHT]: 2,
  [MORE_DARK]: 3,
  [MORE_LIGHT]: 3,
  [LIGHT_ONLY]: 3,
  [DARK_ONLY]: 3,
};

/**
 * The draft as rules, one meaning for the windows, app.css and the checks:
 * a dark or light change is that look's only, and to a token more
 * contrast sets, that look's without more contrast only, so more
 * contrast's own values still win, however it was asked for. `more` is the
 * tokens more contrast sets.
 */
function themeDraftBlocks(draft: ThemeDraft, more: ReadonlySet<string>): ThemeBlock[] {
  const l = draft.looks;
  const part = (tokens: Record<string, string> | undefined, guarded: boolean) =>
    Object.fromEntries(Object.entries(tokens ?? {}).filter(([name]) => more.has(name) === guarded));
  const blocks: ThemeBlock[] = [
    { when: "always", selector: ":root", tokens: l.all ?? {} },
    { when: "always", selector: NOT_LIGHT, tokens: part(l.dark, false) },
    { when: "notMore", selector: DARK_ONLY, tokens: part(l.dark, true) },
    { when: "always", selector: LIGHT, tokens: part(l.light, false) },
    { when: "notMore", selector: LIGHT_ONLY, tokens: part(l.light, true) },
    { when: "always", selector: MORE_DARK, tokens: l["dark-more"] ?? {} },
    { when: "always", selector: MORE_LIGHT, tokens: l["light-more"] ?? {} },
    { when: "more", selector: NOT_LIGHT, tokens: l["dark-more"] ?? {} },
    { when: "more", selector: LIGHT, tokens: l["light-more"] ?? {} },
  ];
  return blocks.filter((b) => Object.keys(b.tokens).length > 0);
}

/** The tokens the page's stylesheets set for more contrast (tokens.css's `--elyra-muted`, `--elyra-border`, …). */
function themeMoreTokens(): Set<string> {
  const out = new Set<string>();
  if (typeof document === "undefined") return out;
  const walk = (rules: CSSRuleList, when: ThemeWhen) => {
    for (const rule of Array.from(rules)) {
      if ("selectorText" in rule) {
        const selectors = (rule as CSSStyleRule).selectorText.split(",").map((x) => x.trim().replace(/'/g, '"'));
        const more =
          selectors.some((x) => x === MORE_DARK || x === MORE_LIGHT) ||
          (when === "more" && selectors.some((x) => x === NOT_LIGHT || x === LIGHT));
        if (!more) continue;
        const style = (rule as CSSStyleRule).style;
        for (let i = 0; i < style.length; i++) if (style[i]!.startsWith("--elyra-")) out.add(style[i]!);
      } else if ("media" in rule && "cssRules" in rule) {
        const media = themeMediaWhen(String((rule as CSSMediaRule).media.mediaText));
        if (media) walk((rule as CSSMediaRule).cssRules, media);
      }
    }
  };
  for (const sheet of Array.from(document.styleSheets)) {
    if ((sheet.ownerNode as Element | null)?.id === THEME_DRAFT_ID) continue;
    try {
      walk(sheet.cssRules, "always");
    } catch {
      // Another origin's sheet.
    }
  }
  return out;
}

/** A media rule's condition, when it's about more contrast; `null` for any other. */
function themeMediaWhen(text: string): ThemeWhen | null {
  if (!text.includes("prefers-contrast") || !text.includes("more")) return null;
  return text.trim().startsWith("not") ? "notMore" : "more";
}

/** The draft as the stylesheet every window draws it with. `more`: the tokens more contrast sets. */
export function themeDraftCss(draft: ThemeDraft, more: ReadonlySet<string> = themeMoreTokens()): string {
  const blocks = themeDraftBlocks(draft, more);
  const rule = (b: ThemeBlock, indent: string) =>
    `${indent}${b.selector} {\n${declarations(b.tokens, `${indent}  `)}\n${indent}}`;
  const out = blocks.filter((b) => b.when === "always").map((b) => rule(b, ""));
  for (const [when, media] of [
    ["notMore", MEDIA_NOT_MORE],
    ["more", MEDIA_MORE],
  ] as const) {
    const inner = blocks.filter((b) => b.when === when).map((b) => rule(b, "  "));
    if (inner.length) out.push(`${media} {\n${inner.join("\n")}\n}`);
  }
  return out.join("\n");
}

/** The draft as blocks for `app/src/app.css`, after tokens.css: only the tokens it changed, as the windows draw them. */
export function themeAppCss(draft: ThemeDraft, short: number, more: ReadonlySet<string> = themeMoreTokens()): string {
  const head = `/* From the Theme Studio (RFC 0037): ${
    short === 0 ? "every pair it checks is readable" : `${short} pair(s) fall short of their ratio`
  }. */`;
  const css = themeDraftCss(draft, more);
  return css ? `${head}\n${css}\n` : "";
}

const THEME_DRAFT_ID = "elyra-theme-draft";

/** Draw `draft` in this window: one `<style>` at the end of `<head>`, after the app's CSS. */
function drawThemeDraft(draft: ThemeDraft | undefined): void {
  if (typeof document === "undefined" || !document.head) return;
  let style = document.getElementById(THEME_DRAFT_ID) as HTMLStyleElement | null;
  const css = draft ? themeDraftCss(draft) : "";
  if (!css) {
    style?.remove();
    return;
  }
  if (!style) {
    style = document.createElement("style");
    style.id = THEME_DRAFT_ID;
  }
  style.textContent = css;
  // Last, so it wins over a stylesheet that came after it.
  document.head.appendChild(style);
}

/** The selectors that apply to a look, plain and inside a more-contrast media rule or its `not`. */
const THEME_SELECTORS: Record<Exclude<ThemeLook, "all">, Record<ThemeWhen, string[]>> = {
  dark: { always: [":root", NOT_LIGHT, DARK_ONLY], more: [], notMore: [NOT_LIGHT, DARK_ONLY, ":root"] },
  light: { always: [":root", LIGHT, LIGHT_ONLY], more: [], notMore: [LIGHT, LIGHT_ONLY, ":root"] },
  "dark-more": { always: [":root", NOT_LIGHT, MORE_DARK], more: [NOT_LIGHT, ":root"], notMore: [] },
  "light-more": { always: [":root", LIGHT, MORE_LIGHT], more: [LIGHT, ":root"], notMore: [] },
};

/**
 * A look's tokens as `rules` set them: per token, the rule that applies
 * with the highest specificity, and the last of those, as the cascade
 * decides. `found` is what came before.
 */
function themeResolve(
  look: Exclude<ThemeLook, "all">,
  rules: Array<{ when: ThemeWhen; selectors: string[]; tokens: Record<string, string> }>,
  found: Map<string, { value: string; specificity: number }>,
): void {
  const applies = THEME_SELECTORS[look];
  for (const rule of rules) {
    const matching = rule.selectors.filter((x) => applies[rule.when].includes(x));
    if (!matching.length) continue;
    const specificity = Math.max(...matching.map((x) => THEME_SPECIFICITY[x] ?? 0));
    for (const [name, value] of Object.entries(rule.tokens)) {
      const before = found.get(name);
      if (!before || specificity >= before.specificity) found.set(name, { value, specificity });
    }
  }
}

/** Each `--elyra-*` token as `look` resolves it from the page's stylesheets, with the draft over it as the windows draw it. */
export function themeTokens(look: Exclude<ThemeLook, "all">, draft?: ThemeDraft): Record<string, string> {
  if (typeof document === "undefined") return {};
  const rules: Array<{ when: ThemeWhen; selectors: string[]; tokens: Record<string, string> }> = [];
  const walk = (list: CSSRuleList, when: ThemeWhen) => {
    for (const rule of Array.from(list)) {
      if ("selectorText" in rule) {
        const style = (rule as CSSStyleRule).style;
        const tokens: Record<string, string> = {};
        for (let i = 0; i < style.length; i++) {
          const name = style[i]!;
          if (name.startsWith("--elyra-")) tokens[name] = style.getPropertyValue(name).trim();
        }
        const selectors = (rule as CSSStyleRule).selectorText.split(",").map((x) => x.trim().replace(/'/g, '"'));
        if (Object.keys(tokens).length) rules.push({ when, selectors, tokens });
      } else if ("media" in rule && "cssRules" in rule && when === "always") {
        const media = themeMediaWhen(String((rule as CSSMediaRule).media.mediaText));
        if (media) walk((rule as CSSMediaRule).cssRules, media);
      }
    }
  };
  for (const sheet of Array.from(document.styleSheets)) {
    if ((sheet.ownerNode as Element | null)?.id === THEME_DRAFT_ID) continue;
    try {
      walk(sheet.cssRules, "always");
    } catch {
      // Another origin's sheet: not readable, and not the app's tokens.
    }
  }
  const found = new Map<string, { value: string; specificity: number }>();
  themeResolve(look, rules, found);
  if (draft) {
    const blocks = themeDraftBlocks(draft, themeMoreTokens());
    themeResolve(
      look,
      blocks.map((b) => ({ when: b.when, selectors: [b.selector], tokens: b.tokens })),
      found,
    );
  }
  return Object.fromEntries(Array.from(found, ([name, { value }]) => [name, value]));
}

let themeDraft: ThemeDraft = { looks: {} };

function startThemeDraft(): void {
  const initial = (globalThis as { __ELYRA_THEME_DRAFT__?: ThemeDraft }).__ELYRA_THEME_DRAFT__;
  if (initial) {
    themeDraft = initial;
    drawThemeDraft(initial);
  }
  channel<ThemeDraft>("elyra:theme-draft").subscribe((draft) => {
    if (!draft) return;
    themeDraft = draft;
    drawThemeDraft(draft);
    themeStudioRefresh?.();
  });
}

let themeStudioPanel: HTMLElement | null = null;
let themeStudioRefresh: (() => void) | null = null;

const THEME_GROUPS: Array<[string, string[]]> = [
  ["Surfaces", ["--elyra-bg", "--elyra-surface", "--elyra-raised", "--elyra-inset"]],
  ["Text", ["--elyra-text", "--elyra-muted"]],
  ["Lines", ["--elyra-border", "--elyra-focus"]],
  ["Accent", ["--elyra-accent", "--elyra-accent-soft", "--elyra-on-accent"]],
  ["Status", ["--elyra-danger", "--elyra-success", "--elyra-warning"]],
];
const THEME_SHAPE: Array<[string, number, number]> = [
  ["--elyra-radius", 0, 20],
  ["--elyra-radius-lg", 0, 28],
  ["--elyra-space", 4, 16],
  ["--elyra-font-size", 11, 18],
];

const THEME_STYLE = `
.elyra-studio-row{display:flex;align-items:center;gap:8px;padding:2px 0}
.elyra-studio-row label{flex:1;font:12px/1.4 var(--elyra-font-mono,ui-monospace,Menlo,monospace)}
.elyra-studio-row input[type=color]{width:28px;height:22px;padding:0;border:1px solid var(--elyra-border,rgba(255,255,255,.15));border-radius:4px;background:none}
.elyra-studio-row input[type=text]{width:96px;font:12px var(--elyra-font-mono,ui-monospace,monospace);background:var(--elyra-inset,#1f2030);color:inherit;border:1px solid var(--elyra-border,rgba(255,255,255,.12));border-radius:4px;padding:2px 4px}
.elyra-studio-row input[type=range]{flex:1}
.elyra-studio-row output{width:40px;text-align:right;font-variant-numeric:tabular-nums}
.elyra-studio-row.changed label::after{content:" •";color:var(--elyra-accent,#7aa2f7)}
.elyra-studio-tabs{display:flex;gap:4px;align-items:center}
.elyra-studio-tabs button[aria-pressed=true]{color:var(--elyra-text,#c0caf5);background:var(--elyra-inset,#1f2030);border-radius:4px}
.elyra-studio-check{font-size:12px;padding:2px 0}
.elyra-studio-check.short{color:var(--elyra-danger,#f7768e)}
`;

/**
 * Open the Theme Studio (RFC 0037): the design tokens, changed in every
 * window at once, each readable pair checked. Debug builds only; in a build
 * without an inspector it does nothing.
 */
export async function openThemeStudio(): Promise<void> {
  if (typeof document === "undefined" || themeStudioPanel) return;
  try {
    themeDraft = await inspectorCall<ThemeDraft>("theme");
  } catch {
    return;
  }
  closeInspector();
  if (!inspectorStyleInjected) {
    inspectorStyleInjected = true;
    const style = document.createElement("style");
    style.textContent = INSPECTOR_STYLE;
    document.head.appendChild(style);
  }
  const extra = document.createElement("style");
  extra.textContent = THEME_STYLE;
  const panel = el("aside", "elyra-inspector elyra-studio");
  panel.setAttribute("aria-label", "Theme Studio");
  panel.append(extra);
  const header = el("header");
  header.append(el("strong", "", "Theme Studio"), el("small", "", "debug build"));
  const back = el("button", "", "Inspector");
  back.type = "button";
  back.addEventListener("click", () => {
    closeThemeStudio();
    void openInspector();
  });
  const close = el("button", "elyra-inspector-close", "Close");
  close.type = "button";
  close.addEventListener("click", closeThemeStudio);
  header.append(back, close);
  const body = el("div", "elyra-inspector-body");
  panel.append(header, body);

  let base: "dark" | "light" = document.documentElement.getAttribute("data-theme") === "light" ? "light" : "dark";
  let more = document.documentElement.getAttribute("data-contrast") === "more";
  const look = (): Exclude<ThemeLook, "all"> => (more ? `${base}-more` : base);
  const editLook = (token: string): ThemeLook =>
    THEME_SHAPE.some(([t]) => t === token) || token.startsWith("--elyra-font") ? "all" : look();

  const change = async (token: string, value: string | null) => {
    try {
      themeDraft = await inspectorCall<ThemeDraft>("theme", { look: editLook(token), token, value });
      drawThemeDraft(themeDraft);
      render();
    } catch (err) {
      status.textContent = `Not taken: ${(err as Error)?.message ?? err}`;
    }
  };

  const status = el("p", "elyra-studio-check");
  status.setAttribute("role", "status");

  function render(): void {
    const tokens = themeTokens(look(), themeDraft);
    const changed = new Set([
      ...Object.keys(themeDraft.looks.all ?? {}),
      ...Object.keys(themeDraft.looks[base] ?? {}),
      ...(more ? Object.keys(themeDraft.looks[look()] ?? {}) : []),
    ]);
    body.replaceChildren();

    const [tabsBox, tabs] = section("Look");
    const row = el("div", "elyra-studio-tabs");
    for (const which of ["dark", "light"] as const) {
      const b = el("button", "", which === "dark" ? "Dark" : "Light");
      b.type = "button";
      b.setAttribute("aria-pressed", String(base === which));
      b.addEventListener("click", () => {
        base = which;
        render();
      });
      row.append(b);
    }
    const moreBox = el("label");
    const moreInput = el("input");
    moreInput.type = "checkbox";
    moreInput.checked = more;
    moreInput.addEventListener("change", () => {
      more = moreInput.checked;
      render();
    });
    moreBox.append(moreInput, document.createTextNode(" More contrast"));
    row.append(moreBox);
    tabs.append(row);
    body.append(tabsBox);

    // The checks first: what falls short is what to fix.
    const checks = themeChecks(tokens, more);
    const short = checks.filter((c) => c.ratio !== null && c.ratio < c.needs);
    const [checksBox, checksBody] = section("Readable");
    checksBody.append(
      el(
        "p",
        `elyra-studio-check${short.length ? " short" : ""}`,
        short.length
          ? `${short.length} of ${checks.length} pairs fall short`
          : `All ${checks.length} pairs are readable`,
      ),
    );
    for (const c of short) {
      const line = el(
        "p",
        "elyra-studio-check short",
        `${c.token} on ${c.on}: ${c.ratio!.toFixed(2)}:1, needs ${c.needs}:1${c.nearest ? ` — ${c.nearest} would do` : ""}`,
      );
      if (c.nearest) {
        const use = el("button", "", "Use it");
        use.type = "button";
        use.addEventListener("click", () => void change(c.token, c.nearest));
        line.append(" ", use);
      }
      checksBody.append(line);
    }
    body.append(checksBox);

    for (const [title, names] of THEME_GROUPS) {
      const [box, inner] = section(title);
      for (const name of names) {
        const r = el("div", `elyra-studio-row${changed.has(name) ? " changed" : ""}`);
        const label = el("label", "", name);
        const value = tokens[name] ?? "";
        const rgb = themeColor(value);
        const picker = el("input");
        picker.type = "color";
        picker.setAttribute("aria-label", name);
        if (rgb) picker.value = `#${rgb.map((v) => v.toString(16).padStart(2, "0")).join("")}`;
        else picker.disabled = true;
        picker.addEventListener("input", () => void change(name, picker.value));
        const text = el("input");
        text.type = "text";
        text.value = value;
        text.setAttribute("aria-label", `${name} value`);
        text.addEventListener("change", () => void change(name, text.value));
        r.append(label, picker, text);
        if (changed.has(name)) {
          const reset = el("button", "", "Reset");
          reset.type = "button";
          reset.addEventListener("click", () => void change(name, null));
          r.append(reset);
        }
        inner.append(r);
      }
      body.append(box);
    }

    const [shapeBox, shape] = section("Shape and space (every look)");
    for (const [name, min, max] of THEME_SHAPE) {
      const r = el("div", `elyra-studio-row${changed.has(name) ? " changed" : ""}`);
      const current = parseFloat(tokens[name] ?? "") || min;
      const range = el("input");
      range.type = "range";
      range.min = String(min);
      range.max = String(max);
      range.value = String(current);
      range.setAttribute("aria-label", name);
      const out = el("output", "", `${current}px`);
      range.addEventListener("input", () => {
        out.textContent = `${range.value}px`;
        void change(name, `${range.value}px`);
      });
      r.append(el("label", "", name), range, out);
      shape.append(r);
    }
    const fontRow = el("div", `elyra-studio-row${changed.has("--elyra-font") ? " changed" : ""}`);
    const font = el("input");
    font.type = "text";
    font.style.width = "100%";
    font.value = tokens["--elyra-font"] ?? "";
    font.setAttribute("aria-label", "--elyra-font");
    font.addEventListener("change", () => void change("--elyra-font", font.value));
    fontRow.append(el("label", "", "--elyra-font"), font);
    shape.append(fontRow);
    body.append(shapeBox);

    const [doneBox, done] = section("Take it with you");
    const copy = el("button", "", "Copy as CSS for app.css");
    copy.type = "button";
    copy.addEventListener("click", async () => {
      const css = themeAppCss(themeDraft, short.length);
      if (!css) {
        status.textContent = "Nothing changed yet.";
        return;
      }
      try {
        await clipboard.writeText(css);
      } catch {
        await navigator.clipboard?.writeText(css);
      }
      status.textContent = "Copied: paste it at the end of app/src/app.css.";
    });
    const resetAll = el("button", "", "Reset everything");
    resetAll.type = "button";
    resetAll.addEventListener("click", async () => {
      themeDraft = await inspectorCall<ThemeDraft>("theme", { reset: true });
      drawThemeDraft(themeDraft);
      render();
    });
    done.append(copy, document.createTextNode(" "), resetAll, status);
    body.append(doneBox);
  }

  themeStudioRefresh = render;
  render();
  document.body.append(panel);
  themeStudioPanel = panel;
  close.focus();
}

/** Close the Theme Studio. The draft stays, in every window, until the app quits. */
export function closeThemeStudio(): void {
  themeStudioPanel?.remove();
  themeStudioPanel = null;
  themeStudioRefresh = null;
}

/** This window's frame of the matrix (RFC 0034), or `null`. */
export function matrixFrame(): MatrixFrame | null {
  return ((globalThis as Record<string, unknown>).__ELYRA_FRAME__ as MatrixFrame | undefined) ?? null;
}

let stopFollowing: (() => void) | null = null;

/** The window that opened the frames tells them where it goes. */
function followingMatrix(open: boolean): void {
  stopFollowing?.();
  stopFollowing = null;
  const w = routerWindow();
  if (!open || !w || matrixFrame()) return;
  const tell = () => {
    const route = routeText();
    if (route) void inspectorCall("matrix-route", { route }).catch(() => {});
  };
  w.addEventListener("hashchange", tell);
  matrixTell = tell;
  stopFollowing = () => {
    w.removeEventListener("hashchange", tell);
    matrixTell = null;
  };
}

/** Called after a `navigate(.., { replace: true })`, which fires no hashchange. */
let matrixTell: (() => void) | null = null;

/** A frame keeps its look, whatever the app's theme code sets, and its route follows. */
function startFrame(frame: MatrixFrame): void {
  if (typeof document === "undefined") return;
  const html = document.documentElement;
  const keep = () => {
    if (frame.theme && html.getAttribute("data-theme") !== frame.theme) {
      html.setAttribute("data-theme", frame.theme);
    }
    if (frame.contrast && html.getAttribute("data-contrast") !== "more") {
      html.setAttribute("data-contrast", "more");
    }
  };
  keep();
  if (typeof MutationObserver !== "undefined") {
    new MutationObserver(keep).observe(html, { attributes: true, attributeFilter: ["data-theme", "data-contrast"] });
  }
  channel<{ route?: string }>("elyra:matrix-route").subscribe((to) => {
    const w = routerWindow();
    if (!to?.route || !w) return;
    const hash = `#${to.route.replace(/^#/, "")}`;
    if (w.location.hash !== hash) w.location.hash = hash;
  });
}

const INSPECTOR_STYLE = `
.elyra-inspector{position:fixed;top:0;left:0;bottom:0;z-index:2147483001;width:460px;max-width:100vw;display:flex;flex-direction:column;background:var(--elyra-raised,var(--surface,var(--panel,#1e2030)));color:var(--elyra-text,var(--text,#c0caf5));border-right:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.1)));box-shadow:var(--elyra-shadow,20px 0 50px rgba(0,0,0,.35));font:13px/1.45 system-ui,-apple-system,sans-serif}
.elyra-inspector header{display:flex;align-items:center;gap:8px;padding:10px 14px;border-bottom:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.08)))}
.elyra-inspector header strong{flex:1}
.elyra-inspector header small{color:var(--elyra-muted,var(--muted,#8387a2))}
.elyra-inspector button{background:none;border:0;color:var(--elyra-muted,var(--muted,#8387a2));font:inherit;font-size:12px;cursor:pointer;padding:2px 4px}
.elyra-inspector button:hover{color:var(--elyra-text,var(--text,#c0caf5))}
.elyra-inspector-simulating{padding:6px 14px;background:color-mix(in srgb,var(--elyra-warning,#e0af68) 16%,transparent);color:var(--elyra-warning,#e0af68);font-size:12px;display:flex;gap:8px;align-items:center}
.elyra-inspector-simulating span{flex:1}
.elyra-inspector-body{flex:1;overflow:auto}
.elyra-inspector section{padding:10px 14px;border-bottom:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.06)))}
.elyra-inspector h3{margin:0 0 6px;font-size:11px;letter-spacing:.06em;text-transform:uppercase;color:var(--elyra-muted,var(--muted,#8387a2))}
.elyra-inspector table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums}
.elyra-inspector td{padding:3px 6px 3px 0;vertical-align:top;border-top:1px solid var(--elyra-border,var(--border,rgba(255,255,255,.04)))}
.elyra-inspector code,.elyra-inspector pre{font:12px/1.4 var(--elyra-font-mono,ui-monospace,Menlo,monospace)}
.elyra-inspector pre{margin:0;white-space:pre-wrap;word-break:break-word;background:var(--elyra-bg,var(--bg,#16161e));padding:8px;border-radius:6px}
.elyra-inspector label{display:flex;align-items:center;gap:6px;cursor:pointer}
.elyra-inspector .muted{color:var(--elyra-muted,var(--muted,#8387a2))}
.elyra-inspector .off{color:var(--elyra-warning,#e0af68)}
.elyra-inspector .bad{color:var(--elyra-danger,#f7768e)}
.elyra-inspector .good{color:var(--elyra-success,#9ece6a)}
.elyra-inspector details summary{cursor:pointer;color:var(--elyra-muted,var(--muted,#8387a2));font-size:12px;margin-top:6px}
.elyra-inspector{animation:elyra-from-left var(--elyra-duration-slow,260ms) var(--elyra-ease,cubic-bezier(.2,0,0,1))}
@keyframes elyra-from-left{from{opacity:0;transform:translateX(-24px)}}
@media (prefers-reduced-motion:reduce){.elyra-inspector{animation:none}}
`;

let inspectorPanel: HTMLElement | null = null;
let inspectorTimer: ReturnType<typeof setInterval> | null = null;
let inspectorStyleInjected = false;

const clock = (at: number) => new Date(at).toLocaleTimeString([], { hour12: false });
const bytes = (n: number) => (n < 1024 ? `${n} B` : `${(n / 1024).toFixed(1)} KB`);

function section(title: string): [HTMLElement, HTMLElement] {
  const box = el("section");
  box.append(el("h3", "", title));
  const body = el("div");
  box.append(body);
  return [box, body];
}

function renderAbilities(body: HTMLElement, rows: InspectorAbility[], refresh: () => void): void {
  body.replaceChildren();
  if (rows.length === 0) {
    body.append(el("p", "muted", "The app declares no abilities."));
    return;
  }
  const table = el("table");
  for (const row of rows) {
    const tr = el("tr");
    const name = el("td");
    const label = el("label");
    const box = el("input");
    box.type = "checkbox";
    box.checked = !row.masked;
    box.setAttribute("aria-label", `${row.ability}: ${row.masked ? "off" : "on"}`);
    box.addEventListener("change", () => {
      void inspector.mask(row.ability, !box.checked).then(refresh, refresh);
    });
    label.append(box, el("code", "", row.ability));
    name.append(label);
    const state = el("td");
    const notes: string[] = [];
    if (row.masked) notes.push("off (simulated)");
    if (!row.granted) notes.push("not granted by the app");
    if (row.user === false) notes.push("the user lacks it");
    if (row.window === false) notes.push("not in this window");
    state.className = row.masked ? "off" : notes.length ? "muted" : "good";
    state.textContent = notes.length ? notes.join(" · ") : "on";
    tr.append(name, state);
    table.append(tr);
  }
  body.append(table);
}

function renderOffline(body: HTMLElement, state: InspectorOffline, set: (on: boolean) => void): void {
  body.replaceChildren();
  const label = el("label");
  const box = el("input");
  box.type = "checkbox";
  box.checked = state.on;
  box.setAttribute("aria-label", `Simulate offline: ${state.on ? "on" : "off"}`);
  box.addEventListener("change", () => set(box.checked));
  label.append(box, el("span", "", "Simulate offline"));
  body.append(label);
  body.append(
    el(
      "p",
      "muted",
      state.copy
        ? "Nothing reaches the server: reads come from the offline copy, writes wait in the outbox."
        : "Nothing reaches the server: without Backend::offline(), a call is an offline error.",
    ),
  );
}

/** Whether a window has limits worth a section (RFC 0016). */
function limited(scope: InspectorScope): boolean {
  return scope.denied.length > 0 || scope.abilities !== null;
}

function renderScope(body: HTMLElement, scope: InspectorScope): void {
  body.replaceChildren();
  const table = el("table");
  const line = (what: string, value: string) => {
    const tr = el("tr");
    tr.append(el("td", "muted", what), el("td", "", value));
    table.append(tr);
  };
  line("Window", scope.label ?? "");
  if (scope.denied.length) line("No", scope.denied.join(", "));
  if (scope.abilities?.only) line("Only", scope.abilities.only.join(", "));
  if (scope.abilities?.deny.length) line("Never", scope.abilities.deny.join(", "));
  body.append(table);
}

function renderPresence(body: HTMLElement, seen: InspectorPresence): void {
  body.replaceChildren();
  if (seen.channels.length === 0) {
    body.append(el("p", "muted", "No window has joined a presence channel."));
    return;
  }
  const table = el("table");
  for (const row of seen.channels) {
    const tr = el("tr");
    const name = el("td");
    name.append(el("code", "", row.channel));
    const who = row.joined
      ? row.members
          .map((m) => `${m.info?.name ?? `#${m.id}`}${m.id === seen.me ? " (you)" : ""}${m.editing ? " ✎ editing" : ""}`)
          .join(", ")
      : "not joined: offline, signed out, or refused";
    tr.append(
      name,
      el("td", row.joined ? "" : "off", who),
      el("td", "muted", row.here ? (row.windows > 1 ? `this window +${row.windows - 1}` : "this window") : `${row.windows} other window${row.windows === 1 ? "" : "s"}`),
    );
    table.append(tr);
  }
  body.append(table);
}

function renderListening(body: HTMLElement, seen: InspectorListening): void {
  body.replaceChildren();
  if (seen.channels.length === 0) {
    body.append(el("p", "muted", "No window listens to a private channel."));
    return;
  }
  const table = el("table");
  for (const row of seen.channels) {
    const tr = el("tr");
    const name = el("td");
    name.append(el("code", "", row.channel));
    tr.append(
      name,
      el("td", row.joined ? "" : "off", row.joined ? "joined" : "not joined: offline, signed out, or refused"),
      el("td", "muted", row.here ? (row.windows > 1 ? `this window +${row.windows - 1}` : "this window") : `${row.windows} other window${row.windows === 1 ? "" : "s"}`),
    );
    table.append(tr);
  }
  body.append(table);
}

function renderWindow(body: HTMLElement, seen: InspectorWindow): void {
  body.replaceChildren();
  if ("assistant" in seen) {
    body.append(el("p", "muted", "This app has no assistant."));
    return;
  }
  if (seen.note) {
    let shown = seen.note;
    try {
      shown = JSON.stringify(JSON.parse(seen.note), null, 2);
    } catch {
      // Not JSON: as it is.
    }
    body.append(el("pre", "", `<window>\n${shown}\n</window>`));
  } else {
    body.append(el("p", "muted", "No note: nothing to say, or window_context(false)."));
  }
  body.append(el("p", "muted", `Offered: ${seen.tools.join(", ") || "nothing"}`));
  const rules = el("details");
  rules.append(el("summary", "", "The rules it's given"), el("pre", "", seen.rules));
  body.append(rules);
}

function renderLive(body: HTMLElement, rows: InspectorLive[]): void {
  body.replaceChildren();
  if (rows.length === 0) {
    body.append(el("p", "muted", "No live queries in this window."));
    return;
  }
  const table = el("table");
  for (const row of rows) {
    const tr = el("tr");
    tr.append(
      el("td", "", ""),
      el("td", "muted", row.reads.length ? `reads ${row.reads.join(", ")}` : ""),
      el(
        "td",
        "muted",
        `${row.reruns ? `ran again ${row.reruns}×, ` : ""}${
          row.pushes
            ? `pushed ${row.pushes}×, ${Math.round((row.pushed_ago_ms ?? 0) / 1000)} s ago`
            : "not pushed yet"
        }`,
      ),
    );
    tr.firstElementChild!.append(el("code", "", `${row.command}(${JSON.stringify(row.arguments ?? [])})`));
    table.append(tr);
  }
  body.append(table);
}

/** @internal Exported for tests: the line under the live queries saying what the database's capture sees. */
export function captureLine(capture: InspectorCapture | null, now = Date.now()): string | null {
  if (!capture) return null;
  if (!capture.on) return "Raw SQL and other processes' writes aren't seen: Database::capture_changes() sees them.";
  if (capture.error) return `Every write seen, but the last look failed: ${capture.error}`;
  const tables = capture.tables.length ? capture.tables.join(", ") : "no tables yet";
  const ago = capture.last_look_ms === null ? "" : `, looked ${Math.max(0, Math.round((now - capture.last_look_ms) / 1000))} s ago`;
  return `Every write seen: ${tables}${ago}.`;
}

function renderCapture(body: HTMLElement, capture: InspectorCapture | null): void {
  const line = captureLine(capture);
  if (line) body.append(el("p", "muted", line));
}

function renderCalls(body: HTMLElement, rows: InspectorCall[]): void {
  body.replaceChildren();
  if (rows.length === 0) {
    body.append(el("p", "muted", "No calls yet."));
    return;
  }
  const table = el("table");
  for (const row of rows) {
    const tr = el("tr");
    const outcome = row.ability ? `${row.outcome} (${row.ability})` : row.outcome;
    tr.append(
      el("td", "muted", clock(row.at)),
      el("td", "", ""),
      el("td", row.outcome === "ok" ? "good" : "bad", outcome),
      el("td", "muted", `${row.ms} ms`),
      el("td", "muted", `${bytes(row.sent)} → ${bytes(row.received)}`),
    );
    tr.children[1].append(el("code", "", row.command));
    table.append(tr);
  }
  body.append(table);
}

/**
 * Open the inspector (RFC 0014): ⌘⌥E on macOS, Ctrl+Alt+E elsewhere, does
 * the same. In a build without one (a release, or `App::inspector(false)`)
 * it does nothing.
 */
export async function openInspector(): Promise<void> {
  if (typeof document === "undefined" || inspectorPanel) return;
  let first: InspectorAbility[];
  try {
    first = await inspector.abilities();
  } catch {
    return;
  }
  if (inspectorPanel) return;
  if (!inspectorStyleInjected) {
    inspectorStyleInjected = true;
    const style = document.createElement("style");
    style.textContent = INSPECTOR_STYLE;
    document.head.appendChild(style);
  }
  const panel = el("aside", "elyra-inspector");
  panel.setAttribute("aria-label", "Elyra Inspector");
  const header = el("header");
  header.append(el("strong", "", "Elyra Inspector"), el("small", "", "debug build"));
  // The design tokens, tried in every window (RFC 0037).
  const themeButton = el("button", "elyra-inspector-theme", "Theme");
  themeButton.type = "button";
  themeButton.title = "Change the design tokens, with their contrast checked";
  themeButton.addEventListener("click", () => void openThemeStudio());
  header.append(themeButton);
  // Point at part of the window for a coding agent (RFC 0035).
  const point = el("button", "elyra-inspector-point", "Point");
  point.type = "button";
  point.title = "Point at part of this window and say what to change (⌘⌥-drag)";
  point.addEventListener("click", () => {
    closeInspector();
    void startPointing();
  });
  header.append(point);
  // The screen in several states at once (RFC 0034), from a window that isn't a frame.
  if (!matrixFrame()) {
    const matrix = el("button", "elyra-inspector-matrix", "Matrix");
    matrix.type = "button";
    matrix.title = "This screen in several states at once (⌘⌥⇧E)";
    matrix.addEventListener("click", () => void inspector.matrix().catch(() => {}));
    header.append(matrix);
  }
  const close = el("button", "elyra-inspector-close", "Close");
  close.type = "button";
  close.addEventListener("click", closeInspector);
  header.append(close);

  const simulating = el("div", "elyra-inspector-simulating");
  simulating.setAttribute("role", "status");
  const body = el("div", "elyra-inspector-body");
  const [offlineBox, offlineBody] = section("Network");
  const [scopeBox, scopeBody] = section("This window");
  // Only in a window with limits (RFC 0016).
  scopeBox.hidden = true;
  const [abilitiesBox, abilitiesBody] = section("Abilities");
  const [windowBox, windowBody] = section("Window, as the assistant sees it");
  const [liveBox, liveBody] = section("Live queries");
  const [presenceBox, presenceBody] = section("Presence");
  // Only in an app with presence.
  presenceBox.hidden = true;
  const [listeningBox, listeningBody] = section("Listening");
  // Only in an app that listens to private channels.
  listeningBox.hidden = true;
  const [callsBox, callsBody] = section("Calls");
  // A backend to unplug: the switch comes first.
  offlineBox.hidden = true;
  body.append(offlineBox, scopeBox, abilitiesBox, windowBox, liveBox, presenceBox, listeningBox, callsBox);
  panel.append(header, simulating, body);

  // What's simulated, in one line: offline, and the abilities taken away.
  let masked: string[] = [];
  let unplugged = false;
  const showSimulating = () => {
    const what = [...(unplugged ? ["offline"] : []), ...masked.map((a) => `−${a}`)];
    simulating.hidden = what.length === 0;
    simulating.replaceChildren();
    if (what.length) {
      const clear = el("button", "", "Stop simulating");
      clear.type = "button";
      const off = masked;
      clear.addEventListener("click", () => {
        void Promise.all([
          ...off.map((a) => inspector.mask(a, false)),
          ...(unplugged ? [inspector.offline(false)] : []),
        ]).then(refresh, refresh);
      });
      simulating.append(el("span", "", `Simulating: ${what.join(" ")}`), clear);
    }
  };
  const showAbilities = (rows: InspectorAbility[]) => {
    renderAbilities(abilitiesBody, rows, refresh);
    masked = rows.filter((r) => r.masked).map((r) => r.ability);
    showSimulating();
  };
  const showOffline = (state: InspectorOffline) => {
    offlineBox.hidden = !state.backend;
    unplugged = state.on;
    renderOffline(offlineBody, state, (on) => void inspector.offline(on).then(refresh, refresh));
    showSimulating();
  };
  // A switch being used isn't redrawn under the pointer: the switches
  // redraw when they change, the rest each second.
  let shownAbilities = "";
  let shownOffline = "";
  function refresh(): void {
    void inspector.abilities().then((rows) => {
      const now = JSON.stringify(rows);
      if (now !== shownAbilities) {
        shownAbilities = now;
        showAbilities(rows);
      }
    }, () => {});
    // An app older than the switch has no `offline`: no section.
    void inspector.offline().then((state) => {
      const now = JSON.stringify(state);
      if (now !== shownOffline) {
        shownOffline = now;
        showOffline(state);
      }
    }, () => {});
    // An app older than RFC 0016 has no route: no section.
    void inspector.scope().then((scope) => {
      scopeBox.hidden = !limited(scope);
      if (limited(scope)) renderScope(scopeBody, scope);
    }, () => {});
    void inspector.window().then((seen) => renderWindow(windowBody, seen), () => {});
    void inspector.live().then((rows) => {
      renderLive(liveBody, rows);
      // An app older than RFC 0043 has no route: no line.
      void inspector.capture().then((capture) => renderCapture(liveBody, capture), () => {});
    }, () => {});
    // An app older than presence has no route: no section.
    void inspector.presence().then((seen) => {
      presenceBox.hidden = !seen.enabled;
      if (seen.enabled) renderPresence(presenceBody, seen);
    }, () => {});
    // An app older than RFC 0023 has no route: no section.
    void inspector.listening().then((seen) => {
      listeningBox.hidden = !seen.enabled;
      if (seen.enabled) renderListening(listeningBody, seen);
    }, () => {});
    void inspector.calls().then((rows) => renderCalls(callsBody, rows), () => {});
  }

  shownAbilities = JSON.stringify(first);
  showAbilities(first);
  document.body.appendChild(panel);
  inspectorPanel = panel;
  refresh();
  inspectorTimer = setInterval(refresh, 1000);
  close.focus();
}

/** Close the inspector. The mask stays until the app quits. */
export function closeInspector(): void {
  if (inspectorTimer) clearInterval(inspectorTimer);
  inspectorTimer = null;
  inspectorPanel?.remove();
  inspectorPanel = null;
}

/**
 * ⌘⌥E (Ctrl+Alt+E), and with Shift the matrix (RFC 0034): the key's code,
 * since Option changes the letter on a Mac; an event made by a script (a
 * coding agent's press) has only the key.
 */
function isInspectorKey(e: KeyboardEvent, shift: boolean): boolean {
  const isE = e.code ? e.code === "KeyE" : e.key?.toLowerCase() === "e";
  return e.altKey && (e.metaKey || e.ctrlKey) && e.shiftKey === shift && isE;
}

if (typeof document !== "undefined") {
  document.addEventListener("keydown", (e) => {
    if (isInspectorKey(e, true)) {
      e.preventDefault();
      // A frame opens none of its own: the window it came from has them.
      if (!matrixFrame()) void inspector.matrix().catch(() => {});
      return;
    }
    if (!isInspectorKey(e, false)) return;
    e.preventDefault();
    if (inspectorPanel) closeInspector();
    else void openInspector();
  });
  const frame = matrixFrame();
  if (frame) startFrame(frame);
  // The Theme Studio's draft (RFC 0037), in a debug build: the agent
  // script (RFC 0026) is there before any page script, only then.
  if ((globalThis as { __elyraAgent?: unknown }).__elyraAgent) startThemeDraft();
  // `rata dev --matrix`: the first window opens the frames once it's up.
  if ((globalThis as Record<string, unknown>).__ELYRA_MATRIX_AT_START__ && !frame) {
    delete (globalThis as Record<string, unknown>).__ELYRA_MATRIX_AT_START__;
    const open = () => setTimeout(() => void inspector.matrix().catch(() => {}), 300);
    if (document.readyState === "complete") open();
    else window.addEventListener("load", open, { once: true });
  }
}
