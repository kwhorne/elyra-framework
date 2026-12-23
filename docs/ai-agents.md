# Coding agents

What a coding agent (Claude Code, Codex, Cursor, Gemini CLI, Elyra
Workspace…) needs to work well on an Elyra app, the way
[Laravel Boost](https://laravel.com/docs/boost) does it for Laravel:
guidelines it reads up front, skills it loads when a task needs them, and an
MCP server that answers questions about the app.

This is about agents **writing** the app. An agent **using** the app, calling
its commands as tools, is [the app as an MCP server](mcp.md).

## In two lines

```bash
rata ai:install     # AGENTS.md block, skills, and `rata mcp dev` in .mcp.json
rata ai:update      # refresh them after upgrading rata
```

An app from `rata new` has them from the start (`--no-agents` leaves them
out), and [`rata upgrade`](upgrading.md) refreshes them.

## What `ai:install` writes

- **Guidelines** in `AGENTS.md`, between `<elyra-framework-guidelines>` and
  `</elyra-framework-guidelines>`: commands and abilities, middleware, the
  container, models and migrations, live queries, `rata codegen` after a type
  changes, which `rata` generator to use, and the checks. Only the block is
  rata's. What you write around it stays, and `ai:update` replaces only the
  block. Without a `CLAUDE.md`, one that imports `AGENTS.md` (`@AGENTS.md`)
  is made; one that's there and doesn't import it gets the same block.
- **Skills** in `.agents/skills/` and `.claude/skills/`, in the
  [Agent Skills](https://agentskills.io) format, loaded only when they apply:

  | Skill | For |
  | --- | --- |
  | `elyra-commands` | commands, `Ctx`, validation, abilities, middleware, events, `TestApp` |
  | `elyra-models-and-migrations` | `#[derive(Model)]`, the query builder, relations, casts, factories, SQL and Rust migrations |
  | `elyra-resources` | `rata make:resource`, the registries, changing a generated resource |
  | `elyra-live-queries` | `#[command(live)]`, `live.*`, `depends_on` / `invalidate`, testing |
  | `elyra-laravel-backend` | `Backend`, `Auth`, Laravel's answers, broadcasting, the outbox, notifications |
  | `elyra-ui` | screens from `@elyra/ui`: its components on the `--elyra-*` tokens, that know the live queries, Laravel's validation errors and the user's abilities |
  | `elyra-desktop` | windows, menus, tray, shortcuts, files, notifications, printing, settings, secrets, background jobs, shipping |
  | `elyra-ai-sdk` | `elyra::ai`: prompts, tools, structured output, streaming, keys, `AiFake`; and when the assistant or MCP fits better |
  | `elyra-testing` | `TestApp`, `TestShell`, the fakes, a signed-in backend, live queries |
  | `elyra-upgrading` | moving the app to a newer Elyra: the notes, `rata upgrade`, version conflicts, the checks |

  A skill file ends with rata's marker. One without it is yours: rata says
  so and leaves it, so delete it to get the framework's back.
- **The `elyra-framework` server** in `.mcp.json`: `rata mcp dev`, next to the
  servers already there (Laravel Boost's, say). Claude Code reads the file,
  and Elyra Workspace gives its servers to every agent once you allow it.

`ai:update` refreshes only what's there: a removed skill or server stays
removed. It names the skills that aren't there, since a new release may have
new ones; `ai:install` adds them. `rata upgrade` does the same, so the
guidelines match the framework.

## `rata mcp dev`

An MCP server over stdio for the agent working on the code. The tools below
only read: nothing is migrated, run or written, and a SQLite database is
opened read-only. The [running app's tools](#the-running-app) look at the
debug build that's open, and one of them acts in it.

| Tool | What it answers |
| --- | --- |
| `app_info` | the crate and its version, the framework's version and features, the frontend and bindings paths, the database driver (never the URL), every `#[command]` with `live`, `can` and `middleware`, every `#[derive(Model)]` with its table, the resources |
| `database_schema` | the tables, and each column's type, null, default and key (`table` for one) |
| `migration_status` | the SQL and Rust migrations, applied (with their batch) or pending, against `_elyra_migrations`, without creating it |
| `last_error` | the newest `ERROR` in the app's log, with the entries before it |
| `read_log_entries` | the last entries (`count`, at most 200), from a `level` up |
| `list_commands` | rata's own commands and flags |
| `search_docs` | these guides and each `@elyra/ui` component's page, for this version, embedded in rata: the best sections with their file and heading |
| `upgrade_notes` | what a newer release asks of the app: each release's Upgrading note and what it changed, deprecated and removed, oldest first (`from` and `to`; the app's release to rata's own) |
| `app_check` | [`rata check`](cli.md#rata-check): what's wrong between the commands, the grants, the assistant, MCP and the bindings, each with how to fix it |

- **The code** is read with `syn`, as `make:resource` reads a model, so
  `app_info` needs no build.
- **The log** is the one `LogProvider` writes (`to_app_dir("My App")` →
  `<config dir>/my-app/app.log`, or `to_path(..)`), found from the source, then
  from the bundle name and the crate. Rotated `app.log.1` is read too. Give
  `path` when it's elsewhere.
- **The database** comes from `[database].url` or `DATABASE_URL`, as for
  `rata migrate`. A SQLite file that isn't there isn't created.
- **Protocol:** clients that open with `initialize` (2025-11-25, 2025-06-18,
  2025-03-26), and 2026-07-28 requests carrying their version in `_meta`.

## The running app

While the app runs in a debug build (`rata dev`, or `cargo run`), `rata mcp
dev` can see its windows and act in them (RFC 0026), so the agent looks at
what it built instead of asking:

| Tool | What it does |
| --- | --- |
| `app_windows` | the open windows: label, title, size in CSS pixels, shown or hidden, focused, the tray's popover, and a matrix frame's look and limits |
| `window_snapshot` | the window as its accessibility tree in text, with a `ref` on what can be acted on, the route and title, the page's console errors since the last snapshot, and the window's live queries with their arguments |
| `window_screenshot` | a PNG of the window, at most 1280 CSS pixels wide |
| `matrix_screenshot` | a picture of each of the [matrix](inspector.md#one-screen-in-several-states-at-once)'s frames, each under its name and look, at most 640 CSS pixels wide; the frames are opened on the focused window's route when they aren't open |
| `window_act` | `click`, `type`, `press`, `select`, `scroll` or `navigate`, then the page after it has settled, as a new snapshot |
| `app_calls` | the window's calls to the app's commands, newest first, as the [inspector](inspector.md) keeps them |
| `ui_tasks` | what the developer [pointed at](inspector.md#pointing-at-it-for-your-agent) and asked to change, not yet done: the note, the elements with the Svelte file and line that drew each, the live queries, the frame, and a picture of the selection |
| `ui_task_done` | `{ id, summary }`: marks a task done; the app shows the summary in the window it came from |

`window` is a label from `app_windows`; without one, the focused window.

```text
route: /customers
title: "CRM"
- banner
  - button "New customer" [ref=e1]
- navigation "Main"
  - link "Customers" [current] [ref=e2]
- main
  - searchbox "Search" value="acme" [ref=e3]
  - table "Customers" (3 rows)
    - row "Name Open invoices" [ref=e4]
    - row "Acme AS 3" [ref=e5]
```

- **The snapshot** is the browser's roles and accessible names: what
  `aria-*`, labels and the elements say. `@elyra/ui`'s components are named
  and stated already. Hidden things aren't in it; a password's value is
  `•••`. A long list shows its first 50 items and how many more; a snapshot
  stops at 1,000 lines. A ref holds until the next snapshot. Under the tree,
  `showing` lists the window's live queries, newest first, with their
  arguments: what it shows in the app's own words, as the in-app
  assistant's note of the window has it (RFC 0013).
- **Acting** is the page's own events (`click()`, `input` and `change`, a
  key's `keydown` and `keyup`), not the OS's: no permission prompt, and the
  developer's cursor and keyboard stay theirs. A key's default action isn't
  the browser's, except Enter in a form's field, which submits it. Then it
  waits until no call to the app is in flight, up to two seconds.
- **It acts on the dev build's real data,** as the developer would: a Delete
  deletes.
- **The picture** is the webview's own (`takeSnapshot` on macOS,
  `CapturePreview` on Windows, `get_snapshot` on Linux), scaled to CSS
  pixels. A hidden window has none.
- **How it's reached:** the debug build opens a dev endpoint, a `0600`
  socket in the app's folder (`~/Library/Application Support/<app>/dev.sock`
  on macOS, `$XDG_CONFIG_HOME/<app>/` on Linux; loopback on Windows), with a
  challenge-response on the per-install token, as the [MCP
  endpoint](mcp.md#the-running-app-or-headless). rata finds it from the
  app's `AboutInfo` name in the source, then `[bundle].name` and the crate.
  A release build has none of it: no endpoint, and no script in the page.

## The Laravel half

When the app is the desktop half of a Laravel app
([a Laravel backend](backend.md)), the Composer package
[`elyracode/elyra-backend`](../laravel/README.md) in this repository gives the
Laravel app's agents the same knowledge from the other side. Laravel Boost
picks up its guidelines and its `elyra-desktop-backend` skill: what the
desktop expects of the API (the Sanctum token routes, `422`s per field, the
status codes, `Idempotency-Key`, `If-Unmodified-Since`, broadcasting,
notifications), and that changing an API resource means changing the
desktop's types and running `rata codegen`. The package also has the routes
and the idempotency middleware.

A project with both halves then gives an agent both servers: Boost's
`laravel-boost` for the API, and `elyra-framework` for the desktop.

## Related

- [AI agents (MCP)](mcp.md) — the app's own commands as tools
- [Upgrading](upgrading.md) · [Ratatosk CLI](cli.md) · [A Laravel backend](backend.md)
