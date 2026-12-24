# Elyra Framework documentation

A Rust + Svelte 5 framework for hyper-responsive desktop apps — Laravel's
ergonomics (container, providers, a typed bridge), compiled and binary, with no
runtime overhead. The CLI is **Ratatosk** (`rata`).

> Also hosted at **[elyracode.com/framework](https://elyracode.com/framework)**.

## Start here

- [Getting started](getting-started.md) — install, scaffold, run.
- [Architecture](architecture.md) — the big picture and the Laravel map.
- [Configuration (`elyra.toml`)](configuration.md) — the project descriptor, `Config` at runtime, and the app's configuration checked at start (`App::problems()`).

## Backend (Rust)

- [Validation](validation.md) — Laravel-style input validation for commands (`Validator`).
- [Translations (i18n)](i18n.md) — `lang/*.json`, `Translator` in Rust, `$t` / `$tc` in Svelte.
- [Commands](commands.md) — `#[command]`, `Ctx`, `Result` commands, and calling one from Rust (`name::run`).
- [Container & providers](container-and-providers.md) — DI + wiring.
- [Middleware](middleware.md) — the dispatch pipeline.
- [Events](events.md) — `EventBus`, batched Rust→frontend push.
- [Windows](windows.md) — window config, multi-window, control, see-through windows, a place per screen, persistence, file drop.
- [Opening documents](documents.md) — the app's file types, opened from Finder, Explorer or the command line.
- [Application menu](menu.md) — native app menu from `App::menu` (macOS).
- [About dialog](about.md) — built-in About window from `App::about`.
- [Printing](printing.md) — the window or a part of it on paper or as a PDF, in the light theme, `@elyra/ui` in its print form, and ⌘P.
- [System integration](system.md) — dialogs, shell-open, clipboard, notifications, and the files the user chose (`ChosenFile`) (`system` feature).
- [Global shortcuts](shortcuts.md) — OS-level keyboard shortcuts (`shortcuts` feature).
- [Autostart](autostart.md) — launch at login (`autostart` feature).
- [The microphone](microphone.md) — record in the shell, as a `ChosenFile`, and turn it into text through the server (`microphone` feature).
- [Sidecar processes](sidecar.md) — spawn + stream child processes (`sidecar` feature).
- [When the app ends](exit.md) — exit hooks: end what the app started, however it ends.
- [Single-instance & deep-linking](single-instance.md) — one instance + custom URL schemes.
- [System tray](tray.md) — tray icon + menu (`tray` feature).
- [Diagnostics](diagnostics.md) — one plain-text file the user can save and send: versions, system, connection, outbox, the page's errors and the log, without secrets (`App::diagnostics()`).
- [Auto-updater](updater.md) — verified updates from a manifest or the backend: ed25519, or a Developer ID on macOS (`updater` feature).

## Data (Rust)

- [Settings store](store.md) — persistent key-value store (`store` / `Store`).
- [Cache](cache.md) — in-process TTL cache facade (`cache` / `Cache`), Askr-compatible surface.
- [Rate limiting](ratelimit.md) — cache-backed `RateLimiter` (Laravel-style).
- [Storage](storage.md) — jailed filesystem disk facade (`storage` / `Storage`).
- [Queue](queue.md) — in-process background job facade (`queue` / `Queue`).
- [Scheduler](scheduler.md) — recurring background jobs (`Scheduler`).
- [Shared substrate](substrate.md) — the `substrate-core` contract shared with Askr.
- [Database](database.md) — SQLite / MySQL / Postgres via one `Database`.
- [AI SDK](ai.md) — agents, tools, code execution that calls your tools, structured output, images, embeddings (`ai` feature).
- [Migrations](migrations.md) — `rata migrate`, batches, rollback.
- [Models](models.md) — `#[derive(Model)]` Active Record + query builder + relations.
- [Resources](resources.md) — `rata make:resource`: commands, screens, model and migration for a table.
- [Live queries](live-queries.md) — `#[command(live)]` + `live.*`: results that update themselves, across windows.
- [A Laravel backend](backend.md) — sign in with Sanctum, call the API, Laravel's 422s in your forms, its broadcasting into the open windows, working offline with an outbox, its notifications in the OS, files up and down with progress, what each user may do (abilities), `make:resource --backend` and `make:notifications` (`backend` feature).
- [HTTP client](http.md) — `Http`, Laravel's facade: timeouts, retries, HTTPS-only, multipart uploads and downloads streamed to disk, and a fake for tests (`http` feature).
- [AI agents (MCP)](mcp.md) — the app as an MCP server: chosen commands as tools, live ones as resources.
- [The app's assistant](assistant.md) — an assistant inside the app over its own commands, held to the signed-in user's abilities, asking before what can't be undone, and in code mode a loop over many records (`ai` feature).

## Frontend & bridge

- [Frontend runtime](frontend-runtime.md) — `@elyra/runtime`: `invoke`, `channel`, `api.*`.
- [UI components](components.md) — dialogs, toasts, ⌘K command palette, context menu.
- [`@elyra/ui`](ui.md) — Svelte 5 components that know the app: buttons, menus, forms with Laravel's errors, selects, dialogs; and the design tokens, with motion and more contrast.
- [`@elyra/charts`](charts.md) — charts on ECharts, tree-shaken: WireCharts' data, the design tokens, live queries, and a table the screen reader and the assistant read.
- [Every chart](charts-reference.md) — all of WireCharts' 72 charts, each with its example and props.
- [Codegen](codegen.md) — specta → TypeScript types + typed `api.*`, with each command's docs as JSDoc.
- [Logging](logging.md) — the `Log` facade, levels, file rotation
- [Testing](testing.md) — `TestApp`, event assertions, `TestShell`, a command's own function (`name::run`), and `App::problems()`
- [Secrets](secrets.md) — OS keychain storage
- [Releasing](releasing.md) — version bump, tag, crates.io order
- [Security](security.md) — the IPC surface, capabilities, CSP, secrets
- [The inspector](inspector.md) — a developer's drawer in debug builds: take an ability away and see what changes, the window as the assistant sees it, the live queries and the calls
- [Wire format](wire-format.md) — the binary IPC contract.

## Tooling

- [Ratatosk CLI](cli.md) — `new`, `dev`, `codegen`, `build`, `bundle`, `migrate`, `make:*`.
- [Upgrading](upgrading.md) — `rata upgrade`, by hand or with a coding agent, and what to do when Cargo can't select a version.
- [Coding agents](ai-agents.md) — `rata ai:install` (guidelines, skills) and `rata mcp dev` for agents working on the app, which also sees and drives the running debug build; the Laravel half's Boost package.
- [Roadmap](roadmap.md) — milestones and what's deferred.
- [Changelog](../CHANGELOG.md) — released versions and changes.

## Repository layout

```
framework/   elyra              — App, Container/Ctx, Command, events, shell (tao+wry)
macros/      elyra-macros       — #[command] and #[derive(Model)]
database/    elyra-db           — Database, migrations, models (GUI-free)
ai/          elyra-ai           — agents, tools, structured output over Anthropic + OpenAI
substrate/   substrate-core     — the Cache / Storage / Queue contracts
ratatosk/    ratatosk           — the `rata` CLI
runtime/     @elyra/runtime     — invoke(), channel(), generated api.*
ui/          @elyra/ui          — Svelte 5 components and the design tokens
charts/      @elyra/charts      — charts on ECharts
laravel/     elyracode/elyra-backend — the Laravel half: token routes, outbox, abilities, Boost
example/     elyra-example      — the demo app / DX benchmark
```

## Cargo features (on the `elyra` crate)

| Feature | Enables |
|---|---|
| `gui` (default) | the window: tao, wry and the system webview. Off (`default-features = false`) for an [app without a window](architecture.md#without-a-window); `tray`, `system` and `shortcuts` turn it on |
| `database` | [`Database`, `Model`, migrations](database.md), `App::database` |
| `ai` | [`elyra::ai`](ai.md) — agents, tools, structured output, images, embeddings |
| `tray` | [`App::tray`](tray.md), the system tray |
| `updater` | [the updater](updater.md) (ed25519, Developer ID; from the backend with `backend`) |
| `system` | [native dialogs, shell-open, clipboard, notifications, paths](system.md) |
| `shortcuts` | [OS-level global keyboard shortcuts](shortcuts.md) |
| `autostart` | [launching the app at login](autostart.md) |
| `secrets` | [`Secrets`](secrets.md) — tokens in the OS keychain |
| `http` | [`Http`](http.md) — an HTTP client, Laravel's facade |
| `backend` | [`Backend`, `Auth`](backend.md) — a Laravel API, Sanctum sign-in (enables `http`, `secrets`) |
| `microphone` | [`App::microphone`](microphone.md) — record in the shell, transcribe through the server |
| `sidecar` | [sidecar processes](sidecar.md) the app starts and manages |

Depend on a tagged release, as [Getting started](getting-started.md) shows:
Elyra isn't published to crates.io or npm.
