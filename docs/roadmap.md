# Roadmap

Milestones delivered so far, and what's next. Each shipped milestone is
compiled, clippy-clean, and tested (SQLite for the DB layer; GUI/OS integrations
are launch-smoked, with visual/side-effecting steps called out as unverified).

## Delivered

- **M0** — tao + wry + `elyra://` custom protocol + one `#[command]` end to end
  over MessagePack; container; assets from memory with a fallback page.
- **M1** — `EventBus` + `channel()` + per-flush batching; **async** custom
  protocol (no `block_on`). Both frontends include a latency probe.
- **M2** — specta codegen (`rata codegen`) → TS types + typed `api.*`; the CLI
  (`dev`, `codegen`, `build`).
- **M3** — providers (`register`/`boot`), the middleware pipeline, `Result`
  commands, window options.
- **M4** — multi-window + the `Windows` handle, `rata new` scaffolding,
  `rata bundle` (macOS `.app` + ad-hoc signing).
- **M5** — `elyra-db` (SQLite/MySQL/Postgres via sqlx `Any`) + `rata migrate`
  (batched, reversible, status).
- **M6** — system tray (`tray-icon`, clicks → event bus) and the auto-updater
  (manifest + semver + ed25519 verification; HTTP fetch + staged download).
- **M7** — `#[derive(Model)]` Active Record: CRUD + typed query builder,
  per-driver placeholders, injection-safe column identifiers.
- **M8** — model extras: `bool`↔INTEGER mapping, `#[model(column)]`, and
  `#[model(timestamps)]`.
- **M9** — model relations (`has_many` / `has_one` / `belongs_to`) and
  `where_in` for eager-load queries.
- **M10** — eager loading: each relation gets a `load_<name>` batch method
  (one `WHERE fk IN (..)` query, grouped into a `HashMap`) to avoid N+1.
- **UI components (v0.1.0)** — a built-in [About dialog](about.md)
  (`App::about`) and an [auto-update toast](updater.md) (`App::updater`), both
  rendered by `@elyra/runtime`; the updater now applies + relaunches
  (`Updater::apply_and_relaunch`).
- **Codegen serde support** — types export through `specta-serde`, so
  `rename` / `rename_all`, tagged / untagged enums, `flatten`, and `skip` are
  reflected in the generated TypeScript.
- **System integration (`system` feature)** — native file dialogs, `openExternal`,
  clipboard, OS notifications, and standard paths, exposed through
  `@elyra/runtime` (`dialog` / `shell` / `clipboard` / `notify` / `paths`).
- **Database CI** — model CRUD runs against real **MySQL** and **Postgres**
  service containers in CI (`framework/tests/model_servers.rs`), covering
  per-driver placeholders and key retrieval; skipped locally unless the
  `ELYRA_TEST_*_URL` env vars are set.
- **Desktop platform APIs (v0.3.0)** — the Electron-parity push:
  [UI components](components.md) (dialogs / toasts / ⌘K palette / context menu),
  [window control + file drop + state persistence](windows.md),
  [global shortcuts](shortcuts.md), a native [app menu](menu.md),
  a [settings store](store.md), [autostart](autostart.md),
  [sidecar processes](sidecar.md), and
  [single-instance + deep-linking](single-instance.md).
- **AI SDK (v0.3.1 → v0.4.0)** — a Laravel-inspired [`elyra::ai`](ai.md): agents,
  tools, sub-agents, provider tools (web search / fetch), structured output,
  streaming, images, audio (TTS / STT), embeddings, an in-memory vector store for
  RAG, plus retries / provider failover / response caching, over Anthropic +
  OpenAI (`ai` feature).
- **Shared facades (v0.5.0)** — [`Cache`](cache.md), [`Storage`](storage.md), and
  [`Queue`](queue.md) with the same ergonomics as the Askr/Laravel side, over
  local backends.
- **Shared substrate contract** — the [`substrate-core`](substrate.md) crate
  formalizes the backend-agnostic `Cache` / `Storage` / `Queue` traits; Elyra's
  facades implement them (verified in `tests/substrate.rs`), ready for Askr to
  depend on the same crate.

- **Hardening + Laravel parity (v0.5.7)** — an IPC token + capability model
  and origin-scoped CORS, a default CSP, deny-by-default sidecar spawn and
  policy-gated `shell.open`, bounded/depth-checked request bodies, an authenticated
  single-instance handshake, HTTPS + streaming in the updater, and OS-keychain
  [`Secrets`](secrets.md). Plus [`Log`](logging.md), [`Config`](configuration.md),
  [`TestApp`](testing.md), the [schema builder](migrations.md) with Rust
  migrations + seeders, Eloquent-style pagination/aggregates/joins/soft
  deletes/transactions, queue retries + DLQ, typed event channels in codegen,
  asset `ETag`/`Range` caching, a cross-platform app menu, `.deb`/portable
  bundling, and CI across macOS/Linux/Windows. See the
  [changelog](../CHANGELOG.md).

