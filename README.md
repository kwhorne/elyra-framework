# Elyra Framework

[![CI](https://github.com/kwhorne/elyra-framework/actions/workflows/ci.yml/badge.svg)](https://github.com/kwhorne/elyra-framework/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](#license)

A Rust + Svelte 5 framework for hyper-responsive desktop apps. Laravel's
ergonomics — container, providers, middleware, a typed bridge — but **compiled,
binary, and without runtime overhead**.

The CLI is **Ratatosk** (`rata`): the squirrel that runs messages up and down
Yggdrasil, between the Rust root and the Svelte crown.

> 📚 **Documentation: [elyracode.com/framework](https://elyracode.com/framework)**
> (source in [`docs/`](docs/README.md)). This page is just a landing page.

## Highlights

- **Binary IPC** — MessagePack over an `elyra://localhost` custom protocol; no
  JSON in the hot path. ([wire format](docs/wire-format.md))
- **`#[command] async fn`** dispatched through a [middleware](docs/middleware.md)
  pipeline, with a [container](docs/container-and-providers.md) and
  [providers](docs/container-and-providers.md); every configuration problem
  reported at once, before anything starts ([`App::problems()`](docs/configuration.md#the-apps-configuration-checked-at-start)).
- **`EventBus` + `channel()`** — Rust→frontend push, batched per flush over a
  long-poll; the UI thread never blocks. ([events](docs/events.md))
- **Typed bridge** — `rata codegen` turns specta types into TS + a typed
  `api.*` facade, with each command's doc comment and ability as its JSDoc;
  in Rust a command is still a function, `name::run`. ([codegen](docs/codegen.md))
- **Windows, tray, updater** — [multi-window](docs/windows.md),
  [system tray](docs/tray.md), and an [ed25519-verified updater](docs/updater.md).
- **Desktop components** — [`@elyra/ui`](docs/ui.md): Svelte 5 buttons, menus,
  forms, selects, tables, dialogs, tabs and the window's shell, on one set of
  design tokens (motion that stops for a user who asked for less, and more
  contrast for one who asked for more), keyboard-first, and aware of the app: a `Table` over a live
  query, a `Form` that puts Laravel's `422` under each field, `can="…"` from
  the user's abilities. `rata make:ui` copies one in to change. Plus the
  runtime's themed [About dialog](docs/about.md),
  [auto-update toast](docs/updater.md), and [dialogs / toasts / ⌘K palette /
  context menu](docs/components.md).
- **Desktop APIs** — native [dialogs, shell-open, clipboard, notifications](docs/system.md),
  [the files the user chose](docs/system.md#a-file-the-user-chose) (a dialog's
  or a drop's, granted so a command can't be handed any other path),
  [window control + file drop](docs/windows.md), [global shortcuts](docs/shortcuts.md),
  [app menu](docs/menu.md), a [settings store](docs/store.md),
  [autostart](docs/autostart.md), and [sidecar processes](docs/sidecar.md).
- **Data** — one [`Database`](docs/database.md) over SQLite/MySQL/Postgres,
  [`rata migrate`](docs/migrations.md), and [`#[derive(Model)]`](docs/models.md)
  Active Record with a query builder and relations.
- **Live queries** — [`#[command(live)]`](docs/live-queries.md): the frontend
  subscribes, Elyra records what the command read and re-runs it when a write
  changes it, and every window watching gets the new result — no polling, no
  reload after save.
- **Resources** — [`rata make:resource Customer --generate …`](docs/resources.md)
  writes the vertical slice: a searchable, paged list, a validated form and a
  detail view in Svelte, the ability-gated commands behind them, tests, and the
  model, migration and seeder.
- **A Laravel backend** — [the desktop half of a Laravel app](docs/backend.md):
  Sanctum sign-in with the token in the keychain, the API's `422`s in your
  forms, its broadcasting into the open windows, working offline, with
  writes that wait in an outbox and are sent once, its notifications in
  the OS, counted on the app's icon, and [files](docs/backend.md#files):
  uploads streamed from disk, downloads streamed to it, with progress, and
  queued offline, and [what each user may do](docs/backend.md#what-the-user-may-do),
  from Laravel's permissions (`backend` feature).
- **Every app an MCP server** — [AI agents](docs/mcp.md) call the commands you
  grant as typed tools, inside the open app or headless, with confirmation in
  the client.
- **An assistant in the app** — [the app's assistant](docs/assistant.md): its
  commands as Claude's tools, held to the signed-in user's abilities, asking
  in the app before what can't be undone, and reaching Claude through Laravel
  so no key ships in the app. In [code mode](docs/assistant.md#code-mode)
  Claude writes a loop that calls the commands from Anthropic's sandbox.
- **Agents that know the framework** — [`rata ai:install`](docs/ai-agents.md)
  gives coding agents the framework's guidelines and skills, and `rata mcp dev`
  answers with the app's commands, models, schema, log and the guides, and
  [sees the running debug build](docs/ai-agents.md#the-running-app): its
  windows as accessibility snapshots, their pictures, clicks and typing —
  Laravel Boost for the Rust side, with a Composer package for the Laravel half.
- **AI SDK** — a Laravel-inspired [`elyra::ai`](docs/ai.md): agents, tools,
  structured output, images, and embeddings over Anthropic + OpenAI (`ai` feature).
- **Shared facades** — [`Cache`](docs/cache.md), [`Storage`](docs/storage.md), and
  [`Queue`](docs/queue.md) with the same surface as the Askr/Laravel side, over
  local backends — one ecosystem, two worlds.
- **Hardened IPC** — a per-run token, origin-scoped CORS, a
  [capability model](docs/security.md) with deny-by-default sidecar spawn, a
  default CSP, and bounded request bodies.
- **Laravel ergonomics** — [`Log`](docs/logging.md), [`Config`](docs/configuration.md),
  [`Secrets`](docs/secrets.md), [`TestApp`](docs/testing.md), a
  [schema builder](docs/migrations.md) + seeders, and Eloquent-style
  pagination / aggregates / joins / soft deletes / transactions.

## Layout

```
elyra-framework/
├── framework/   # elyra          — App, Container/Ctx, Command, events, shell (tao+wry)
├── macros/      # elyra-macros   — #[command] and #[derive(Model)]
├── database/    # elyra-db       — Database, migrations, models (GUI-free)
├── ai/          # elyra-ai       — agents, tools, structured output over Anthropic + OpenAI
├── substrate/   # substrate-core — the Cache / Storage / Queue contracts
├── ratatosk/    # ratatosk       — the `rata` CLI
├── runtime/     # @elyra/runtime — invoke(), channel(), generated api.*
├── ui/          # @elyra/ui      — Svelte 5 components and the design tokens
├── laravel/     # elyracode/elyra-backend — the Laravel half: token routes, outbox, abilities, Boost
└── example/     # elyra-example  — the demo app / DX benchmark
```

## Quick start

```bash
rata new myapp                 # scaffold (see docs/getting-started.md)
cd myapp
(cd app && npm install && npm run build)
rata codegen                   # generate typed bindings
cargo run                      # launch
```

Or run the bundled demo from this repo — no npm needed (serves a built-in
fallback page):

```bash
cargo run -p elyra-example
```

## A command, end to end

```rust
use elyra::{command, commands, App, Ctx};

#[command]
async fn greet(_ctx: Ctx, name: String) -> String {
    format!("Hello, {name}!")
}

fn main() -> elyra::Result<()> {
    App::new()
        .commands(commands![greet])
        .assets(elyra::asset_resolver::<Assets>())
        .run()
}
```

```ts
import { api } from "./bindings";              // generated by `rata codegen`
const greeting = await api.greet("World");     // (name: string) => Promise<string>
```

## Cargo features (`elyra` crate)

| Feature | Enables |
|---|---|
| `gui` (default) | the window: tao, wry and the system webview; off for a [command-line twin](docs/architecture.md#without-a-window) |
| `database` | `Database`, `#[derive(Model)]`, migrations, `App::database` |
| `ai` | [`elyra::ai`](docs/ai.md) — agents, tools, structured output, images, embeddings |
| `tray` | `App::tray`, the system tray |
| `updater` | the `updater` module (ed25519) |
| `system` | native dialogs, shell-open, clipboard, notifications, paths |
| `shortcuts` | OS-level global keyboard shortcuts |
| `autostart` | [launching the app at login](docs/autostart.md) |
| `secrets` | `Secrets` — tokens in the OS keychain |
| `http` | [`Http`](docs/http.md) — an HTTP client, Laravel's facade |
| `backend` | [`Backend`, `Auth`](docs/backend.md) — a Laravel API, Sanctum sign-in (enables `http`, `secrets`) |
| `microphone` | [`App::microphone`](docs/microphone.md) — record in the shell, transcribe through the server |
| `sidecar` | [sidecar processes](docs/sidecar.md) the app starts and manages |

```toml
elyra = { git = "https://github.com/kwhorne/elyra-framework", tag = "v0.79.3", features = ["database", "tray", "updater", "system", "shortcuts", "secrets"] }
```

## Status

**v0.79.3** — **notifications on Linux, on a fixed D-Bus**: `zbus` and
`zvariant` past three security advisories (see the
[changelog](CHANGELOG.md)). In 0.79.2, **the main window comes forward**: a
click on a notification no longer brings out the tray's popover instead. In
0.79.1, **beside the running app**:
`rata codegen` and the other modes without a window work while the app is
open, and an error has its kind under `rata dev`. In 0.79.0, **what a
notification is about**: a click on one opens it, on macOS also after the app
has quit. In 0.78.0, **ask to notify**: an app can ask the user before its first
notification, and on macOS that one waits for the answer instead of being
lost. In 0.77.1, **the header you set**:
`.header("Accept", ..)` on an `Http` request replaces the default instead of
being sent beside it. In 0.77.0, **menus in the language just chosen**:
a menu's title can change while the app runs. In 0.76.0, **windows
where you want them**: see-through windows, a place per screen, and files
heard of before they're dropped. In 0.75.0, **an assistant that costs less**: the
app's assistant has Claude keep the conversation between its steps and
questions. In 0.74.0, **ask about a file**: the AI SDK sends
images, PDFs and text files with a prompt. In 0.73.1, **an upgrade only
goes forward**: `rata upgrade` with a `rata` older than the app stops instead
of taking the app back. In 0.73.0, **agents that know the framework**: skills for upgrading,
testing, the desktop side and the AI SDK in every new app, `rata mcp dev`
telling what a newer release asks of the app, an AI SDK that says when an
answer isn't whole, and Claude Sonnet 5.6 as its default. In 0.72.0, **a current window**: the shell on
`tao` 0.38 and `wry` 0.58, with their fixes on macOS, Linux and Windows, and
Linux builds without `libxdo`. In 0.71.1, **security
updates**: `serde_json` past three advisories, one of them a stack overflow
on untrusted input. In 0.71.0, **where the work is**: a record has a
[stage](docs/ui/stage.md) and a list with stages is a
[board](docs/ui/board.md), a record's work is [due by](docs/ui/due-badge.md)
a date, work that waits too long is [escalated](docs/backend.md#escalation)
to someone else (overdue, an approval waiting, or stuck in a stage), each
move is kept for the [times in stage](docs/ui/stage-times.md), and someone
[away](docs/ui/away.md) names who decides in their place.
In 0.70.0, **work shared out**: an approval goes through
[steps](docs/ui/approval.md#in-steps), one after another, a record is
given to a [team](docs/ui/team.md) and taken by one of it
([backend](docs/backend.md#teams)), and the OS's notice does the work:
*Approve* on an approval, *Done* and *Snooze* on a due reminder
([acting from the notification](docs/backend.md#acting-from-the-notification)).
In 0.69.0, **what waits for me**: a list filters by its records'
approvals, with *Waiting for me* and each row's state as a badge
([approval](docs/ui/approval.md#in-a-list)), one [inbox](docs/ui/inbox.md)
gathers the user's open work across the app with a count in the
navigation, and a user approves from it, or many at once from the list
([backend](docs/backend.md#the-inbox)).
In 0.68.0, **people on a record**: a `user` field is a
[person](docs/ui/person.md) on a record, picked from the people, with
*Assigned to me* in the list and a notice to the person assigned, and a
record is sent to someone to [approve](docs/ui/approval.md), asked again
when it changes after ([backend](docs/backend.md#approvals)).
In 0.67.0, **a record's story**: a model with `history` keeps who
changed what, and when ([History](docs/ui/history.md)), the app's
[activity](docs/ui/activity.md) shows every record's in one place, and a
change is put back from it where nobody changed it since. A record has
its [comments](docs/ui/comments.md), with mentions that notify, in the
activity and offline too; over Laravel a user
[watches](docs/ui/watch.md) a record and is told when someone else
changes it, and anyone sets a [reminder](docs/ui/remind.md) on one, told
by the OS or by the server ([backend](docs/backend.md#reminders)).
In 0.66.0, **lists that change in bulk**: a [`Table`](docs/ui/table.md)
sets a column for thousands of selected rows in calls of 500, deletes
them with one question, and keeps a soft-deleting list's
[trash](docs/ui/table.md#the-trash) to restore from, a delete undone with
⌘Z; the Laravel package answers each with every row's policy
([many rows at once](docs/backend.md#many-rows-at-once)). A related
record shows in a cell by its name, picked and filtered by searching,
and ⌘/ shows the keys that work where the user is.
In 0.65.0, **tables you work in**: a [`Table`](docs/ui/table.md) is
edited where it is, with a spreadsheet's keys ([editing in the
table](docs/ui/table.md#editing-in-the-table)); a block is pasted, filled
down and undone ([many cells at once](docs/ui/table.md#many-cells-at-once)),
a column set for every selected row, every match included, and a new row
typed at its end or pasted as many. Its rows are grouped with subtotals,
its first columns pinned, every row taken out of a paged list, and its
saved views kept on the server and shared with the team.
In 0.64.0, **lists over Laravel, and targets**: a
[list over a Laravel backend](docs/backend.md#lists-searched-filtered-and-totalled)
is filtered and totalled by the server, through the package's `elyraList`
and a typed `make:resource --backend`; a chart measures each category
against its own [target](docs/charts.md#targets), a budget a month; and a
[prompt](docs/mcp.md) speaks the user's language.
In 0.63.0, **lists that answer questions**: a [`Table`](docs/ui/table.md)
[filters](docs/ui/table.md#filters) by its columns (a live query's command
too, typed by `make:resource`), [totals](docs/ui/table.md#totals) them in
its foot, lets the user [pick its columns](docs/ui/table.md#choosing-columns)
and [save views](docs/ui/table.md#saved-views), and
[goes out](docs/ui/table.md#taking-it-out) to the clipboard as cells or to a
CSV file; and a chart draws [marks](docs/charts.md#marks), a target, a
threshold or a period, said against the data.
In 0.62.0, **linked charts and report pages**: charts over the same time
[share their window and pointer](docs/charts.md#linked-charts-and-a-selection)
and a brush selects points or a span as data, by the pointer or the keys;
and a [`Report`](docs/ui/report.md) lays a document out on pages with the
app's header, footer and page numbers, printed and made a PDF of as them.
In 0.61.0, **zoom, paper and PDF**: a chart over a long series
[zooms](docs/charts.md#zoom), by the pointer and the keys, with a window the
app reads and sets; an app [prints](docs/printing.md) the window or a part
of it with the system's dialog on macOS, Windows and Linux, made for paper,
and makes a PDF of it without a dialog. In 0.60.0, **charts that leave the
app**: every chart copies itself as an image, saves itself as PNG or SVG, or
gives its data as CSV in the app's locale, from a
[menu](docs/charts.md#taking-it-out) the keyboard opens too; and
[`files.save`](docs/system.md) saves what the page made where the user
chooses. In 0.59.0, **every WireCharts chart**: all 72 of WireCharts' charts in
[`@elyra/charts`](docs/charts.md), each with WireCharts' props and its
option held to WireCharts by tests, from funnels, gauges and sankeys to a
clock, self-drawing races, a chart you can hear and 3D; with a
[gallery](charts/README.md) of them all. In 0.58.0, **the framework in the app's language, one version
everywhere, and charts**: every word `@elyra/ui`, the runtime's panels and
the menus show [goes through the app's translations](docs/i18n.md#the-frameworks-own-words),
in English and Norwegian; [`rata upgrade`](docs/cli.md#rata-upgrade) moves
the tag, the tarballs and the Laravel package to a release at once, and
`rata check` says when they differ; and [`@elyra/charts`](docs/charts.md)
draws charts on tree-shaken ECharts with WireCharts' data, the tokens and
live queries. In 0.57.0, **menus that change**: check items, items greyed out until
they can be used, the system's own Cut, Copy and Paste and nested submenus,
[changed from the page or from Rust](docs/menu.md#items-that-change);
`rata bundle` makes a [`.dmg`](docs/cli.md#rata-bundle) on macOS; and
[`Stat`](docs/ui/stat.md), [`Sparkline`](docs/ui/stat.md#sparkline),
[`Progress`](docs/ui/progress.md), [`Breadcrumbs`](docs/ui/breadcrumbs.md)
and [`DateRangePicker`](docs/ui/date-picker.md#a-range) in `@elyra/ui`. In
0.56.0, **what's built, shown**: the
[StatusBar](docs/ui/status-bar.md) and a new
[EditingDrawer](docs/ui/editing-drawer.md) show the files open in the user's
own apps, the assistant can [search the web](docs/assistant.md#searching-the-web)
and cite its sources, and six edge cases from a review are fixed. In
0.55.0, **no window required**: the window is the
[`gui` feature](docs/architecture.md#without-a-window), on by default, so a
command-line twin of an app builds without tao, wry or GTK and calls the
app's commands by name with `Prepared::call`. In 0.54.0, **what the OS
hands it, and what it leaves behind**: a
document app registers its [file types](docs/documents.md) and gets the
files the OS opens as files the user chose; [exit hooks](docs/exit.md) end
what the app started however it ends, and sidecars end with it; and the
webview stays on the app's own page, with `ELYRA_DEV_URL` read by debug
builds only. In 0.53.0, **sources, cited**: an answer from a web search says which
pages back which words, with [`Response::citations()`](docs/ai.md#citations),
the same on Anthropic and OpenAI; the AI SDK's live tests run weekly in CI
against the real providers once their keys are set. In 0.52.0, **every key,
every lab**: relations work on any key, a
`String` or [two columns](docs/models.md#on-any-key), and a pivot with
columns of its own is read and written through its
[own model](docs/models.md#pivot-columns); the AI SDK speaks to
[Gemini, Groq, Mistral, DeepSeek, xAI, OpenRouter, Ollama](docs/ai.md#other-providers)
and any OpenAI-shaped endpoint, each with its own model, and searches the
web on OpenAI as on Anthropic; a map keyed by integers crosses between the
page and the commands both ways. In 0.51.0, **the data, as it is**: with
[`capture_changes()`](docs/database.md#every-write-seen) the database itself
says which tables changed, so raw SQL and other processes re-run the live
lists too; [composite keys](docs/models.md#composite-keys) give a model
named by more than one column `find`, `update`, `delete` and an upserting
`save()`; and with [`codegen_bigint()`](docs/codegen.md#number-policy) a
64-bit integer is a `bigint` in the page, small or past 2^53. In 0.50.2,
**what's checked is what's drawn**: the Theme Studio's
checks, its windows and Copy as CSS agree under more contrast; `rata
check --backend` finds a required field beside its items' rules and checks
`Backend::edit(..)`; Point at it's dictation stops with the note and is
held from the keyboard; `<Table preview>`'s Esc closes Quick Look from
anywhere in the window. In 0.50.1, **a window that only reads only reads, and following ends
with the window**: a read-only window can't change the assistant's key,
the locale or what presence says, and cancels only its own calls;
`elyra:contract` reads rules that ask for the user, and `rata check
--backend` reads a workspace's app crate; following ends when a window
leaves or closes; `$pending` marks only the signed-in account's writes.
In 0.50.0, **the desktop half, more at home on the desktop**: a file on
a record [opens in its own app](docs/backend.md#edit-it-in-its-own-app)
(Excel, Word, Preview) and every save goes back to Laravel; a write marked
`.optimistic()` [shows at once](docs/backend.md#shown-at-once) in every
window, offline too; [Quick Look](docs/windows.md#quick-look) shows a
`<Table>` row's record beside the list, in a window that only reads;
[follow a colleague](docs/backend.md#following-a-colleague) who allows it,
and go where they go; and [`rata check --backend`](docs/cli.md#against-the-laravel-api)
holds the app's types against what the Laravel API answers. In 0.49.0, **the app seen while it's made**: in a debug build,
[`App::matrix`](docs/inspector.md#one-screen-in-several-states-at-once) and ⌘⌥⇧E show one screen in several
states at once (dark, light, more contrast, without an ability, a width);
⌘⌥-drag over part of a window and say what to change, and a coding agent
gets it as a task with the picture and the Svelte lines that drew it;
[`rata check`](docs/cli.md#rata-check) checks the app as a whole, for CI and agents;
and the Theme Studio changes the design tokens in every window with every
pair's contrast checked, while `tokens.css` now meets WCAG's ratios. The
diagnostics also say the app's memory and when it last heard from the
server. In 0.48.0, **diagnostics the user can send**: with
[`App::diagnostics()`](docs/diagnostics.md), Help → Save Diagnostics…
saves one plain-text file with the versions, the system, the connection,
the outbox, the page's errors and the end of the log, for the user to read
and send, and nothing secret in it; the log redacts every record and keeps
the last 1,000 in memory, and the page's uncaught errors reach it in every
app. In 0.47.1, **the microphone's waiting off the async threads**: writing
and reading recordings and opening the input no longer hold up the app's
other requests; `<Microphone>` takes `can`, is a `<Field>`'s control with
`transcribe={false}`, and makes a `<Form>` dirty. In 0.47.0, **popups that keep inside the window, and forms that know
what's unsaved**: `@elyra/ui`'s menus, lists, calendars, tooltips and
panels open above when there's no room below, stay inside the window and
aren't clipped by a scrolling container; after a `422` the first invalid
field takes focus; `<Form bind:dirty>` says what's unsaved, and
`<Modal beforeclose>` can ask before it's lost. In 0.46.4, **a test's fake
wins**: `App::swap(Ai::fake(..))` comes
before `Backend::assistant()`, `Backend::transcription()` and a key in the
keychain, so a test of the app's own build never reaches the server or
spends a real key; `<Microphone>` throws a recording away when it's
disabled mid-way, and two on a screen keep to their own; the Laravel
package streams a recording on instead of reading it whole. In 0.46.3,
**the Laravel agent's guide, up to date**: the Boost skill
and guidelines in `elyracode/elyra-backend` cover the server's side of
tokens from SSO, a token per workspace, several servers and code mode. In
0.46.2, **the agent's guide, up to date**: `rata ai:install`'s
guidelines and skills cover 0.38–0.46 (several servers and workspaces,
window channels, the microphone, the new components). In 0.46.1, **the
microphone, fixed**: a hidden window (a tray app's,
a popover) no longer records unseen, `<Microphone>`'s keys keep working
after focus leaves mid-hold, a recording too short to hear isn't sent,
and signed out it says to sign in. In 0.46.0, **the microphone**: the
shell records natively on all three platforms and hands the page the recording as a `ChosenFile`;
`Backend::transcription()` turns it into text through the Laravel server,
which holds the key, and `<Microphone>` is click or hold-to-talk. In
0.45.0, **a token per workspace**:
`Backend::token_per_workspace(..)` keeps every workspace's token and user
on a server, across restarts; `Auth::switch_workspace` moves between them
without a sign-out, and a `401` ends that workspace, not the server. In
0.44.0, **notifications shown as the app on Windows**: they went out
as Windows PowerShell's; now under the app's own AppUserModelID
(`App::identifier(..)`), with its name and icon, and the installer's
uninstaller takes it away. In 0.43.0, **installers, and the `.exe`'s
icon**: `rata bundle` makes a Windows installer (NSIS, for the user, no
administrator) and a Linux AppImage, links the icon and version into the
`.exe`, and draws every platform's icons from one SVG or PNG. In 0.42.0, **a copy per workspace**:
`Backend::offline_scope_path(..)` keeps the offline copy and the outbox per
workspace, so a switch keeps the last workspace's copy and its waiting
writes go with its own token. In 0.41.0, **each account's changes, counted**: `Account.pending`
and `.failed` for every server a user is signed in to, active or not, and
`<AccountSwitcher>` shows them under each server. In 0.40.1,
**the running app, checked on macOS too**: CI walks a
coding agent through the example app's window on macOS, built and under
`rata dev`, as on Linux and Windows. In 0.40.0, **the bell, the account
menu and the tree** in `@elyra/ui`:
`<NotificationBell>` for Laravel's notifications, `<AccountSwitcher>` for
the servers a user is signed in to, and a keyboard-first `<TreeView>` with
children read as branches open. In 0.39.1,
**the desktop's settings and updates from Laravel**:
`Route::elyraBroadcasting()` and `Route::elyraUpdates()` in
`elyracode/elyra-backend`, with `php artisan elyra:release` to put a
release up, checked in CI against the real Laravel app. In 0.39.0,
**the tray's icon, and the app's**: `TrayConfig::icon(..)`
with `.template()` for the macOS menu bar, `ctx.get::<Tray>()` to change
its title, tooltip and icon while the app runs, the unread count on the
tray, and `App::icon(..)` for the windows on Windows and Linux
([RFC 0028](docs/proposals/0028-tray-and-icons.md)); a remembered window
opens on a screen that's there. In 0.38.2, **`rata dev` on every
platform**: it runs npm on Windows, closing the app stops Vite, and CI
walks through the app under `rata dev` on Linux and Windows. In 0.38.1,
**Windows works**: the page reaches the
app at the origin WebView2 serves it from (`http://elyra.localhost`), and
CI drives the example app's window on Windows as on Linux. In 0.38.0:
**the assistant's code mode, and Linux that works**:
`Assistant::code_mode()` lets Claude call the app's tools from code in
Anthropic's sandbox, one loop instead of a turn per record, each call
checked as before and confirmations still the user's
([RFC 0027](docs/proposals/0027-assistant-code-mode.md)); on Linux a window
opens and the page's requests carry their bodies (WebKitGTK 2.40+), checked
in CI by driving the example app's window under Xvfb. See
[code mode](docs/assistant.md#code-mode). In 0.37:
**commands, configuration, and the running app for coding
agents**: a command's doc comment and ability reach `bindings.ts`, a command
is still a function Rust can call (`name::run`), and `App::problems()`
reports every configuration problem at once
([RFC 0025](docs/proposals/0025-commands-and-configuration.md)); `rata mcp
dev` reads a debug build's windows as accessibility snapshots, takes their
pictures, and clicks and types in them
([RFC 0026](docs/proposals/0026-the-running-app-for-coding-agents.md)); and
`@elyra/ui` moves a little, not at all for less motion, with more contrast
when asked. See [coding agents](docs/ai-agents.md#the-running-app). In 0.36:
**a window listens, and an app updates from its own
server**: `Backend::listen([..])` with the runtime's `listen(name, handler)`
lets a window follow a private channel while it shows what the channel is
about ([RFC 0023](docs/proposals/0023-window-channels.md)), and
`UpdaterConfig::from_backend(..).developer_id(..)` updates an app from the
server it's signed in to, verifying a whole macOS bundle by its Developer ID
signature ([RFC 0024](docs/proposals/0024-backend-updates.md)). See
[the updater](docs/updater.md). In 0.35:
**signed in to more than one server**:
`Backend::chosen_at_sign_in().multiple_servers()` keeps the user signed in to
each server they sign in to, one active, and `Auth::switch_to(server)` moves
between them without signing out; each server has its own token, offline
copy and outbox ([RFC 0022](docs/proposals/0022-multiple-servers.md)). See
[the backend](docs/backend.md#signed-in-to-more-than-one-server). In 0.34:
**a server chosen at sign-in**: `Backend::chosen_at_sign_in()`
lets the user type their company's server on the sign-in screen, sign in
through the browser with `Auth::sign_in_with_token(..)`, and switch between
workspaces without signing out
([RFC 0021](docs/proposals/0021-backend-chosen-at-sign-in.md)). In 0.33:
**an app that stays in the tray**: `App::stay_in_tray()` starts
with the tray icon only, runs on when its window closes, and stays out of the
Dock until a window shows ([RFC 0020](docs/proposals/0020-stay-in-tray.md)). In 0.32:
**a window that opens from the tray**: `TrayConfig::popover(..)`
opens a small window of the app's under the tray icon on a click, and hides
it on a click elsewhere, scoped as any window
([RFC 0019](docs/proposals/0019-tray-popover.md)). In 0.31:
**the assistant's answer, as it's written**: the panel shows
what Claude writes as it writes it, through the turn's tool steps, over the
user's key and through Laravel's `Route::elyraAssistant()` alike; Stop keeps
what was written ([RFC 0018](docs/proposals/0018-assistant-streaming.md)).
See [the assistant](docs/assistant.md). In 0.30:
**record invalidation and completions**: over the Laravel
backend, a write or a broadcast naming customer 40 re-runs the lists and
what showed customer 40, not every view of customers: one request to the
server instead of eleven ([RFC 0017](docs/proposals/0017-record-invalidation.md)).
A prompt's argument completes from the app's own data, over MCP and in the
assistant's panel. See [the backend guide](docs/backend.md#live-queries). In 0.29:
**who's editing, prompts and column widths**: `<Presence
editing>` shows "Ada is editing" both ways between the web and the desktop,
as Echo whispers it; an app's prompts are listed to an MCP agent and
suggested in the assistant's panel; and `<Table resizable persist>` keeps the
user's column widths. See [presence](docs/ui/presence.md#whos-editing). In 0.28:
**capabilities per window**: a window can be given less than
the app grants, `WindowConfig::new("preview").only_abilities(["invoices.view"])
.deny(Capability::Assistant)`, enforced at the shell's gate, in the assistant
and in `can`. See [windows](docs/windows.md#giving-a-window-less). In 0.27:
**presence in the inspector**: the drawer shows the presence
channels the windows joined and who's in each, and RFC 0015 runs end to end
in CI against a real Laravel channel rule and Reverb. See
[the inspector](docs/inspector.md). In 0.26:
**presence: who else has a record open**, on the web or the
desktop. The app joins Laravel's presence channels the way Echo does in a
browser, so a browser tab and a desktop window on the same customer see each
other: `Backend::presence(["customers.*"])`, the channel rule in
`routes/channels.php`, and `<Presence channel={`customers.${id}`} />`, which
`make:resource --presence` writes. See
[the backend guide](docs/backend.md#who-else-is-here-presence). In 0.25:
**trying the app offline, picking dates, and finding records
from ⌘K**: the inspector's **Simulate offline** unplugs the backend for the
run, so the offline copy, the outbox, the status bar and broadcasting can be
tried without stopping Laravel. `@elyra/ui` gains a `DatePicker` (typed in
the locale's order or picked in a calendar, an ISO date either way) and
`Avatar` / `AvatarGroup`. The ⌘K palette searches the app's records as you
type, and `make:resource --view` wires up both. See
[the inspector](docs/inspector.md#trying-the-app-offline) and
[searching from ⌘K](docs/components.md#searching-the-apps-records). In 0.24:
**the Elyra Inspector**: a developer's drawer in debug builds
(⌘⌥E / Ctrl+Alt+E). Turn an ability off and the button, the command, the
assistant's tool and an MCP agent all lose it at once; see the window as
the assistant sees it, its live queries and its calls. It only takes away,
and a release build doesn't have it. A `<Table>` selects rows, with bulk
actions, and tells the assistant what's selected; `make:resource` picks a
reference in a `Combobox`; `Kbd` draws ⌘K or Ctrl+K. See
[the inspector](docs/inspector.md). In 0.23: **three more desktop controls in `@elyra/ui`**: a `Combobox`
that searches as you type, from a list or a resource's `_index` command; a
`FileField` for the native file dialog and a file dropped on the window,
which `make:resource` now uses for a `file` field; and a `SplitPane` the
user drags, which keeps its size in the settings store. See
[the reference](docs/ui.md). In 0.22: **the assistant sees the window**: each turn carries the
window's route, its live queries and what the app says is selected, as
names and ids, never rows, so "set her credit limit" on a customer's page
needs no "which customer?". A step in the panel links to the record it
touched (`#[command(link = "/customers/{id}")]`), and `make:resource` writes
it. `@elyra/ui` gains an `OutboxDrawer` for the writes Laravel refused. See
[the guide](docs/assistant.md#what-it-sees-of-the-window). In 0.21:
**`@elyra/ui`, desktop components that know the app**: 31 Svelte 5
components, from buttons, forms and dialogs to a table over a live query
and the window's shell, that hide what the user may not do, show Laravel's
validation errors under their fields and work from the keyboard. One set of
design tokens themes them, the app and the runtime's dialogs.
`make:resource --view` builds its screens from them, and `rata make:ui`
copies one into the app. See [the reference](docs/ui.md). In 0.20: **an
assistant in the app**, the app's own commands as the tools of an assistant
for the signed-in user, held to their abilities, reaching Claude through
Laravel so no key ships in the app ([the guide](docs/assistant.md)). In 0.19: **the current Claude API**, Anthropic's
API version `2026-10-21`, structured outputs, and Claude Sonnet 5.5 as the
default model. In 0.18: **Laravel's abilities on
the desktop**: what the signed-in user may do comes from Laravel (spatie's permissions or the Gate, through
`Route::elyraAbilities()`); a command they may not run is refused before any
request, offline too; the list is kept current when roles change on the
web; and `$can(..)` and the generated screens hide what they can't do. See
[the guide](docs/backend.md#what-the-user-may-do). In 0.17: **files between
the desktop and Laravel**, uploads and downloads streamed, only files the
user chose, queued offline, with progress ([files](docs/backend.md#files)).
In 0.16: **coding agents know the
framework**, `rata ai:install`, `rata mcp dev` and `elyracode/elyra-backend`
([coding agents](docs/ai-agents.md)). In 0.15: **Laravel's
notifications on the desktop**, in the OS or as a toast, the unread count on
the app's icon, read and marked everywhere, and `rata make:notifications`
([the guide](docs/backend.md#laravels-notifications)). In 0.14: **working
offline**, with reads from the last copy and writes that wait in an outbox
and are sent once. In 0.13: **broadcasting**, so a
change made on the web shows in the open windows, over the Pusher protocol
([Askr](https://github.com/kwhorne/askr)'s `--pusher`, Reverb or Pusher).
In 0.12: **a Laravel backend**, the desktop half of an app whose web half is
Laravel. The app signs in with a Sanctum token kept in the OS keychain, calls
the same API as the web, shows Laravel's `422`s in its forms, and
`rata make:resource --backend` generates the screens over the API. In 0.11:
MCP resource templates. In 0.10.x: hardening, and `rata migrate` for Rust
migrations. Building on **v0.10.0**, the **AI agents** release.
Every Elyra app can be an
[MCP server](docs/mcp.md): grant the abilities an agent may use, and the
commands behind them become tools for Claude, Cursor or VS Code, typed from
the same specta types as the frontend's bindings and run through the same
middleware and validation. `myapp --mcp` works inside the open app, so the
windows update as the agent works, or runs headless when it's closed. The
calls you name (a delete, say) wait for the user to confirm in the client, live
commands are resources an agent can watch, and every call is logged,
dispatched as an event and shown in the app. `rata mcp install` prints the
client config.

In 0.9: [live queries](docs/live-queries.md). A `#[command(live)]` is a command
the frontend subscribes to: Elyra re-runs it when a write changes a table it
read, and pushes the new result to every window watching. `rata make:resource`
generates live lists and detail views.

In 0.8.0: [`rata make:resource Customer --generate …`](docs/resources.md) — the
vertical slice for a table, from the model and migration to a searchable list,
a validated form and a detail view — on a
[hash router](docs/frontend-runtime.md#routing) and a registry that keeps
`main.rs` to a one-time edit; translated validation messages and
[typed `$t`](docs/i18n.md#typed-keys).

In 0.7.0: [named middleware](docs/middleware.md#per-command-middleware), a
[scheduler](docs/scheduler.md#clock-times) that runs at clock times and survives
sleep, [validation](docs/validation.md) of nested input, arrays and the database,
and one set of [translation files](docs/i18n.md) for Rust and Svelte.

Earlier, in 0.6.0: `belongs_to_many`, casts, scopes and factories; trait-object
and lazy container bindings; domain events with a typed path to the frontend;
durable queues; and test fakes with `App::swap`.

The rest of the IPC surface was already gated: a random per-run
[token](docs/security.md), CORS only for the dev origin, a
[capability model](docs/security.md) where destructive routes are opt-in, a
default CSP, deny-by-default sidecar spawn, a policy for `shell.open`, and
bounded + depth-checked request bodies. The event bus fans out per window
(multi-window apps no longer lose events), a panicking command answers with an
error instead of hanging the caller, and the settings store writes atomically.

The Laravel-shaped gaps are filled: [`Log`](docs/logging.md),
[`Config`](docs/configuration.md), [`Secrets`](docs/secrets.md) over the OS
keychain, [`TestApp`](docs/testing.md), a [schema builder](docs/migrations.md) with
Rust migrations + seeders, and Eloquent-style pagination / aggregates / joins /
soft deletes / transactions. Plus queue retries + a failed-job list, typed event
channels in [codegen](docs/codegen.md), asset `ETag`/`Range` caching, a
cross-platform app menu, and `.deb` / portable bundling.

Earlier releases brought the core (commands, events, DB/models, codegen, About +
auto-update), native **system integration** (dialogs, shell-open, clipboard,
notifications, paths), **UI components** (dialogs, toasts, ⌘K command palette,
context menu), **window control** + file drop + state persistence, **global
shortcuts**, a native **app menu**, a **settings store**, **autostart**,
**sidecar** processes, **single-instance** + **deep-linking**, a Laravel-inspired
**[AI SDK](docs/ai.md)** (agents, tools, sub-agents, structured output, streaming,
provider tools, images, audio, embeddings, RAG, plus retries / failover /
caching), and the shared [`Cache`](docs/cache.md) / [`Storage`](docs/storage.md) /
[`Queue`](docs/queue.md) facades over the backend-agnostic
[`substrate-core`](docs/substrate.md) contract. See the
[changelog](CHANGELOG.md) and the [roadmap](docs/roadmap.md).

Every milestone is compiled, clippy-clean and tested — 1677 Rust tests and 1519
TypeScript and Svelte tests, with the IPC surface covered end to end and CI running across
macOS, Linux and Windows. GUI/OS integrations are launch-smoked, with visual /
side-effecting steps called out as unverified.

## Learn more

Full documentation lives at **[elyracode.com/framework](https://elyracode.com/framework)**.
Start with [getting started](docs/getting-started.md) and the
[architecture](docs/architecture.md) overview, then dive into any topic from the
[documentation index](docs/README.md).

## License

Licensed under the [MIT License](LICENSE).

See [CONTRIBUTING.md](CONTRIBUTING.md) and the
[Code of Conduct](CODE_OF_CONDUCT.md) to get involved.
