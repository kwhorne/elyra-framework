# Resources — `rata make:resource`

A *resource* is the vertical slice a desktop app needs for each kind of record:
a list you can search and page through, a form with validation, a detail view,
delete with a confirmation — and the Rust commands, tests, model and migration
behind them. `rata make:resource` writes it, typed end to end, using the
framework's own safety rails. The code is yours afterwards: it's the reference
for how you're meant to do this in Elyra, not a runtime you configure.

This guide goes from a fresh project to a working customer list. The CLI
reference is in [docs/cli.md](cli.md#rata-makeresource); the design and its
decisions are in [RFC 0001](proposals/0001-make-resource.md).

## Three tiers

```bash
rata make:resource Customer               # commands, validation, events, tests — for your model
rata make:resource Customer --view        # + the Svelte screens
rata make:resource Customer --generate …  # + the model, migration, factory, seeder
```

Start with `--generate` for a new table; use the first two on a model you've
written yourself. With `--backend /api/customers` the table is a Laravel
app's, and the commands call its API; see
[`make:resource --backend`](backend.md#makeresource---backend).

## 1. A project with a database

```bash
rata new crm && cd crm
```

A resource needs the `database` feature, `serde_json`, and `tokio` for the
tests. `make:resource` checks and prints the exact lines if they're missing —
it doesn't edit `Cargo.toml`:

```toml
[dependencies]
elyra = { …, features = ["database"] }
serde_json = "1"

[dev-dependencies]
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

## 2. Generate

```bash
rata make:resource Team --generate name:string:unique
rata make:resource Customer --generate \
    name:string email:email:unique 'phone:string?' active:bool=true \
    team_id:references:Team
```

A field is `name:type[:modifier…][?][=default]` — the table of types is in
[the CLI docs](cli.md#--generate). In zsh, quote a field with `?`.

Generate a parent before the resources that reference it: `references:Team`
needs `Team` to exist, and the migrations run in the order you generate them.

## 3. Wire it once

The first resource prints what `main.rs` needs, and it's the last edit you
make there — every later resource is picked up by the registry:

```rust
mod resources;

App::new()
    .database("sqlite://crm.db?mode=rwc")
    .commands(resources::commands())
    .migrations(resources::migrations())
    .seeders(resources::seeders())
    .allow_abilities(resources::abilities())
    // …
```

`allow_abilities` is deliberate: each command is gated by an ability
(`customers.view`, `.create`, `.update`, `.delete`), denied until the app grants
it. Grant fewer to make a read-only app, or generate with `--no-abilities` for
a prototype.

## 4. Test, migrate, seed

```bash
cargo test resources::                   # the generated tests, on throwaway SQLite files
rata migrate                             # create the tables
ELYRA_SEED=1 cargo run                   # 20 teams, 20 customers
```

The tests run the real migrations and cover the whole slice: create, list,
show, update and delete; search, the sort allowlist, paging and its cap;
validation on create *and* update; `unique` (which skips the row being saved)
and `exists`; the domain events; that the list and the record are live (a
write pushes the new result); and that every command needs a granted ability.

## 5. Run it

```bash
rata codegen                              # the typed api.* the views call
rata dev
```

**Customers** and **Teams** are in the nav. `#/customers` lists them,
`#/customers/new` creates one, `#/customers/12` shows one and
`#/customers/12/edit` edits it. In the [⌘K palette](components.md#searching-the-apps-records),
typing a name finds the customer, and Enter opens it.

## What you got

```
src/resources/mod.rs                     the registry — rata's, regenerated
src/resources/customer/
    mod.rs                               what the resource contributes
    model.rs                             #[derive(Model)] Customer + impl Factory
    migration.rs                         CreateCustomersTable
    seeder.rs                            CustomerSeeder
    commands.rs                          the five commands, input/query types, events
    tests.rs                             TestApp tests
app/src/resources/index.js               the frontend registry — rata's, regenerated
app/src/resources/customers/
    index.js                             routes, nav entry, ⌘K search
    Index.svelte  Form.svelte  Show.svelte
```

Everything under a resource's folder is yours to change; the two registries
are rata's (their first line says so, and rata refuses to overwrite one that
doesn't). After deleting a resource folder by hand, `rata resources:sync`
rebuilds them.

### The commands

| Command | Ability | What it does |
|---|---|---|
| `customers_index(query)` | `customers.view` | **live** — search over the text columns, filter by column (`CustomerFilters`), sort by an allowlisted column, a page (at most 100 rows) |
| `customers_show(id)` | `customers.view` | **live** — one record, or "customer 12 not found" |
| `customers_store(input)` | `customers.create` | validate, insert, dispatch `CustomerCreated` |
| `customers_update(id, input)` | `customers.update` | validate (the same rules), update, dispatch `CustomerUpdated` |
| `customers_destroy(id)` | `customers.delete` | delete — a soft delete if the model has `soft_deletes` — and dispatch `CustomerDeleted` |

`CustomerInput` is what a form may set: no key and no timestamps, so a request
can't set them. Its fields are all optional, so a missing one comes back as a
validation message rather than a decode error. Validation messages go through
the app's `Translator` when it has one.

The two reads are [live commands](commands.md#live-commands-live): the views
subscribe to them, and Rust re-runs them whenever a write changes what they
read — in this window, another window, or a background job — so no view
reloads by hand.

The events are the hook for everything else — an audit log or a
notification:

```rust
App::new().listen(|e: CustomerCreated, ctx: Ctx| async move {
    ctx.get::<AuditLog>().record("customer created", e.customer.id)
});
```

#### Its filters

`customers_index` takes `filters` (RFC 0069), a struct of the fields the
list can filter by, each optional: a text field contains its text
(ignoring case), a number is a range (`{ min, max }`), a date a span of
days (`{ from, to }`), a `bool` one of yes and no. A field the struct
doesn't have, or a value of the wrong type, is dropped by serde and never
reaches SQL; references, files and JSON fields have none. Add or take away
a filter in `CustomerFilters` and its line in `customers_index`.

#### Its groups

`customers_index` takes `group` too (RFC 0074): a column from `SORTABLE`
orders the page by it first, and `Query::paginate_grouped` answers the
page's `groups`, each group on it with its count over every match, so the
list's header says a group's whole where the page cuts it. Anything else
isn't a group. The view lets the user group by the columns it filters by
(`groupable` on each); over a Laravel backend the controller's
`elyraList` takes the same columns in `groups`, which rata prints.

### The views

They're built from [`@elyra/ui`](ui.md) ([RFC 0012](proposals/0012-elyra-ui.md)),
so they look like the rest of the app and need no styles of their own.

- **Index** — a [`Table`](ui/table.md) over the live list:
  search once typing pauses, sortable headers, a filter on each column
  (text, a range of numbers or days, yes or no, [RFC 0069](proposals/0069-filters.md)),
  columns the user picks and resizes, the user's own saved views (in the
  route's `?view=`, [RFC 0070](proposals/0070-saved-views.md)), paging,
  *Copy table* and *Save as CSV…* of every row the user's query matches,
  fetched page by page ([RFC 0073](proposals/0073-every-row-out.md)),
  rows grouped by a filtered column from its header's menu, each group
  with its count ([RFC 0074](proposals/0074-grouped-rows.md)),
  rows that open by click or keyboard, and delete behind a confirm. Loading, a failure and an
  empty list each show as such. A customer added or edited in another window
  appears without a reload.
- **Form** — a `Card` with a `Form`: each field's control follows its type
  (`Input`, `Textarea`, `Checkbox`), and a validation failure, from the
  command or from Laravel, lands under its field. A required field is marked.
- **Show** — the record in a `Card`, with edit and delete. It's live too: an
  edit elsewhere shows up, and a delete elsewhere turns it into "not found".
- **A reference** (`team_id:references:Team`) whose parent has its own
  resource is picked in a [`Combobox`](ui/combobox.md) that searches the
  parent's `teams_index` as the user types and shows the team's name. The
  detail view shows the name, live from `teams_show`, as a link to
  `/teams/{id}`. The name is the parent's first text field. A parent
  without a resource (no `teams_index` and `teams_show` in
  `src/resources/team/commands.rs`) stays a number field. A user who may
  not view teams sees the id.

The app needs `@elyra/ui` (`rata new` adds it). An app made before 0.21
adds it to `app/package.json` and imports `@elyra/ui/tokens.css` in
`main.js`; `make:resource --view` says so and stops until then. Views
generated before keep working as they are.

With a `lang/en.json`, every label is a `$t("customers.…")` key, and their
English defaults are added to the file (one `"customers"` key; nothing else is
touched). Translate them in your other locales.

### Edited in the list

`--inline` (with `--view` or `--generate`) writes a list whose cells are
changed where they are ([editing in the table](ui/table.md#editing-in-the-table),
[RFC 0078](proposals/0078-editing-in-the-table.md)):

```sh
rata make:resource Invoice --generate customer:string amount:float due:date paid:bool --inline
```

- The columns after the first get `edit` by their field: text, a number,
  a date, a checkbox. The first still opens the record, and a file, a
  parent, long text and JSON aren't edited in the list. Neither is a
  field whose column has another name than the field.
- `oneditrow` calls `{plural}_update` once for a row's changes, with the
  rest of the input as the row has it (`inputOf(row)`), so a field's 422
  shows on its cell, and a block pasted into the list is one update a row
  ([many cells at once](ui/table.md#many-cells-at-once)).
- A parent with its own resource is shown by its name in every list
  (`ref`, [a related record](ui/table.md#a-related-record)), filtered by
  searching it (`filter: "ref"`, sent as its keys), and with `--inline`
  picked by searching its list.
- The first column is typed in the list's [new row](ui/table.md#a-new-row)
  (`create`): a row made there, or pasted there as many, is
  `{plural}_store` with the form's blank input and what was typed, and
  ⌘Z takes it back through `{plural}_destroy`.
- Over a backend, a write queued offline is done as far as the list goes,
  and with abilities, `editable` asks for `{plural}.update`, the new row
  for `{plural}.create`, and its undo for `{plural}.delete`.
- A column set for many selected rows is one `{plural}_update_many(ids,
  patch)` for 500 at a time ([RFC 0084](proposals/0084-one-write-for-many-rows.md)):
  only the fields given, each row validated as its update, the ones that
  pass in one `UPDATE`. Over a backend it's `PATCH /api/{plural}` with
  `{ ids, values }`, answered by the package's `elyraUpdateMany` ([many
  rows at once](backend.md#many-rows-at-once)); rata prints the method.
- Many rows deleted are one `{plural}_destroy_many(ids)` for 500 at a time
  ([RFC 0087](proposals/0087-many-rows-deleted.md)): each found, the ones
  there deleted in one statement (softly, with `soft_deletes`). Over a
  backend it's `DELETE /api/{plural}` with `{ ids }`, answered by the
  package's `elyraDestroyMany`. A list with `select` gives it to the table
  as `ondeletemany`.
- A model with `soft_deletes` has a trash ([RFC 0088](proposals/0088-the-trash.md)):
  the index's `trashed` (`"with"`, `"only"`) and `{plural}_restore_many(ids)`;
  over a backend, `trashed` sent to `elyraList` and `POST
  /api/{plural}/restore`, answered by `elyraRestoreMany`.

### A record's history

`--history` keeps who changed what, and when ([RFC 0089](proposals/0089-a-records-history.md)):

```sh
rata make:resource Invoice --generate number:string status:string amount:float --history
```

- The model gets `history` ([history](models.md#history)): each create,
  update, delete and restore a line, a set of many rows' lines under one
  batch.
- `{plural}_history(id, before)` reads a record's lines, newest first, 25
  at a time, with the `view` ability.
- `{plural}_put_back(id, line, fields)` and
  `{plural}_put_back_batch(batch)` put a change back, a field changed
  since left as it is, with the `update` ability
  ([RFC 0091](proposals/0091-a-value-put-back.md)).
- The detail view has a *History* card under the fields:
  [`<History>`](ui/history.md) with the form's labels, read again when the
  record is written, and *Put back* on its changes.
- Over a backend, `{plural}_history` is `GET /api/{plural}/{id}/history`,
  and rata prints the Laravel side: `use ElyraHistory;` on the model,
  `ElyraBackend::history()` and `Route::elyraHistory()`
  ([a record's history](backend.md#a-records-history)).
- On a model you already have, add `history` to its `#[model(...)]`
  yourself; rata says so.

### A record's comments

`--comments` gives a record its comments ([RFC 0092](proposals/0092-comments-on-a-record.md)):

```sh
rata make:resource Invoice --generate number:string status:string --history --comments
```

- The model gets `comments` ([comments](models.md#comments)).
- `{plural}_comments(id, before)` (live), `{plural}_comment(id, body)`,
  `{plural}_comment_edit(id, comment, body)` and
  `{plural}_comment_delete(id, comment)`, with the `view` ability; an
  edit or a delete is its author's, or needs `comments.moderate`.
- The detail view has a *Comments* card: [`<Comments>`](ui/comments.md),
  read again when the comments' live query changes. With `--history`
  too, one *Activity* card has both, a tab each: *Comments* and *History*
  ([RFC 0093](proposals/0093-comments-everywhere.md)).
- Over a backend, the commands ask `Route::elyraComments()`, with
  `{plural}_comment_people(id, search)` for who may be mentioned; the
  card is the signed-in user's (`$auth.user?.id`) and listens to the
  record's channel. A post, an edit or a delete without the network
  waits in the outbox, and the card shows it (`queued`) until it's
  sent. rata prints the Laravel side.

### Watching a record

`--watch` (with `--backend`) lets a user watch a record
([RFC 0094](proposals/0094-watching-a-record.md)):

```sh
rata make:resource Invoice --backend /api/invoices --generate number:string --history --comments --watch
```

- `{plural}_watching(id)` and `{plural}_watch(id, on)`, with the `view`
  ability, answer `Watching { watching, count }`.
- The detail view's header has [`<Watch>`](ui/watch.md), beside
  `<Presence>`.
- rata prints the Laravel side: `use ElyraWatchers;`,
  `ElyraBackend::watchers()` and `Route::elyraWatchers()`. Locally there's
  no one else to tell, so `--watch` goes with `--backend`.

### A reminder on a record

`--remind` lets a user set reminders on a record
([RFC 0095](proposals/0095-a-reminder-on-a-record.md)):

```sh
rata make:resource Invoice --generate number:string --remind
rata make:reminders                                  # the user's #/reminders page
rata make:reminders --backend /api/elyra/reminders   # over Laravel
```

- The model gets `reminders` ([reminders](models.md#reminders)), and
  the commands `{plural}_reminders(id)` (live), `{plural}_remind(id, at,
  note)`, `{plural}_reminder_done(id, reminder)` and
  `{plural}_reminder_delete(id, reminder)`, with the `view` ability.
- The detail view's header has [`<Remind>`](ui/remind.md).
- `make:reminders` writes `reminders_index(done)`, `reminders_done(id)`,
  `reminders_snooze(id, at)` and `reminders_delete(id)`, and `#/reminders`
  with [`<Reminders>`](ui/remind.md), each linked to its record's page.
- Locally, add `.provider(elyra::RemindersProvider::new())` to the `App`
  so the OS tells them; over Laravel, rata prints the server's side.

### A person on a record

A `user` field over a backend is a person
([RFC 0096](proposals/0096-assigned-to.md)):

```sh
rata make:resource Case --backend /api/cases --generate title:string handler_id:user?
```

- `{plural}_people(search)` and `{plural}_person(id)` ask the package's
  `/elyra/people`.
- The form picks the person in a `Combobox`; the list shows them by name,
  picks them in place (RFC 0082) and filters by them (RFC 0083), with
  *Assigned to me*; the detail view shows [`<Person>`](ui/person.md).
- It's named `<name>_id`, and only over Laravel: locally there's no one
  else to assign. rata prints the server's side.

### A team on a record

A `team` field over a backend is a team the record is given to, until one
of it takes it ([RFC 0102](proposals/0102-teams.md)):

```sh
rata make:resource Case --backend /api/cases --generate title:string queue_id:team? handler_id:user?
```

- `{plural}_teams(search)` and `{plural}_team(id)` ask the package's
  `/elyra/teams`; with a person field too, `{plural}_take(id)` takes it.
- The form picks the team in a `Combobox`; the list shows it by name,
  picks it in place and filters by it; the detail view shows
  [`<Team>`](ui/team.md), and [`<TakeIt>`](ui/team.md) while nobody has
  it.
- It's named `<name>_id`, and only over Laravel. rata prints the server's
  side; `make:inbox` takes from the inbox's *For my teams*.

### A due date

A `due` field over a backend is a day the record's work is due by
([RFC 0106](proposals/0106-due-by.md)):

```sh
rata make:resource Case --backend /api/cases --generate title:string handler_id:user? due_on:due?
```

- It's a date, picked as one; the list and the detail view show
  [`<DueBadge>`](ui/due-badge.md) (*Due tomorrow*, *2 days overdue*).
- The list's *Due* filter (overdue, today, this week, no date) is the
  server's, by its clock and timezone; *Overdue* beside *Assigned to me*.
- Only over Laravel. rata prints `$dueField` and `ElyraBackend::due()`,
  which tells the person assigned the morning before and once when it's
  overdue; the inbox puts what's due first.
- Past the list's first five columns, it takes the last one.

### A stage

A `stage(...)` field over a backend is where the record's work is, by
the stages listed in order ([RFC 0107](proposals/0107-stages.md)):

```sh
rata make:resource Case --backend /api/cases --generate title:string 'stage:stage(new,open,waiting,solved)'
```

- It isn't typed in the form: a new record starts as the first stage,
  and the detail view moves it with [`<Stage>`](ui/stage.md) (*Mark as
  Solved*, *Move to…*), only where the server's rules let this user.
- The list shows [`<StageBadge>`](ui/stage.md) (past the first five
  columns, in the last one) and filters by it: a stage, open (`_open`) or closed (`_closed`).
  It isn't edited in the table or set for many at once.
- `{plural}_stage(id)` and `{plural}_move(id, to)`; a move dispatches
  `{Model}Updated`, so the open lists follow.
- Only over Laravel. rata prints the model's `stages()`, each to the next
  and the last closed, to edit: the ways, an `ability`, a stage that
  needs the record `approved`; and `Route::elyraStages()`.

### The board

`--board` (with `--backend` and a `stage(...)` field) puts the list by
its stages, as a board ([RFC 0108](proposals/0108-the-board.md)):

```sh
rata make:resource Case --backend /api/cases --board --generate title:string 'stage:stage(new,open,waiting,solved)'
```

- `/{plural}/board` is the list's other mode, *List* and *Board* beside
  its buttons: the same query, so the search and *Assigned to me* or
  *Overdue* narrow both. The saved views are picked in the list.
- [`<Board>`](ui/board.md): a column per stage, a card per record (its
  title, and its due badge with a `due` field), moved by dragging, the
  keyboard or its *Move to…*, by the server's rules.
- `/{plural}/board/times` ([RFC 0110](proposals/0110-time-in-stage.md)),
  *Times* beside *Board*: how long the records sit in each stage and the
  cycle time, [`<StageTimes>`](ui/stage-times.md), for 30 days, 90 days
  or this year, by the same query (`{plural}_stage_times`). With
  `ElyraBackend::stages()` on the server; each card then says how long
  it's been in its stage, and a stage's `'stale'` marks it.
- `{plural}_board(query, stage, page)`, live: a move anywhere re-reads it.
- rata prints `'board' => 'stage'` for the controller's `elyraList`.

### Approvals

`--approval` (with `--backend`) sends a record to someone to approve
([RFC 0097](proposals/0097-approvals.md)):

```sh
rata make:resource Invoice --backend /api/invoices --generate number:string total:float --history --approval
```

- `{plural}_approval(id)`, `{plural}_ask_approval(id, person, note)`,
  `{plural}_approve(id)`, `{plural}_decline(id, reason)` and
  `{plural}_withdraw_approval(id)`, with `{plural}_people(search)` for who
  may be asked.
- The detail view has an *Approval* card: [`<Approval>`](ui/approval.md),
  its buttons the server's; it asks one person or several in order
  (`{plural}_ask_approval(id, person, note, then)`,
  [RFC 0101](proposals/0101-approval-in-steps.md)).
- `{plural}_notices(actions)` puts *Approve* on its approval notices in
  the OS ([RFC 0103](proposals/0103-act-from-the-notification.md));
  rata prints the line for the `App`.
- The list has *Waiting for me* beside *Assigned to me*, an *Approval*
  column with each row's [`<ApprovalBadge>`](ui/approval.md#in-a-list),
  and its filter (*Waiting for me*, *Waiting*, *Approved*, *Declined*,
  *Not sent for approval*); the query sends `filters.approval`, and the
  `elyraList` rata prints allows it ([RFC 0098](proposals/0098-waiting-for-me.md)).
- The list's rows can be selected, and the selection approved or
  declined at once: [`<ApproveMany>`](ui/approval.md#many-at-once) over
  `{plural}_approve_many(ids)` and `{plural}_decline_many(ids, reason)`
  ([RFC 0100](proposals/0100-approve-from-where-you-are.md)).
- rata prints the Laravel side.

### The app's activity

`rata make:activity` gathers every resource that keeps its history, or
has comments, into one page ([RFC 0090](proposals/0090-the-apps-activity.md)):

```sh
rata make:activity                                   # the local resources
rata make:activity --backend /api/elyra/activity     # the ones over Laravel
```

- `src/resources/activity/mod.rs`: `activity_index(query)` (live),
  `activity_batch(batch)` and `activity_users()`. Locally they read
  `_elyra_history`, each model only for a user with its `{plural}.view`
  ([`may`](models.md#the-activity-across-records)); over Laravel they ask
  `Route::elyraActivity()`, which rata prints. With a model with
  comments, `activity_comments(query)` too, and the people include their
  authors ([RFC 0093](proposals/0093-comments-everywhere.md)).
- `#/activity`: [`<Activity>`](ui/activity.md) with each model's labels
  and its fields', a line linked to its record's page, the filters in the
  URL, in the navigation.
- A resource made with `--history` or `--comments` later isn't in it until
  `make:activity --force`; or add it to `MODELS` and the page's `models`.

### The inbox

`rata make:inbox` gathers the user's open work over the Laravel
resources into one page ([RFC 0099](proposals/0099-for-me.md)): what
waits for their approval (`--approval`), what's assigned to them (a
person field) and their reminders that are due (`--remind`).

```sh
rata make:inbox --backend /api/elyra/inbox
```

- `src/resources/inbox/mod.rs`: `inbox_index()`, `inbox_counts()`, and
  `inbox_done(id)` and `inbox_snooze(id, at)` for a reminder in it, at
  the package's `/elyra/reminders`.
- `#/inbox`: [`<Inbox>`](ui/inbox.md), each item linked to its record's
  page, read again when the count changes; *For me* in the navigation
  with the count, `inboxCount(() => api.inbox_counts())`. An item waiting
  for approval is approved or declined there, through its model's
  `{plural}_approve` and `{plural}_decline` (RFC 0100).
- rata prints `Route::elyraInbox([...])` with the resources. Locally
  there's no inbox: [`make:reminders`](#a-reminder-on-a-record) is the page for a local
  app's reminders.

### Away

`rata make:away` lets a user say they're away and who decides their
approvals meanwhile ([RFC 0105](proposals/0105-away.md)), over Laravel.

```sh
rata make:away --backend /api/elyra/away
```

- `src/resources/away/mod.rs`: `away()`, `set_away(stand_in, starts_at,
  ends_at, note)`, `back()`, and `away_people(search)` for the
  stand-in's picker, at the package's `/elyra/people`.
- `#/away`: [`<Away>`](ui/away.md), *Away* in the navigation; and
  `Banner.svelte`, `<Away banner>` for the app's layout, which rata
  says where to put.
- rata prints `ElyraBackend::away()`, `Route::elyraAway()` and
  `Route::elyraPeople()`. The stand-in sees what waits in the inbox
  (`make:inbox`), marked *for* whom.

## On a model you already have

```bash
rata make:resource Invoice          # finds `#[derive(Model)] struct Invoice` under src/
rata make:resource Invoice --view   # later: add the screens, keeping the commands
```

The model is read with `syn`, so the commands, rules and form match its
fields. It must derive `Default`, `Clone`, `Serialize`, `Deserialize` and
`specta::Type`, and have an `i64` key — rata says which are missing. Without a
migration of its own, the tests create the table from the struct; keep that in
step with your real migration.

## Changing a resource

The generated code is a starting point:

- **Validation** — edit `RULES` (or `rules(id)`) in `commands.rs`; any of the
  [44 rules](validation.md) work.
- **Searchable / sortable columns** — `SEARCHABLE` and `SORTABLE` at the top of
  `commands.rs`. Anything not in `SORTABLE` sorts by the key.
- **Who can do what** — the `can = "…"` on each command, and what the app
  grants.
- **The screens** — plain Svelte on `@elyra/ui`. To change a component for
  the whole app, copy it with [`rata make:ui`](ui.md#owning-a-component).

Regenerating with `--force` overwrites the resource's files, so do it before
you've changed them, or diff afterwards. Regenerate the way you made it: a
resource made with `--generate` takes the same field list again
(`--generate <fields> --force`). Without one, rata refuses rather than
rebuilding it from the struct and losing what the fields said. A regenerated
migration keeps its version, so a database that ran it doesn't see a new one.

## Related

- [Models](models.md) · [Migrations](migrations.md) · [Validation](validation.md)
- [Security](security.md) — abilities and the IPC surface
- [Frontend runtime](frontend-runtime.md#routing) — the router the views use
- [Testing](testing.md) — `TestApp`
- [A Laravel backend](backend.md#makeresource---backend) — `make:resource --backend`,
  and [`make:notifications`](backend.md#rata-makenotifications) for Laravel's notifications