- **Security + structure (v0.5.8)** — [per-command abilities](security.md#4-per-command-abilities)
  (`#[command(can = "…")]` + `App::allow_ability`), so `Capability::Commands` is
  no longer one grant over every registered command; [`Secrets`](secrets.md)
  returns a value that zeroizes on drop; `ForbiddenError` names the gate that
  refused instead of always blaming the token; `shell.rs` split into a `shell/`
  module with access control isolated in `guard`; plus `elyra::prelude` and
  `rata make:middleware`.

- **Laravel depth (v0.6.0)** — models: [`belongs_to_many`](models.md#many-to-many-belongs_to_many),
  [casts](models.md#casts), local + global [scopes](models.md#scopes) and
  [factories](models.md#factories); container: trait-object and lazy bindings;
  [domain events](events.md#domain-events-dispatcher) with `App::broadcast` to a
  typed frontend channel; [durable queues](queue.md#durable-queues);
  [test fakes](testing.md#fakes) with `App::swap`.

- **Desktop depth (v0.7.0)** — [per-command middleware](middleware.md#per-command-middleware)
  with aliases and groups; [clock-time scheduling](scheduler.md#clock-times) and
  cron, sleep- and DST-aware; [validation](validation.md) for nested input,
  arrays and the database (44 rules); [translations](i18n.md) shared by Rust and
  Svelte.

- **Resources (v0.8.0)** — [`rata make:resource`](resources.md): the commands,
  validation, events and tests for a model, `--view` for the Svelte screens,
  `--generate` for the model, migration, factory and seeder from a field list; a
  [hash router](frontend-runtime.md#routing) and a registry behind them;
  translated validation messages and [typed `$t`](i18n.md#typed-keys).

- **Live queries (v0.9.0)** — [`#[command(live)]`](live-queries.md): reads
  recorded, writes reported, the affected subscriptions re-run (coalesced,
  unchanged results skipped) and pushed to the windows watching; typed
  `live.*` stores on the frontend; live lists and detail views from
  `make:resource`.
- **AI agents (v0.10.0)** — [every app an MCP server](mcp.md): granted
  commands as tools with JSON Schemas from their types, `myapp --mcp` into the
  running app or headless, confirmation in the client, live commands as
  resources with subscriptions, an event and a channel for every call, rate
  limits, and `rata mcp install`.
- **MCP resource templates (v0.11.0)** — [live commands with arguments](mcp.md#resource-templates)
  as URIs an agent fills in and watches (`app://customers_show/{id}`),
  with completion for enums and booleans.
- **A Laravel backend (v0.12.0)** — [the desktop half of a Laravel app](backend.md):
  `Http`, `Backend` with Laravel's answers mapped (a `422` per field), Sanctum
  sign-in with the token in the keychain, live queries over the API, and
  `make:resource --backend`; CI against a real Laravel app.
- **Laravel's broadcasting in (v0.13.0)** — [changes made on the web](backend.md#broadcasting-changes-made-on-the-web)
  update the open windows: the Pusher protocol (Askr, Reverb, Pusher), live
  queries re-run, `BackendEvent`, `onBackendEvent`, and `make:resource --backend`
  following its channel; CI through Reverb and Askr.
- **Working offline (v0.14.0)** — [the last answer to read, an outbox to write](backend.md#working-offline):
  a per-user copy of every `GET`, `.queue_offline()` writes sent once with an
  `Idempotency-Key`, conflicts with keep mine / take theirs, the `connection`
  and `outbox` stores, and `make:resource --backend` offline; CI pulls the plug
  on a real Laravel app.
- **Laravel's notifications (v0.15.0)** — [`$user->notify(..)` on the desktop](backend.md#laravels-notifications):
  in the OS when the app isn't in front, a toast when it is, the unread count
  on the dock, the list read and marked everywhere (offline through the
  outbox), what was missed caught up, and `rata make:notifications`; CI
  through Reverb.
- **Coding agents (v0.16.0)** — [the framework for the agent working on the app](ai-agents.md):
  `rata ai:install` (guidelines in `AGENTS.md`, five skills, `.mcp.json`),
  `rata mcp dev` (app info, schema, migrations, the log, the guides), and
  `elyracode/elyra-backend` with Laravel Boost guidelines for the Laravel half.
- **Files (v0.17.0)** — [uploads and downloads with the Laravel backend](backend.md#files):
  multipart uploads streamed from disk, downloads streamed to it and marked,
  `ChosenFile` grants from dialogs and drops, `422`/`413` on the field,
  uploads queued offline with a copy, the `transfers` store, and a `file`
  field in `make:resource --backend`; CI against a real Laravel app.
- **Abilities (v0.18.0)** — [what the signed-in user may do, by Laravel](backend.md#what-the-user-may-do):
  `Backend::abilities()` and `Route::elyraAbilities()` (spatie or the Gate),
  `can` commands refused locally (offline too), kept current by focus,
  reconnect and `AbilitiesChanged`, `$can(..)`, and generated screens that
  hide what the user can't do; CI with spatie through Reverb.
- **The current Claude API (v0.19.0)** — the [AI SDK](ai.md)'s Anthropic driver
  on API version `2026-10-21`: no `temperature`, structured outputs instead of
  a forced tool call, paused turns resumed, `Error::Refused`, and Claude
  Sonnet 5.5 as the default model.
- **The app's assistant (v0.20.0)** — [an assistant in the app](assistant.md)
  ([RFC 0011](proposals/0011-in-app-assistant.md)): the app's commands as its
  tools through the MCP catalog and one call path, held to the signed-in
  user's abilities, confirmed in the app; Claude through
  `Route::elyraAssistant()` with the user's Sanctum token (or the user's own
  key, or `AiProvider`); the panel, the `assistant` store and the ⌘K entry;
  `rata assistant inspect`, the bundle's key check, `Ai::fake` and bearer
  tokens in the AI SDK; CI against a real Laravel app.
- **`@elyra/ui` (v0.21.0)** — [desktop components](ui.md)
  ([RFC 0012](proposals/0012-elyra-ui.md)): 31 Svelte 5 components on one
  set of design tokens, which the runtime's built-ins read too; `can`,
  Laravel's validation per field, the runtime's confirm and `live.*` tables
  built in; keyboard-first with ARIA; `make:resource --view` on them, `rata
  make:ui` to own one, a skill for coding agents, and a reference with every
  example running.
- **The assistant sees the window (v0.22.0)** —
  [RFC 0013](proposals/0013-assistant-sees-the-window.md): each turn carries
  the window's route, its live queries (only those the user's assistant may
  call) and what the app says is selected, as names and ids, never rows;
  `#[command(link = "..")]` turns a step in the panel into a link to its
  record, and `make:resource` writes it. `@elyra/ui` gains the
  `OutboxDrawer`, opened from the StatusBar.
- **More desktop controls (v0.23.0)** — from RFC 0012's "later" list:
  [`Combobox`](ui/combobox.md) (async options, a resource's `_index` as the
  source, debounced, the stale answer aborted),
  [`FileField`](ui/file-field.md) (the native dialog and a dropped file;
  `make:resource`'s file field now) and [`SplitPane`](ui/split-pane.md)
  (a keyboard-movable separator, its size kept in the settings store).
- **The Elyra Inspector (v0.24.0)** —
  [RFC 0014](proposals/0014-elyra-inspector.md): a developer's drawer in
  debug builds, compiled out of a release. An ability simulator that only
  takes away, through one mask the guard, `can`, the assistant and MCP all
  read; the window note as the assistant sees it; the window's live
  queries and calls. Also row selection in `<Table>` (told to the
  assistant), a `Combobox` for references in `make:resource`, and `Kbd`.
- **Offline, dates and ⌘K search (v0.25.0)** — the inspector's
  [Simulate offline](inspector.md#trying-the-app-offline) unplugs the
  backend for the run, so the offline copy, the outbox and broadcasting
  can be tried for real; [`DatePicker`](ui/date-picker.md) and
  [`Avatar`](ui/avatar.md) in `@elyra/ui`; and the ⌘K palette
  [searches the app's records](components.md#searching-the-apps-records),
  which `make:resource --view` registers for each resource.
- **Presence (v0.26.0)** — [RFC 0015](proposals/0015-presence.md): who else
  has a record open, on the web or the desktop, from Laravel's presence
  channels, joined once for all windows; [`<Presence>`](ui/presence.md) in
  `@elyra/ui` and `make:resource --presence`.
- **Presence in the inspector (v0.27.0)** — the drawer's Presence
  section: the joined channels, their members and windows; and presence
  tested against Reverb in the Laravel CI job.
- **Capabilities per window (v0.28.0)** — [RFC 0016](proposals/0016-window-capabilities.md):
  a window [given less](windows.md#giving-a-window-less) than the app grants,
  known by its own protocol handler; client ids bound to their window.
- **A window that opens from the tray (v0.32.0)** —
  [RFC 0019](proposals/0019-tray-popover.md): a popover under the tray icon,
  hidden on a click elsewhere, given only what it needs.
- **An app that stays in the tray (v0.33.0)** —
  [RFC 0020](proposals/0020-stay-in-tray.md): it starts with the icon only,
  runs on when its windows close, and is out of the Dock while none shows.
- **A server chosen at sign-in (v0.34.0)** —
  [RFC 0021](proposals/0021-backend-chosen-at-sign-in.md): the user's own
  server, a token from the browser, a switch between workspaces, and
  channels named from the signed-in user.
- **Signed in to more than one server (v0.35.0)** —
  [RFC 0022](proposals/0022-multiple-servers.md): several servers at once,
  one active, a switch that revokes nothing, and the offline copy and the
  outbox kept per server.
- **Private channels a window listens to (v0.36.0)** —
  [RFC 0023](proposals/0023-window-channels.md): a window listens to a
  Laravel private channel while it shows that record (an agent's run), the
  app subscribing once for all windows, again after a reconnect or a switch.
- **Updates from the backend (v0.36.0)** —
  [RFC 0024](proposals/0024-backend-updates.md): the signed-in user's server
  says what's new, the whole signed `.app` is checked by its Developer ID and
  moved into place, and Restart is a step of its own.
- **Commands and configuration (v0.37.0)** —
  [RFC 0025](proposals/0025-commands-and-configuration.md): a command's doc
  comment and ability in `bindings.ts`, `name::run` from Rust with its own
  types, and every configuration problem reported at once.
- **The running app, for the agent working on it (v0.37.0)** —
  [RFC 0026](proposals/0026-the-running-app-for-coding-agents.md): `rata mcp
  dev` reads the debug build's windows as accessibility snapshots, takes
  their pictures, and clicks and types in them.
- **The assistant's code mode (v0.38.0)** —
  [RFC 0027](proposals/0027-assistant-code-mode.md): Claude calls the app's
  tools from code in Anthropic's sandbox, each call checked as today,
  confirmations still the user's.
- **The tray's icon, and the app's (v0.39.0)** —
  [RFC 0028](proposals/0028-tray-and-icons.md): the app's own tray icon,
  drawn as a template in the macOS menu bar; its title, tooltip and icon
  changed while it runs (`Tray`); the unread count on the tray; and the
  windows' icon on Windows and Linux.
- **The bell, the account menu and the tree (v0.40.0)** — `@elyra/ui`
  gains [`NotificationBell`](ui/notification-bell.md) for Laravel's
  notifications, [`AccountSwitcher`](ui/account-switcher.md) for the
  servers a user is signed in to, and [`TreeView`](ui/tree-view.md), the
  last of RFC 0012's list but `DataGrid`.
- **Popups inside the window, and unsaved changes (v0.47.0)** — `@elyra/ui`'s
  seven popups (Dropdown, Popover, Select, Combobox, DatePicker, Tooltip,
  NotificationBell) get the collision handling
  [RFC 0012](proposals/0012-elyra-ui.md) left for later: above when there's
  more room, inside the window, not clipped by `overflow`, measured right
  inside a Modal. [`<Form>`](ui/form.md) focuses the first invalid field and
  has `bind:dirty`; [`<Modal beforeclose>`](ui/modal.md#asking-before-it-closes)
  asks before unsaved changes are lost.
- **Menus that change (v0.57.0)** —
  [RFC 0055](proposals/0055-menus-that-change.md): check items, state set
  from the page or from Rust, the system's items, nested submenus and
  entries for one platform; `.dmg` from `rata bundle`; `Stat`,
  `Sparkline`, `Progress`, `Breadcrumbs` and `DateRangePicker` in
  `@elyra/ui`.
- **The framework's own words, `rata upgrade` and charts (v0.58.0)** —
  [RFC 0056](proposals/0056-the-frameworks-own-words.md): every word of
  `@elyra/ui`, the runtime's panels and the framework's menus through the
  app's translations, English and Norwegian shipped;
  [RFC 0057](proposals/0057-rata-upgrade.md): `rata upgrade` and
  `elyra-versions-differ`; [RFC 0058](proposals/0058-elyra-charts.md):
  `@elyra/charts`.
- **Every WireCharts chart (v0.59.0)** —
  [RFC 0059](proposals/0059-all-of-wirecharts.md): all 72 of WireCharts'
  charts in `@elyra/charts`, held to WireCharts by tests, 3D from
  `@elyra/charts/gl`, and a gallery.
- **Charts that leave the app (v0.60.0)** —
  [RFC 0060](proposals/0060-exporting-a-chart.md): copy as image, PNG, SVG
  and CSV from every chart; `files.save` and `clipboard.writeImage`; a
  context menu the keyboard works.
- **Zoom, paper and PDF (v0.61.0)** —
  [RFC 0061](proposals/0061-zoom.md): a window on a long series, by the
  pointer and the keys, that the app reads and sets;
  [RFC 0062](proposals/0062-printing.md): printing the window or a part of
  it on each platform, `@elyra/ui` in its print form, ⌘P, and `pdf()`
  without a dialog; an app's SQLite database in WAL on every connection.
- **A current window (v0.72.0)** — `tao` 0.38, `wry` 0.58 and the menu,
  tray, shortcut and dialog crates that go with them.
- **What a notification is about (v0.79.0)** — a
  [click](system.md#what-a-clicked-notification-was-about) tells the page, on
  macOS also when it started the app.
- **Ask to notify (v0.78.0)** — asking the user before the first
  [notification](system.md#asking-to-notify), which on macOS waits for the
  answer.
- **Menus in the language just chosen (v0.77.0)** — a submenu with an id
  changes its title while the app runs
  ([RFC 0055](proposals/0055-menus-that-change.md)).
- **Windows where you want them (v0.76.0)** — see-through windows, a place
  per screen, files on their way in, and an Edit menu of the app's own
  (RFC 0113).
- **An assistant that costs less (v0.75.0)** — the app's assistant uses
  Claude's prompt cache.
- **Ask about a file (v0.74.0)** —
  [RFC 0112](proposals/0112-attachments-and-prompt-caching.md): attachments
  and prompt caching in the AI SDK.
- **Agents that know the framework (v0.73.0)** — skills for upgrading,
  testing, the desktop side and the AI SDK, `upgrade_notes`, and the agent
  files in every new app.
- **Where the work is (v0.71.0)** —
  [RFC 0105](proposals/0105-away.md): away, and someone in my place;
  [RFC 0106](proposals/0106-due-by.md): due by;
  [RFC 0107](proposals/0107-stages.md): a record's stage;
  [RFC 0108](proposals/0108-the-board.md): the board;
  [RFC 0109](proposals/0109-escalation.md): escalation;
  [RFC 0110](proposals/0110-time-in-stage.md): time in stage;
  [RFC 0111](proposals/0111-stuck.md): stuck.
- **Work shared out (v0.70.0)** —
  [RFC 0101](proposals/0101-approval-in-steps.md): an approval in steps;
  [RFC 0102](proposals/0102-teams.md): teams;
  [RFC 0103](proposals/0103-act-from-the-notification.md): acting from
  the notification; [RFC 0104](proposals/0104-done-and-snooze-in-the-notice.md):
  *Done* and *Snooze* in a reminder's notice.
- **What waits for me (v0.69.0)** —
  [RFC 0098](proposals/0098-waiting-for-me.md): *Waiting for me*, a list
  by its approvals; [RFC 0099](proposals/0099-for-me.md): one inbox
  across the app; [RFC 0100](proposals/0100-approve-from-where-you-are.md):
  approving from the inbox and many at once.
- **People on a record (v0.68.0)** —
  [RFC 0096](proposals/0096-assigned-to.md): assigned to, a person on a
  record; [RFC 0097](proposals/0097-approvals.md): approvals.
- **A record's story (v0.67.0)** —
  [RFC 0089](proposals/0089-a-records-history.md): a record's history;
  [RFC 0090](proposals/0090-the-apps-activity.md): the app's activity;
  [RFC 0091](proposals/0091-a-value-put-back.md): a value put back;
  [RFC 0092](proposals/0092-comments-on-a-record.md): comments on a
  record; [RFC 0093](proposals/0093-comments-everywhere.md): comments
  everywhere; [RFC 0094](proposals/0094-watching-a-record.md): watching
  a record; [RFC 0095](proposals/0095-a-reminder-on-a-record.md): a
  reminder on a record.
- **Lists that change in bulk (v0.66.0)** —
  [RFC 0082](proposals/0082-a-related-record-in-a-cell.md): a related
  record in a cell, by its name; [RFC 0083](proposals/0083-a-filter-by-a-related-record.md):
  a filter by it; [RFC 0084](proposals/0084-one-write-for-many-rows.md):
  one write for many rows; [RFC 0085](proposals/0085-the-keys-shown.md):
  the keys shown, on ⌘/; [RFC 0086](proposals/0086-many-rows-in-laravel.md):
  many rows in Laravel; [RFC 0087](proposals/0087-many-rows-deleted.md):
  many rows deleted; [RFC 0088](proposals/0088-the-trash.md): the trash.
- **Tables you work in (v0.65.0)** —
  [RFC 0073](proposals/0073-every-row-out.md): every row out of a paged
  list; [RFC 0074](proposals/0074-grouped-rows.md): grouped rows and
  subtotals; [RFC 0075](proposals/0075-pinned-columns.md): pinned columns;
  [RFC 0076](proposals/0076-views-on-the-server.md): saved views on the
  server, synced and shared; [RFC 0077](proposals/0077-every-match-selected.md):
  every match selected; [RFC 0078](proposals/0078-editing-in-the-table.md):
  editing in the table; [RFC 0079](proposals/0079-many-cells-at-once.md):
  a block pasted, filled down and undone;
  [RFC 0080](proposals/0080-a-value-for-the-selected.md): a value for the
  selected rows; [RFC 0081](proposals/0081-a-new-row-in-the-table.md): a
  new row typed at the end, or pasted as many.
- **Lists over Laravel, and targets (v0.64.0)** —
  [RFC 0071](proposals/0071-lists-over-laravel.md): a list over a Laravel
  backend filtered and totalled by the server, through the package's
  `elyraList` and a typed `make:resource --backend`;
  [RFC 0072](proposals/0072-targets.md): a goal for each category, the
  bullet chart's tick; and prompts in the user's language.
- **Lists that answer questions (v0.63.0)** —
  [RFC 0065](proposals/0065-marks.md): marks on a chart, a target, a
  threshold or a period, drawn and said;
  [RFC 0066](proposals/0066-taking-a-table-out.md): a table's rows to the
  clipboard as cells or to a CSV file;
  [RFC 0067](proposals/0067-totals.md): totals in a table's foot;
  [RFC 0068](proposals/0068-columns-the-user-picks.md): columns the user
  picks, hides and orders; [RFC 0069](proposals/0069-filters.md): filters,
  in the table and typed in `make:resource`'s commands;
  [RFC 0070](proposals/0070-saved-views.md): saved views, the app's and
  the user's own.
- **Linked charts and report pages (v0.62.0)** —
  [RFC 0063](proposals/0063-linked-charts.md): charts sharing their window
  and pointer by a name, and a selection by brush or keys, as data;
  [RFC 0064](proposals/0064-report-pages.md): `Report`, a document of
  pages with the app's header, footer and page numbers.
- **What's built, shown (v0.56.0)** — the StatusBar and an EditingDrawer
  for the files open in their own apps
  ([RFC 0038](proposals/0038-edit-externally.md)); the assistant's web
  search, its sources in the panel
  ([RFC 0051](proposals/0051-citations.md)); six edge cases from a review
  of 0.50–0.55 fixed.
- **No window required (v0.55.0)** —
  [RFC 0054](proposals/0054-gui-feature.md): the window behind a default
  `gui` feature, so a command-line twin builds without tao, wry or GTK;
  `Prepared::call` for its commands by name. With v0.54.0's locked webview
  and exit hooks, what ElyraSQL needed to move off its fork.
- **What the OS hands it, and what it leaves behind (v0.54.0)** —
  [RFC 0052](proposals/0052-open-documents.md): document types declared in
  `[[bundle.documents]]` and registered on macOS, Linux and Windows, and the
  files the OS opens delivered as `ChosenFile`s.
  [RFC 0053](proposals/0053-exit-hooks.md): exit hooks run however the app
  ends, and sidecars end with it. The webview stays on the app's page
  (`ELYRA_DEV_URL` in debug builds only, navigation and new windows
  refused). A daily Advisories workflow.
- **Sources, cited (v0.53.0)** — [RFC 0051](proposals/0051-citations.md):
  `Response::citations()`, the pages a web-search answer cites and the
  words each backs, on Anthropic and OpenAI alike. The Live AI workflow
  runs the SDK's live tests weekly and by hand against the real providers.
- **Every key, every lab (v0.52.0)** — models relate on any key, and the
  AI SDK on more than two labs. [RFC 0046](proposals/0046-pivot-columns.md):
  a pivot's own model with `using`, read as `(Role, RoleUser)`.
  [RFC 0047](proposals/0047-relations-on-any-key.md): `has_many`, `has_one`
  and `belongs_to` on a `String` or a composite key.
  [RFC 0048](proposals/0048-more-providers.md): Gemini, Groq, Mistral,
  DeepSeek, xAI, OpenRouter, Ollama and any OpenAI-shaped endpoint, each
  with its own model. [RFC 0049](proposals/0049-openai-web-search.md): web
  search on OpenAI. [RFC 0050](proposals/0050-integer-keyed-arguments.md):
  a map keyed by integers as a command argument.
- **The data, as it is (v0.51.0)** — three things that make what the app
  shows match what's there. [RFC 0043](proposals/0043-every-write-seen.md):
  with `capture_changes()`, live queries re-run on raw SQL and on other
  processes' writes, from triggers (SQLite, MySQL) or `NOTIFY` (Postgres).
  [RFC 0044](proposals/0044-composite-keys.md): composite keys, `find(&db,
  (42, 3))` and `save()` as an upsert on the key.
  [RFC 0045](proposals/0045-bigint-all-the-way.md): with `codegen_bigint()`,
  a 64-bit integer is a `bigint` in the page, small or wide.
- **The desktop half, more at home on the desktop (v0.50.0)** — five
  things a browser tab can't do. [RFC 0038](proposals/0038-edit-externally.md):
  a file on a record opens in Excel, Word or Preview, and every save goes
  back to Laravel, a conflict never over someone else's change.
  [RFC 0039](proposals/0039-optimistic-writes.md): a write marked
  `.optimistic()` shows in every window before the server answers.
  [RFC 0040](proposals/0040-the-two-halves-agree.md): `rata check --backend`
  holds the app's types against what the Laravel API answers.
  [RFC 0041](proposals/0041-quick-look.md): Space on a `<Table>` row shows
  the record beside the list, in a window that only reads.
  [RFC 0042](proposals/0042-follow-a-colleague.md): follow a colleague, who
  allows it, and go where they go.
- **The app seen while it's made (v0.49.0)** — four tools for a debug
  build and a coding agent. [RFC 0034](proposals/0034-the-state-matrix.md):
  `App::matrix` and ⌘⌥⇧E open one screen as frames side by side (dark,
  light, more contrast, without an ability, a width), and `rata mcp dev`'s
  `matrix_screenshot` shows them to the agent.
  [RFC 0035](proposals/0035-point-at-it.md): ⌘⌥-drag over part of a window,
  say what to change, and the agent gets a UI task with the picture and the
  Svelte files and lines that drew it. [RFC 0036](proposals/0036-rata-check.md):
  `rata check` checks the app as a whole, for CI and the agent.
  [RFC 0037](proposals/0037-theme-studio.md): the Theme Studio changes the
  design tokens in every window at once, with every readable pair's
  contrast checked; `tokens.css` is held to WCAG's ratios by a test.
- **Diagnostics the user can send (v0.48.0)** — [RFC 0033](proposals/0033-diagnostics.md):
  [`App::diagnostics()`](diagnostics.md) and Help → Save Diagnostics…
  write one plain-text file with the app, the system, the connection, the
  outbox, the page's errors and the end of the log, without tokens, the
  user's data or who they are. The log redacts every record and keeps the
  last 1,000 in memory; the page's uncaught errors reach it in every app.
- **The microphone (v0.46.0)** —
  [RFC 0032](proposals/0032-microphone.md): the shell records natively on
  all three platforms and hands the page a `ChosenFile`; the Laravel
  server turns it into text with its own key; `<Microphone>` is click or
  hold-to-talk. Tried on a MacBook's microphone, which found that macOS
  hands an app it won't let listen silence, not an error.
- **A token per workspace (v0.45.0)** —
  [RFC 0031](proposals/0031-a-token-per-workspace.md): every workspace's
  token and user kept per server, switched between without a sign-out,
  and a `401` ends the workspace, not the server. Found by porting Félagi
  Desktop's own session store onto it.
- **Notifications shown as the app on Windows (v0.44.0)** —
  [RFC 0030](proposals/0030-windows-app-identity.md): the app's own
  AppUserModelID (`App::identifier`), its name and icon on its
  notifications, not PowerShell's; the uninstaller takes it away.
- **Installers, and the `.exe`'s icon (v0.43.0)** —
  [RFC 0029](proposals/0029-installers.md): `rata bundle` makes a Windows
  installer (NSIS, for the user, no administrator) and a Linux AppImage,
  links the icon and version into the `.exe`, and draws every platform's
  icons from one SVG or PNG.
- **The assistant's answer as it's written (v0.31.0)** —
  [RFC 0018](proposals/0018-assistant-streaming.md): streamed into the panel
  through its tool steps, over the user's key and through Laravel.
- **Completions, record invalidation (v0.30.0)** — completions an app
  computes, over MCP and in the assistant's panel; over the backend, a write
  re-runs what showed that record
  ([RFC 0017](proposals/0017-record-invalidation.md)), after
  [measuring](live-queries.md#how-it-decides-what-to-re-run) what re-runs cost.
- **Who's editing, prompts, column widths (v0.29.0)** — [`<Presence editing>`](ui/presence.md#whos-editing):
  "Ada is editing", as Echo whispers it on the presence channel, both ways
  between the web and the desktop; prompts, over MCP and as the
  assistant's suggestions; and [column widths](ui/table.md#column-widths)
  in `<Table>`, kept with `persist`.

## Next / open

- **From the review of 0.50–0.55** — done in v0.58.0: `@elyra/charts`
  ([RFC 0058](proposals/0058-elyra-charts.md)), the framework's words
  through the app's translations
  ([RFC 0056](proposals/0056-the-frameworks-own-words.md)) and
  `rata upgrade` ([RFC 0057](proposals/0057-rata-upgrade.md)). Next, if
  apps ask: more languages for the framework's words. Every one of
  WireCharts' 72 charts as a component
  ([RFC 0059](proposals/0059-all-of-wirecharts.md), done in v0.59.0).
  Exporting a chart, as an image, to the clipboard or as CSV
  ([RFC 0060](proposals/0060-exporting-a-chart.md), done in v0.60.0).
  Zoom on a long series, with a window the app reads and sets and the
  keyboard drives ([RFC 0061](proposals/0061-zoom.md), done in
  v0.61.0). Next: linked charts, sharing their window and pointer,
  and a selection by brush or keyboard
  ([RFC 0063](proposals/0063-linked-charts.md), done in v0.62.0).
  Next: marks, a target, a threshold or a period drawn and said
  ([RFC 0065](proposals/0065-marks.md), done in v0.63.0). Next: a target
  for each category, drawn as the bullet chart's tick and said as met or
  not ([RFC 0072](proposals/0072-targets.md), done in v0.64.0).
- **Desktop and web, with a Laravel backend** — the web half is Laravel (on
  [Askr](https://github.com/kwhorne/askr)). After [RFC 0005](proposals/0005-laravel-backend.md)
  (v0.12.0: sign-in, the API, its errors) and [RFC 0006](proposals/0006-laravel-broadcasting.md)
  (v0.13.0: Laravel's broadcasting in, so a change on the web updates the open
  windows) and [RFC 0007](proposals/0007-offline-and-sync.md) (v0.14.0:
  working offline, with an outbox that syncs back). Then
  [RFC 0008](proposals/0008-laravel-notifications.md) (v0.15.0: Laravel's
  notifications on the desktop) and [RFC 0009](proposals/0009-files.md)
  (v0.17.0: files, up and down) and [RFC 0010](proposals/0010-laravel-abilities.md)
  (v0.18.0: what each user may do, by Laravel). Next:
  [RFC 0011](proposals/0011-in-app-assistant.md) (v0.20.0: an assistant in the
  app, over its own commands and the user's abilities). Next:
  [RFC 0012](proposals/0012-elyra-ui.md) (v0.21.0: `@elyra/ui`, desktop
  components for Svelte that know the app). Next:
  [RFC 0013](proposals/0013-assistant-sees-the-window.md) (v0.22.0: the
  assistant sees the window it's asked from, and its steps link to the
  records they touched). Next:
  [RFC 0014](proposals/0014-elyra-inspector.md) (v0.24.0: a developer's
  drawer in debug builds, with an ability simulator that only takes away,
  the window as the assistant sees it, the live queries and the calls).
  Next: [RFC 0015](proposals/0015-presence.md) (v0.26.0: presence, who else has
  a record open, on the web or the desktop, from Laravel's presence
  channels). Next: [RFC 0076](proposals/0076-views-on-the-server.md)
  (done in v0.65.0: a list's saved views on the server, the user's on
  every machine and the team's shared, `Route::elyraViews()`). Next:
  [RFC 0086](proposals/0086-many-rows-in-laravel.md) (done in v0.66.0: a set of
  many rows answered by the package, `elyraUpdateMany`, each row's policy
  checked).

- **`@elyra/ui`** — taking a table out: copy rows (⌘C, as cells in a
  spreadsheet), copy the table, save it as CSV
  ([RFC 0066](proposals/0066-taking-a-table-out.md), done in v0.63.0). Totals
  in the table's foot, a column's sum, mean or count, printed and copied
  with it ([RFC 0067](proposals/0067-totals.md), done in v0.63.0). Columns the
  user picks, shown, hidden and in their order, kept per table
  ([RFC 0068](proposals/0068-columns-the-user-picks.md), done in v0.63.0).
  Filters, a column's own, in the table and in `make:resource`'s commands
  ([RFC 0069](proposals/0069-filters.md), done in v0.63.0). Next: saved
  views, a list's filters, sort and columns kept by name, the app's and
  the user's ([RFC 0070](proposals/0070-saved-views.md), done in v0.63.0).
  Next: lists over a Laravel backend, their filters sent and served, and
  their totals the server's ([RFC 0071](proposals/0071-lists-over-laravel.md), done in v0.64.0).
  Next: every row of a paged list out, fetched page by page with progress
  and a cancel ([RFC 0073](proposals/0073-every-row-out.md), done in v0.65.0).
  Next: grouped rows, a group's subtotals on its header, a paged list's
  from the server ([RFC 0074](proposals/0074-grouped-rows.md), done in v0.65.0).
  Next: pinned columns, the ones a row is known by kept in view while the
  rest scroll, and its actions at the end ([RFC 0075](proposals/0075-pinned-columns.md), done in v0.65.0).
  Next: every match selected, a paged list's selection widened from the
  page to all that match, fetched with progress, its rows copied and
  totalled ([RFC 0077](proposals/0077-every-match-selected.md), done in v0.65.0).
  Next: editing in the table, a cell changed where it is, with a
  spreadsheet's keys and the app's update command
  ([RFC 0078](proposals/0078-editing-in-the-table.md), done in v0.65.0).
  Next: many cells at once, a block pasted, filled down and undone, a
  row's changes one write ([RFC 0079](proposals/0079-many-cells-at-once.md), done in v0.65.0).
  Next: a value for the selected rows, one column set for every row
  selected, from the selection bar or ⌘Enter ([RFC 0080](proposals/0080-a-value-for-the-selected.md), done in v0.65.0).
  Next: a new row in the table, typed at the end or pasted as many, with
  the filters' values ([RFC 0081](proposals/0081-a-new-row-in-the-table.md), done in v0.65.0).
  Next: a related record in a cell, shown by its name and picked by
  searching ([RFC 0082](proposals/0082-a-related-record-in-a-cell.md), done in v0.66.0).
  Next: a filter by a related record, picked by searching and sent as
  its keys ([RFC 0083](proposals/0083-a-filter-by-a-related-record.md), done in v0.66.0).
  Next: one write for many rows, a column set for thousands in calls of
  500 ([RFC 0084](proposals/0084-one-write-for-many-rows.md), done in v0.66.0).
  Next: the keys shown, a sheet of the shortcuts that work where the
  user is, on ⌘/ ([RFC 0085](proposals/0085-the-keys-shown.md), done in v0.66.0).
  Next: many rows deleted, the selection's Delete asked once and sent
  in chunks ([RFC 0087](proposals/0087-many-rows-deleted.md), done in v0.66.0).
  Next: the trash, soft-deleted rows seen and restored, and a delete
  undone ([RFC 0088](proposals/0088-the-trash.md), done in v0.66.0).
  Next: a record's history, who changed what and when, a set's rows
  as one batch ([RFC 0089](proposals/0089-a-records-history.md), done in v0.67.0).
  Next: the app's activity, every record's history in one place, by
  who, what and when ([RFC 0090](proposals/0090-the-apps-activity.md), done in v0.67.0).
  Next: a value put back from the history, a line's or a batch's, only
  where nobody changed it since ([RFC 0091](proposals/0091-a-value-put-back.md), done in v0.67.0).
  Next: comments on a record, the conversation beside its history, with
  mentions that notify ([RFC 0092](proposals/0092-comments-on-a-record.md), done in v0.67.0).
  Next: comments in the activity, offline through the outbox, and one
  *Activity* card for both ([RFC 0093](proposals/0093-comments-everywhere.md), done in v0.67.0).
  Next: watching a record, told when it changes or is commented on, one
  notice per act ([RFC 0094](proposals/0094-watching-a-record.md), done in v0.67.0).
  Next: a reminder on a record, "remind me about this on Friday", told by
  the OS locally and by Laravel's notifications ([RFC 0095](proposals/0095-a-reminder-on-a-record.md), done in v0.67.0).
  Next: assigned to, a person on a record, picked from the people who
  may see it, told when given it, and *Assigned to me* ([RFC 0096](proposals/0096-assigned-to.md), done in v0.68.0).
  Next: approvals, a record sent to someone to approve, undone by a
  change after, kept in the history ([RFC 0097](proposals/0097-approvals.md), done in v0.68.0).
  Next: *Waiting for me*, a list filtered by its approvals, and the state
  on each row ([RFC 0098](proposals/0098-waiting-for-me.md), done in v0.69.0).
  Next: *For me*, one inbox across the app: waiting for my approval,
  assigned to me, reminders due, with a count ([RFC 0099](proposals/0099-for-me.md), done in v0.69.0).
  Next: approving from where you are, in the inbox and many at once from
  the list, by the same rules ([RFC 0100](proposals/0100-approve-from-where-you-are.md), done in v0.69.0).
  Next: an approval in steps, one after another and by the model's rule,
  a decline ending it and a change starting it again ([RFC 0101](proposals/0101-approval-in-steps.md), done in v0.70.0).
  Next: teams, a record given to a group and taken by one of them, the
  inbox's *For my teams*, a team as an approval step ([RFC 0102](proposals/0102-teams.md), done in v0.70.0).
  Next: acting from the notification, *Approve* in the OS's notice, the
  app's own actions by the notice's kind ([RFC 0103](proposals/0103-act-from-the-notification.md), done in v0.70.0).
  Next: *Done* and *Snooze* in a reminder's notice, locally and over
  Laravel ([RFC 0104](proposals/0104-done-and-snooze-in-the-notice.md), done in v0.70.0).
  Next: away, and someone in my place, a stand-in deciding approvals for
  the person away, kept on the row ([RFC 0105](proposals/0105-away.md), done in v0.71.0).
  Next: due by, a date on a record's work, overdue first in the inbox,
  the person assigned told before it's late ([RFC 0106](proposals/0106-due-by.md), done in v0.71.0).
  Next: a record's stage, the stages and the ways between them, closed
  ones out of the inbox, a stage that needs an approval ([RFC 0107](proposals/0107-stages.md), done in v0.71.0).
  Next: the board, a list by its stages, a card dragged from one to the
  next, closed stages folded ([RFC 0108](proposals/0108-the-board.md), done in v0.71.0).
  Next: escalation, someone else told when work waits too long, an
  overdue record or an approval, and *Escalated to me* in the inbox
  ([RFC 0109](proposals/0109-escalation.md), done in v0.71.0).
  Next: time in stage, each move kept, since when on the card and the
  badge, a stale stage marked, the times per stage and the cycle time
  ([RFC 0110](proposals/0110-time-in-stage.md), done in v0.71.0).
  Next: stuck, someone told when work sits in a stage too long, a
  stage's `'escalate'`, once per stay, in *Escalated to me*
  ([RFC 0111](proposals/0111-stuck.md), done in v0.71.0).
- **Codegen** — `bigint` per field, if apps ask for it. (`bigint` all the
  way shipped in v0.51.0, [RFC 0045](proposals/0045-bigint-all-the-way.md);
  maps keyed by integers, in results and as arguments, in v0.52.0,
  [RFC 0050](proposals/0050-integer-keyed-arguments.md).)
- **Models** — `belongs_to_many` with keys other than `i64`, if apps ask
  for it. (Pivot columns and relations on any key shipped in v0.52.0,
  [RFC 0046](proposals/0046-pivot-columns.md) and
  [RFC 0047](proposals/0047-relations-on-any-key.md); composite keys in
  v0.51.0, [RFC 0044](proposals/0044-composite-keys.md).)
- **AI SDK** — attachments and prompt caching
  ([RFC 0112](proposals/0112-attachments-and-prompt-caching.md), done in
  v0.74.0). Next: conversations kept in the app's database, effort,
  and approval of a tool's call in the SDK itself. The providers' keys as
  repository secrets, so the Live AI
  workflow tests something, and the first live run confirms how OpenAI
  counts citation positions. Citations from web fetch; a native Gemini
  driver, if apps ask for what only it has. (More providers and web search
  on OpenAI shipped in v0.52.0, [RFC 0048](proposals/0048-more-providers.md)
  and [RFC 0049](proposals/0049-openai-web-search.md); citations and the
  Live AI workflow in v0.53.0, [RFC 0051](proposals/0051-citations.md).)
- **kver from Tauri** — what's left the port needs: menus that change,
  [RFC 0055](proposals/0055-menus-that-change.md), implemented for v0.57.0:
  check items, items enabled and labelled at runtime from the page or Rust,
  the system's own items (Cut, Copy, Paste, …), nested submenus and items
  for one platform. `.dmg` from `rata bundle`, in v0.57.0. (Document
  types and opening them shipped in v0.54.0,
  [RFC 0052](proposals/0052-open-documents.md).)
- **Live queries** — over SQLite, finer invalidation than per table (rows,
  or the query's own `WHERE`) if measurements ask for it
  (`LiveRegistry::stats()`; over the backend it's per record since
  [RFC 0017](proposals/0017-record-invalidation.md)). Database change
  capture, which also catches raw SQL and other processes, shipped in
  v0.51.0 ([RFC 0043](proposals/0043-every-write-seen.md)).
- **Printing** — the page, a part of it, and a PDF without a dialog;
  `@elyra/ui` in its print form; ⌘P from the menu
  ([RFC 0062](proposals/0062-printing.md), done in v0.61.0). Report
  pages, with the app's own header, footer and page numbers
  ([RFC 0064](proposals/0064-report-pages.md), done in v0.62.0).
- **Dogfood** — port a real app to pressure-test the DX.
- **Installers, next** — an MSI (WiX), for organisations that deploy by
  Group Policy, and Flatpak, if apps ask for them. NSIS and AppImage
  shipped in v0.43.0 ([RFC 0029](proposals/0029-installers.md)).
- **Capabilities per window** — shipped in v0.28.0
  ([RFC 0016](proposals/0016-window-capabilities.md)), and
  `WindowConfig::read_only()` in v0.50.0
  ([RFC 0041](proposals/0041-quick-look.md)). Next, if apps ask for it:
  events scoped per window.

## Out of scope

Elyra is a framework, not a release pipeline. It deliberately does **not** handle
code signing, Apple ID / Developer ID, notarization, or building and shipping
binaries — those belong to each application's own release process. `rata bundle`
makes the packages (an ad-hoc-signed `.app`, a `.deb` and an AppImage, an
installer `.exe`); signing them (Developer ID and notarization, Authenticode)
and shipping them is the app's responsibility.

The updater is the same: it provides verified download + apply primitives, but
generating keys, signing artifacts, and hosting the manifest are the app's job,
not the framework's.

## Known sharp edges

- Events use HTTP-style long-poll over the custom protocol (wry's async
  responder is one-shot). One connection is multiplexed across channels.
- macOS requires the webview on the main thread; the tokio runtime is kept
  separate and every request is spawned onto it.
- The `#[command]` macro handles neither generics nor `Option<Ctx>` — deliberate.
- `rata dev` relies on cross-origin `fetch` (Vite's `http://localhost:5173` →
  the app's origin); CORS is set for exactly that origin. CI walks through it
  on macOS, Linux and Windows.
