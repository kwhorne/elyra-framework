# Security

Elyra apps are a **webview with native capabilities**. Anything that executes in
the page — your code, a dependency, injected content — can reach the IPC surface.
This page describes what that surface is and the four mechanisms that gate it.

## The IPC surface

Everything lives under `elyra://localhost`:

| Route | What it does | Capability |
|---|---|---|
| `/__cmd/<name>` | invoke a `#[command]` | `Commands` (+ the command's own ability) |
| `/__events` | long-poll the event bus | always available |
| `/__about`, `/__cancel`, `/__deeplink/initial` | metadata, cancel, launch URL | always available |
| `/__i18n`, `/__i18n/locale` | the translation catalog, switching locale | always available |
| `/__window/*` | minimize / close / resize / title | `Window` |
| `/__store/*` | read + write `settings.json` | `Store`, `StoreClear` |
| `/__views/*` | a list's saved views, on the server or in `settings.json` (RFC 0076); a read-only window lists them | `Store` |
| `/__cache/*` | the in-process cache | `Cache`, `CacheFlush` |
| `/__storage/*` | files inside the storage disk | `StorageRead`, `StorageWrite`, `StorageDelete` |
| `/__queue/push` | enqueue a background job | `Queue` |
| `/__sidecar/*` | spawn / write / kill child processes | `Sidecar` (+ program allowlist) |
| `/__sys/*` | dialogs, clipboard, notifications, `shell.open`, paths | `System` |
| `/__autostart/*` | launch at login | `Autostart` |
| `/__update/*` | check / install an update, restart into it | `Updater`, `UpdaterInstall` (install, restart) |

## 1. The IPC token

Every `/__*` request must carry `x-elyra-token`. The shell generates a random
256-bit token per launch and injects it into the webview *before any page script
runs* (`globalThis.__ELYRA__.token`); `@elyra/runtime` attaches it automatically.
A document the app never loaded — a remote iframe, a page fetched cross-origin —
doesn't have it and gets `403` (`ForbiddenError` on the frontend).

## 2. Origin isolation

A production build sends **no** `Access-Control-Allow-*` headers, so a foreign
origin can't read an IPC response. CORS is only added under `rata dev`, and only
for the exact `ELYRA_DEV_URL` origin.

**The webview stays on the app's page.** The token is handed to whatever
page the webview loads, so no other page may load there:

- **`ELYRA_DEV_URL` is read by debug builds only.** A release build ignores
  it (and says so once on stderr), so an installed app can't be started
  with an environment variable that points its webview, and the token, at
  another page.
- **Navigation** is allowed to the app's own origin (`elyra://localhost`,
  `http://elyra.localhost` on Windows), to the dev server's exact origin
  under `rata dev`, and to `about:blank`. A link to anywhere else (an
  `<a href>`, a script setting `location`) doesn't load in the webview: it's
  handed to the OS, as `shell.open` would hand it, when the policy allows
  its scheme (`http`, `https`, `mailto`, and what `App::allow_open_schemes`
  adds; never `file:`), and dropped otherwise. Without the `system` feature,
  nothing opens it.
