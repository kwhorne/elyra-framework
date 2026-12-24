## Elyra Framework

This is an [Elyra Framework](https://elyracode.com/framework) app: a Rust
backend and a Svelte 5 frontend in one desktop binary, with Laravel's
ergonomics. `rata` (Ratatosk) is its CLI, like Artisan. `elyra.toml` at the
root names the app crate, the frontend folder and the database.

### Ask the project, not your memory

- The `elyra-framework` MCP server (`rata mcp dev`) has `search_docs` (the
  framework's guides, for this version), `app_info` (commands, abilities,
  models, features), `database_schema`, `migration_status`, `last_error`,
  `read_log_entries`, `upgrade_notes` and `list_commands`. Use `search_docs`
  before writing framework code you aren't sure of: the API is not Tauri's
  or Laravel's, and what you remember may be another release's.
- After adding or changing commands, abilities, the assistant or MCP, run
  `app_check` (`rata check`) and fix what it finds: an ability nothing
  grants, a write any page can call, a tool that writes without asking,
  stale bindings. Allow a finding in `elyra.toml`'s `[check]` only with
  the developer, and with the reason.
- While the app runs in a debug build (`rata dev`), the same server sees it:
  `window_snapshot` (the window as an accessibility tree, with refs),
  `window_act` (click, type, press, select, scroll, navigate by ref),
  `window_screenshot`, `matrix_screenshot`, `app_windows` and `app_calls`.
  Look after changing a view instead of asking what it looks like, and take
  a `matrix_screenshot` after changing its layout, colours, or what it
  shows by ability: it shows the screen light and dark, with more
  contrast, and without the abilities the app's frames take away.
- When the developer says "the task" or "what I pointed at", call
  `ui_tasks`: what they pointed at in the running app, with the file and
  line that drew it. Mark each one done with `ui_task_done` and a one-line
  summary; the app shows it to them.
- The skills have the details. Load the one for the task:
  - `elyra-commands`: commands, abilities, validation, middleware, events
  - `elyra-models-and-migrations`: models, queries, relations, migrations
  - `elyra-resources`: a table's list, form and detail from `make:resource`
  - `elyra-live-queries`: lists and counts that update themselves
  - `elyra-laravel-backend`: signing in, a Laravel API, broadcasting, offline
  - `elyra-ui`: screens from `@elyra/ui`
  - `elyra-desktop`: windows, menus, tray, shortcuts, files, printing, jobs
    in the background, settings, shipping
  - `elyra-ai-sdk`: calling a language model
  - `elyra-testing`: `TestApp` and the fakes
  - `elyra-upgrading`: moving the app to a newer Elyra

### Commands

- A command is an `async fn` with `#[command]`, registered with
  `commands![..]` on `App::commands`. Its first parameter is always the
  `Ctx` (`_ctx` when unused). Arguments and the return type implement serde
  and `specta::Type`.
- Return `elyra::Result<T>` when it can fail: `?` turns a `ValidationErrors`
  bag into a `ValidationError` in the frontend, fields intact, and a database
  error into a command error. `elyra::Error::command(msg)` and
  `Error::with_kind(kind, msg)` cover the rest.
- `#[command(can = "posts.delete")]` gates a command behind an ability. The
  webview is denied until the app grants it (`App::allow_ability(..)` /
  `allow_abilities`). Rust callers (tests, providers, jobs) aren't gated.
- `#[command(middleware = ["auth"])]` names middleware registered with
  `App::middleware_alias` / `middleware_group`; an unknown name stops the app
  at startup. Global middleware is `App::middleware(..)`, outermost first.
- `#[command(live)]` makes a command a live query: the frontend subscribes and
  gets a new result whenever what it read changes. A live command only reads.
- Rust calls a command as `name::run(ctx, ..).await`: the function itself,
  without middleware, `can` or rate limits (those limit the webview). Test
  the pipeline with `TestApp::invoke`. A `///` doc comment on a command
  is its JSDoc in `bindings.ts` and its MCP tool's description.

### Services

- `App::bind(value)` / `bind_as::<dyn Trait>(Arc::new(..))` /
  `bind_lazy(..)` put singletons in the container; commands resolve them with
  `ctx.get::<T>()` (panics if unbound) or `ctx.try_get::<T>()`.
- A `Provider` wires a slice of the app: `register` binds (don't resolve
  anything there), `boot` runs with the full `Ctx`.
- Domain events: `ctx.dispatch(event).await`, listened to with
  `App::listen(|e: E, ctx| async move { .. })`. `App::broadcast::<E>("chan")`
  forwards one to the frontend as a typed channel. Push values to the
  frontend with `ctx.get::<EventBus>().emit("chan", &value)`.
- Tests swap a service for a fake with `App::swap(..)` (`Queue::fake()`,
  `Storage::fake()`, `Dispatcher::fake()`, `Http::fake(..)`, …).

### Data (the `database` feature)

- `#[derive(Model)]` with `#[model(table = "..", timestamps, soft_deletes)]`
  is Active Record over the `Database`: `find`, `all`, `insert`, `save`,
  `update`, `delete`, and `Model::query()` with `where_eq`, `where_in`,
  `order_by`, `limit`, `get`, `first`, `paginate`. Column names are validated,
  values are bound. `bool` fields are `INTEGER` 0/1 columns.
- Migrations are `migrations/<version>_<name>.sql` (+ `.down.sql`), or a
  `RustMigration` built with `Schema` and registered with `App::migrations`.
  Never edit a migration that has run: add a new one.
- Write through the model layer, so live queries see the change. After raw
  SQL, report it: `db.touch("table")` or `ctx.invalidate("table")`.

### The app's configuration

- `App::problems()` lists what's wrong with the configuration (a missing
  feature, an empty `why`, an icon that can't be read, an updater that
  can't verify). With any, `run()` stops before a window opens and prints
  them all. Read them; don't work around one.
- `App::identifier("com.example.notes")` (as `[bundle] identifier`) is the
  app's id: Windows shows its notifications under it. `App::icon(Icon::png(..))`
  is the windows' icon; `TrayConfig::icon(..)`, `.template()` and
  `.icon_named(..)` are the tray's. `App::stay_in_tray()` keeps the app
  running when its main window closes: that window is hidden, not closed.
- The webview's capabilities: `App::allow_frontend(Capability::..)` grants
  an opt-in one (`StoreClear`, `UpdaterInstall`, …), `deny_frontend` takes
  one away. `App::microphone(why)` grants `Microphone` itself (below), and
  `App::diagnostics()` grants `Diagnostics`.

### Logging and diagnostics

- Log with `elyra::info!` / `warn!` / `error!` (`target: "sync", ..` to
  name it), not `println!`. Every record is redacted before it's written
  (tokens, `Authorization`, `password=`, a signed URL's query), and the
  last 1,000 are kept in memory.
- `App::diagnostics()` (the `system` feature) adds Help → Save
  Diagnostics…: one plain-text file with the versions, the system, the
  connection, the outbox, the page's errors and the end of the log, for the
  user to send. `diagnostics_with(|d| { d.section("Sync", ..); })` adds the
  app's own; never put the user's data or who they are in one. From the
  page: `diagnostics.save()` / `diagnostics.text()` in `@elyra/runtime`.
- The page's uncaught errors are logged with the target `page`, in every
  app: `last_error` finds an exception a component threw.

### The microphone (the `microphone` feature)

- `App::microphone("Notes uses the microphone to let you dictate.")`: the
  `why` is what macOS shows the user, and `rata bundle` writes it in the
  `.app`. The shell records, not the page (`getUserMedia` isn't there), and
  hands back a `ChosenFile`, a 16 kHz mono WAV.
- In Svelte, `<Microphone ontext={(text) => ..} language="no" />` from
  `@elyra/ui` records and transcribes; `onrecorded(file)` gets the file.
- Transcription goes through the server: `Backend::transcription()` with
  `Route::elyraTranscription()` on Laravel, which holds the OpenAI key (it
  needs the `ai` feature). Never put a provider key in the app.
- Tests: `.swap(Microphone::fake(rate, channels, samples))` and
  `Ai::fake(AiFake::new().transcript("…"))`. A recording of exact zeros is
  an error (macOS keeping the microphone from the app), and so is one under
  a tenth of a second.

### Files

- A command that reads or writes a file the frontend names takes an
  `elyra::files::ChosenFile`, never a `String` path: `dialog.open`,
  `dialog.save` and `onFileDrop` return them, and one decodes only from what
  the user chose in this run. `file.path()` / `file.name()`; Rust code grants
  its own files (and tests stand in for the user) with
  `ChosenFile::from_path(..)`, `for_saving(..)` and `folder(..)`.
- `Http` (and `Backend`) send files with `.attach(name, &file)` (multipart,
  streamed from disk) beside `.field(..)` / `.fields(&struct)`, and save an
  answer with `.download_to(..)` / `.download_into(..)`, streamed to disk.

### The frontend

- After changing a command's signature or any type it uses, run
  `rata codegen`: it rewrites the typed `api.*`, `live.*` and channel helpers
  in the bindings file. Don't edit that file by hand.
- Call commands through `api.*` from the bindings; `live.*` gives a store for
  each live command.
- Build screens from `@elyra/ui` (`Button`, `Form`, `Field`, `Input`,
  `Select`, `Table`, `Modal`, `Tabs`, `AppShell`, …): they read the
  `--elyra-*` tokens, so add no colours, and they already handle Laravel's
  validation errors (`Form`), live pages (`Table`) and the user's abilities
  (`can="…"`). `rata make:ui <Component>` copies one into the app to change.

### Which `rata` command

- `rata make:resource <Model> --generate <fields>` for a new table with its
  list, form and detail; `rata make:resource <Model>` for a model you have.
  It writes the resource folder and the registries; `main.rs` is wired once.
- `rata make:command|make:model|make:provider|make:middleware <name>` for
  single files; `rata make:migration <name> [--rust]` for a migration.
- `rata migrate`, `migrate:status`, `migrate:rollback`; `ELYRA_SEED=1 cargo run`
  seeds.
- `rata dev` runs the app with hot reload; `rata build` and `rata bundle`
  release it (`.app` on macOS; `.deb` and an AppImage on Linux; an `.exe`
  and an NSIS installer on Windows).
- `rata upgrade` moves the app to a newer Elyra: the crates, the npm
  packages and the Laravel package together, and these guidelines and skills
  with them. Follow `elyra-upgrading`; never change one of the versions
  alone.
- rata never edits `main.rs` or `Cargo.toml`: it prints the lines to add.
  Only `rata upgrade` changes `Cargo.toml`, and only Elyra's version there.

### Checks

- `cargo test` runs the app's tests: `TestApp::new(App::new()..)` drives the
  real pipeline without a window (`invoke`, `invoke_ok`,
  `invoke_validation_errors`, `live`, `mcp()`).
- `cargo clippy --all-targets -- -D warnings` and `cargo fmt` before you're
  done.
- In a workspace with more crates, add `--workspace` to `cargo test` and
  `cargo clippy`, and `--all` to `cargo fmt`: without it only the app's own
  crate is checked. The project's CI file says what has to pass.