- **New windows** (`window.open`, `target="_blank"`) are never webviews of
  their own: the same rule, handed to the OS or dropped. The app opens its
  own windows from Rust, with [`Windows::open`](windows.md#opening-windows-at-runtime).

## 3. Capabilities

Everyday routes are granted by default; destructive ones are opt-in:

```rust
use elyra::security::Capability;

App::new()
    .allow_frontend(Capability::UpdaterInstall) // enable the update toast's install button
    .allow_frontend(Capability::StorageDelete)
    .deny_frontend(Capability::Store)           // keep settings Rust-only
```

Opt-in by default-deny: `StoreClear`, `CacheFlush`, `StorageDelete`,
`UpdaterInstall`, `Microphone`, which `App::microphone(why)` grants, and
`Diagnostics`, which `App::diagnostics()` grants. `UpdaterInstall`,
`Updater`, `Sidecar`, `Assistant` and `Diagnostics` (10 a minute) are
additionally rate-limited per window, and so is `Microphone`'s
`/__mic/transcribe` (20 a minute): starting, stopping and cancelling never
are, so the microphone can always be turned off.

## 4. Per-command abilities

`Capability::Commands` is a single grant covering all of `/__cmd/*`, so one XSS
reaches *every* command an app registers. An ability takes a command back out of
that blanket grant — Laravel's `Gate`/`Policy` idea, resolved at the IPC edge:

```rust
#[command(can = "posts.delete")]
async fn delete_post(ctx: Ctx, id: i64) -> elyra::Result<()> { /* … */ }
```

```rust
App::new()
    .allow_ability("posts.delete")              // one ability
    .allow_abilities(["posts.create", "posts.update"])
    .allow_ability("billing.*")                 // a whole namespace
```

- **Deny by default.** Until the app grants it, `delete_post` answers `403` with
  `x-elyra-error-kind: forbidden` and names the missing ability.
- **Opt-in per command.** A command with no `can = ..` is unchanged: the blanket
  `Commands` grant is enough, so existing apps need no edits.
- **The webview only.** Rust-side dispatch — a provider, a queue job, `TestApp` —
  is never gated by an ability, the same way `Sidecar::spawn` stays open while
  frontend spawn is allowlisted.
- **Grants may end in `*`** to cover a namespace; a bare `"*"` grants everything,
  which turns the declarations into documentation rather than a boundary.

With a Laravel backend and `Backend::abilities()` ([RFC 0010](proposals/0010-laravel-abilities.md)),
the signed-in user must have the ability too, by Laravel's list: the app's
grant says what its webview may reach at all, the user's list narrows it.
A command the user lacks answers kind `denied` (as Laravel's `403` does),
before any request, and isn't queued offline. Signed out, the user has none.
Laravel still authorizes every request; this keeps the desktop from
offering, or queueing, what it would refuse.

Declaring an ability is worth it for anything a hostile script would want and a
normal session rarely needs: deletion, billing, key rotation, anything that
spends money or leaves the machine.

## 5. Per-window limits

A window can be given less than the app grants
([RFC 0016](proposals/0016-window-capabilities.md)):

```rust
WindowConfig::new("preview")
    .only_abilities(["invoices.view"])
    .deny(Capability::Assistant)
```

- **Known by its handler.** Each window's webview has its own protocol
  handler, and the shell takes the window's limits from it. Nothing the
  page sends (a header, a cookie) changes which window it is.
- **Checked at the gate.** A capability the window doesn't have is
  `forbidden` ("not granted to this window"), before its rate limit
  counts the call. An ability it doesn't allow is `denied`, as for a user
  without it; live subscriptions are checked the same way.
- **Narrowing only.** The app's grant comes first and the user's
  abilities after; a window's limits can only take away.
- **The assistant** in a narrowed window is offered only what it allows,
  and each call is checked again.
- **A client id belongs to one window.** `x-elyra-client-id` names a
  document's event queue. The shell gives each id to the first window
  that uses it, and refuses it from any other, so a page can't read
  another window's events, open live queries in its name, or answer its
  assistant's questions.
- **Not covered:** an `emit` still reaches every window (use `emit_to` for
  data one window should see), and a command called from a narrowed
  window may open a window with fewer limits.

## Content-Security-Policy

[`DEFAULT_CSP`](https://docs.rs/elyra/latest/elyra/security/constant.DEFAULT_CSP.html)
is served with every HTML response: `default-src 'self' elyra:`, no `object-src`,
no framing. Widen it with `App::csp(..)`; `App::csp_disabled()` turns it off (only
while debugging a policy problem).

## Dangerous operations

* **`sidecar.spawn` is deny-by-default.** Name the programs your app ships with:
  `App::sidecar_allow("ffmpeg")`. Rust-side `Sidecar::spawn` is unrestricted.
* **`shell.openExternal` is scheme-gated.** `http`, `https`, `mailto` (widen with
  `App::allow_open_schemes`); `file:` URLs, relative or missing paths, and
  anything executable are refused. `App::deny_open_paths()` blocks paths entirely.
* **Request bodies are bounded.** 16 MiB by default (`App::max_request_body`), and
  MessagePack nesting deeper than 64 levels is refused before it reaches serde.
* **Files come from the user, not the page.** A command that reads or writes a
  file the frontend names should take an `elyra::files::ChosenFile`, not a
  `String`. It decodes only from a grant the shell made when the user picked
  the file in a dialog or dropped it, so a compromised page can't make the app
  read `~/.ssh` or overwrite a file the user didn't choose
  ([a file the user chose](system.md#a-file-the-user-chose)).

## AI agents (MCP)

An app that calls `App::mcp(..)` lets an AI agent call the commands whose
abilities it grants ([RFC 0003](proposals/0003-mcp-server.md)) — a grant
separate from the frontend's, and empty by default.

* **No network listener.** The agent's client launches `myapp --mcp`, which
  talks MCP on stdio. While the app runs, that shim reaches it over a private
  local endpoint: a `0600` Unix socket, or on Windows a loopback port.
* **The endpoint checks a per-install token without sending it.** Both sides
  prove they hold it with an HMAC over fresh nonces, the server first. A
  process that can't read the token file can't call a tool, and one that
  takes the socket path or a port first never learns the token or sees the
  agent's calls — the shim then runs the app headless instead.
* **What can't be undone waits for the user.** A tool whose ability
  `Mcp::confirm` names runs only after the user accepts in the MCP client
  (elicitation); a client that can't ask gets an error, never a silent run.
  The round trip's `requestState` is HMAC-signed, bound to the tool, the
  arguments and the client, short-lived, and good for one run.
* **Calls go through the middleware**, with `CommandRequest::origin` set to
  `Origin::Agent { client }`.
* **Rate limited and visible.** Each tool takes 60 calls a minute by default
  (`Mcp::rate_limit`), and every call is logged, dispatched as `AgentCalled`
  and shown on the `elyra:mcp` channel — see [AI agents](mcp.md).

## The app's assistant

An app that calls `App::assistant(..)` gives each window an assistant whose
tools are the commands the assistant's grant covers
([RFC 0011](proposals/0011-in-app-assistant.md)). The window reaches it on
`/__assistant/*` (`Capability::Assistant`, 60 calls a minute).

* **The user's rights bound it.** With `Backend::abilities()`, a tool is
  offered only when the signed-in user has its ability, and checked again
  when it's called, so a sign-out or a role change mid-turn stops the next
  call. Signed out, it has no tools. Unlike an MCP agent, it never has more
  than the user.
* **What can't be undone waits for the user, in the app.** A tool whose
  ability `Assistant::confirm` names sends a question to its window and runs
  only after `/__assistant/confirm` accepts it. The id is random, single-use,
  for that window only, and expires after five minutes. The model has no
  tool for it.
* **Prompt injection is expected.** A customer's notes can ask the model to
  delete everything. The call is still held to the user's abilities, to
  `confirm` and to the rate limit, so put everything destructive behind
  `confirm`. The system prompt tells the model that tool results are data.
* **Data leaves the machine.** Tool results go to the model provider. Keep
  commands whose data mustn't leave out of the grant. Each turn also sends
  a note of the window ([RFC 0013](proposals/0013-assistant-sees-the-window.md)):
  its route, and its live queries' commands and arguments, only for
  commands the user is offered, never their rows.
  `Assistant::window_context(false)` turns it off.
* **Calls go through the middleware** with `Origin::Assistant`, and are
  logged and dispatched as `AgentCalled` with `client: "assistant"`, without
  their arguments.

## A Laravel backend

With the `backend` feature ([guide](backend.md)), the user's Sanctum token
lives in the OS keychain only. The webview signs in and out through
`/__auth/*` (`Capability::Auth`) and never sees the token. `Http` refuses
plain HTTP except to loopback, follows no redirect away from HTTPS, and drops
`Authorization` on a redirect to another host. Its logs never carry a query,
a body or a header.

Broadcasting ([RFC 0006](proposals/0006-laravel-broadcasting.md)) is `wss`
only, except to loopback. The app subscribes only to the channels it follows,
and the backend authorizes each private one for the signed-in user, so the
Pusher secret never leaves the server. An event's payload is untrusted data:
re-running a live query doesn't read it, and the frontend gets it as JSON.

Working offline ([RFC 0007](proposals/0007-offline-and-sync.md)) keeps the
last answer to each read in the app's database, the same place as the app's
own data. It's per user and per server, with the server, the user and the
URL stored as hashes, kept only while signed in, and cleared when the user
signs out or someone else signs in. Signed in to several servers
([RFC 0022](proposals/0022-multiple-servers.md)), a server's copy never
answers another's requests, and signing out of one clears its copy alone. `.no_offline()` keeps a request out of it. An app whose data needs
encrypting at rest gives `App::database` an encrypted SQLite.

Writes marked `.queue_offline()` wait in the outbox, in the same database. A
kept write holds its method, path, body, its own headers and its
`Idempotency-Key`, but never the token: it's sent with the one in the
keychain at the time, as the same user, to the server it was kept for (its
origin is kept with it) and with that server's token, never another's. A repeated key lets the server answer
from its record instead of making the write twice.

Notifications ([RFC 0008](proposals/0008-laravel-notifications.md)) arrive
on the signed-in user's own private channel, with the `id` from `/api/user`,
and the server's channel rule decides who hears it. Their text shows in the
OS's notification center, and maybe on a locked screen:
`.notification_previews(false)` shows only "New notification". A click opens
only a path in the app, through its router, never a full URL, so a
notification's data can't open a page the app didn't choose. Signing out
clears the list, its copy and the badge. The page reaches the notifications
through `/__auth/notifications*` (`Capability::Auth`): it can read them and
mark them read, nothing else.

Presence ([RFC 0015](proposals/0015-presence.md)) joins only the channels
`Backend::presence(..)` lists: a page asking for any other name through
`/__presence/*` (`Capability::Presence`) is refused before anything is
sent, so it can't use the connection to probe channel names. Laravel's
channel rule decides who may join and what each member shows; the app
never sends a member's info itself. Everyone in a channel sees that info,
so the rule should return a name and an avatar, nothing more. A window
that closes leaves what it joined; signed out, offline or unplugged by the
inspector, nothing is joined and nobody is shown.

Private channels a window listens to ([RFC 0023](proposals/0023-window-channels.md))
follow the same rules: only names `Backend::listen(..)` covers, through
`/__listen/*` (`Capability::Listen`), are subscribed, each authorized by
the backend's broadcasting auth as the signed-in user, as a private follow
is. Laravel's channel rule decides who may listen; a refusal leaves the
channel unjoined. A channel's events reach only the windows listening to
it, and they're the server's data, untrusted like any input.

The microphone ([RFC 0032](proposals/0032-microphone.md)) is recorded by
the shell, not the page, and only after `App::microphone(why)`: without it
`/__mic/*` is refused. One recording runs at a time, owned by the window
that started it (by the client id that window claimed), and only that
window can stop or cancel it. It ends when that window closes, and at its
longest (300 seconds). The page gets the recording as a `ChosenFile`, never
the samples or a path it could change, and `/__mic/transcribe` sends only a
file granted this run to be read (opened, dropped or recorded). Transcription goes through the server with the
user's token (`Backend::transcription()`); the key stays in Laravel.

The diagnostics ([RFC 0033](proposals/0033-diagnostics.md)) are made only
after `App::diagnostics()`: without it `/__diagnostics/*` is refused. The
framework never sends them: the file is written where the user chose in the
save dialog, or the text is handed to the page that asked. Every log record
is redacted before it's written anywhere (bearer tokens, `Authorization`
headers, `token`/`password`/`secret`/`signature`/`api_key` values, a signed
URL's query, a URL's password, an `sk-…` provider key), and the file holds no records, no outbox payloads, nothing
from the clipboard or the window, a page's path without its query, `~` for
the home folder, and not who the user is. The page's errors reach the shell
through `/__page-error`, token-gated like every native route but needing no
capability; the runtime sends at most 20 a minute, and the shell takes no
more than that from a window, so a script calling the route itself can't
fill the log.

Files ([RFC 0009](proposals/0009-files.md)) go to and from the backend as the
user chose them: an upload sends a `ChosenFile` from a dialog or a drop, and
a download writes only where the user chose to save, or a new file in a
folder they chose or their Downloads folder. A server's file name is cleaned
before it's used (no folders, no leading dot, no device names) and never
replaces a file. Downloads are marked as from the internet, quarantine on
macOS and the Mark of the Web on Windows, and the framework never opens
them. A signed URL (`Backend::download_url`) is fetched without the token,
and a redirect to another host drops it as always. Logs never carry a
file's name.

## Secrets

Don't put tokens in `Store` (plain JSON on disk) — use
[`Secrets`](https://docs.rs/elyra/latest/elyra/secrets/index.html) (feature
`secrets`), which stores them in the OS keychain. Never ship an AI provider key
inside a distributed binary; proxy through your own backend.

## Updates

The updater verifies an ed25519 signature over the downloaded artifact against the
key compiled into your app, requires **HTTPS** for the manifest and the artifact
(loopback excepted), streams to disk with a size cap, and on macOS additionally
verifies the code signature and bundle identity before swapping the `.app`.
Keep your signing key offline; a compromised release server still can't ship a
malicious update, but it can withhold one.

From the backend ([RFC 0024](proposals/0024-backend-updates.md)), the
manifest is asked of the signed-in user's server with their token, and the
artifact is downloaded only from that server's origin: a `url` anywhere else
is refused, so the token is never sent elsewhere. With `.developer_id(team,
bundle_id)` the expanded bundle must pass `codesign --verify --strict --deep`
and Apple's Developer ID requirement for that team and identifier, after the
download's SHA-256 matched; nothing unverified is moved into place.

## The inspector

The developer's [inspector](inspector.md) (RFC 0014) lists the app's
abilities, the window note and the calls, and can turn abilities off. It
is compiled out of release builds: there are no `/__inspector/*` routes,
and its mask masks nothing, whatever the environment says. In a debug
build its routes need the IPC token like the others, and the mask only
takes abilities away, so a script that reached it could only make the app
refuse more. The call log keeps names, outcomes, timings and sizes, never
arguments or results.

A debug build also opens a **dev endpoint** for the coding agent working on
the app (RFC 0026, [`rata mcp dev`](ai-agents.md#the-running-app)): it reads
the windows as accessibility snapshots, takes their pictures, and clicks and
types in them, as the developer would in their own build. It's a `0600`
socket in the app's own folder (loopback on Windows) with the same
challenge-response on the per-install token as the MCP endpoint, under its
own greeting, so neither takes the other's clients. Snapshots and pictures
aren't written anywhere, and a password field's value is masked. A release
build has none of it: the endpoint isn't compiled, and the pages carry no
agent script (a release-build test checks).

## Release checklist

1. Only the capabilities you actually use are granted.
2. `sidecar_allow` lists exactly the programs you ship.
3. CSP is on (or consciously widened) and the app loads no remote code.
4. Tokens/credentials go through `Secrets`, not `Store`.
5. Command input is validated (`elyra::validation`) — the frontend is untrusted.
   A window that shows content the app didn't write is narrowed to what it needs
   (`WindowConfig::only_abilities`, `deny`).
6. `rata bundle` output is signed/notarized by your release pipeline.
7. It's a release build (`rata build`): the inspector isn't in it, and
   `ELYRA_DEV_URL` can't point its webview anywhere else.

## Reporting

See [SECURITY.md](../SECURITY.md) for how to report a vulnerability.
