# RFC 0089 — A record's history: who changed what, and when

**Status:** implemented (2026-11-30) · **Target:** 0.67.0 · builds on [RFC 0005](0005-laravel-backend.md), [RFC 0078](0078-editing-in-the-table.md), [RFC 0084](0084-one-write-for-many-rows.md) and [RFC 0086](0086-many-rows-in-laravel.md) · see [Decisions](#decisions)

## Summary

0.65 and 0.66 made a list the place where records change: a cell edited,
a block pasted, a column set for 340 rows at once, rows deleted and
restored. The first question after a change like that is "who did this,
and what was it before?" Nothing in an Elyra app can answer it: a record
is its current values, and the change is gone.

This RFC keeps each record's history and shows it where the record is:

```rust
#[derive(Model, Serialize, Deserialize, specta::Type, Debug, Default, Clone)]
#[model(table = "invoices", timestamps, history)]
pub struct Invoice { /* … */ }
```

```svelte
<History of={(cursor) => api.invoices_history(id, cursor)} fields={labels} />
```

- **`#[model(history)]`:** each create, update, delete and restore through
  the model layer writes a line to `_elyra_history`: the record, who
  (the signed-in user, or "the app"), when, and each changed field's value
  before and after. A set of 340 rows is 340 lines with one `batch` id.
- **`{p}_history(id, cursor)`:** the lines for a record, newest first, a
  page at a time, with the user's name.
- **`<History>`** in `@elyra/ui`: a timeline ("Ada changed Status from
  Open to Paid · 2 hours ago"), a batch as one line ("… with 339 other
  invoices"), each field by its label, a related record by its name
  (RFC 0082's `ref`).
- **Over Laravel:** the package's `ElyraHistory` trait on a model keeps
  the same lines in `elyra_history`, from Eloquent's events, and
  `Route::elyraHistory()` answers `GET /api/{resource}/{id}/history`.
- **`make:resource --history`** writes it all: the model's attribute (or
  trait), the command, and a *History* card on the detail view.

## Motivation

- **Bulk changes need a trail.** RFC 0084 lets a user change thousands of
  rows; the team needs to see that it happened, by whom, and what each
  row was before, to put a mistake right after the undo is gone.
- **Every business app writes this.** An audit log is asked for by
  finance, by support ("what did the customer's address say last week?")
  and by the user who wonders who changed their record. Each app builds
  its own table, observer and view.
- **The pieces exist:** the model layer knows its writes (live queries
  hear them, RFC 0002), the user is known (`Auth`), Laravel's models have
  `getDirty()`/`getOriginal()`, and the detail view and its cards are
  generated.

## Current state (0.66)

- A model's `update(&db)` writes its columns; it doesn't know their
  values before. Queries' `update`, `delete`, `soft_delete` and `restore`
  write many rows at once.
- `{p}_update_many`, `{p}_destroy_many` and `{p}_restore_many` (RFCs
  0084, 0087, 0088) write through those queries.
- The detail view shows a record's fields, its parents by name, and the
  people who have it open (RFC 0015).
- Over Laravel, a write is Eloquent's; the package has no history.

## Design

### What a line is

```ts
{
  id: number, at: string,             // when
  user: { id, name } | null,          // null: the app itself (a job, a seeder)
  action: "created" | "updated" | "deleted" | "restored",
  changes: { [field]: [before, after] },   // updated: only what changed
  batch: string | null,               // one id for a set, a paste, a delete of many
  batchSize: number | null,
}
```

### Kept locally (`#[model(history)]`)

- **`_elyra_history`** (`model`, `key`, `user_id`, `user_name`, `at`,
  `action`, `changes` JSON, `batch`), made by the framework's own
  migration when a model with `history` is migrated.
- **An update** reads the row's stored values first, in the same
  transaction, and writes the fields that differ; an update that changes
  nothing writes no line.
- **A query's `update`/`delete`/`soft_delete`/`restore`** (the many-row
  writes) reads the rows it will change first, then writes a line for
  each, all with one `batch`.
- **Who:** the signed-in user of the command's `Ctx` (`Auth`), else
  `null`. The model layer gets it from the command (`ctx.history_user()`
  on the `Database` handle a command uses).
- **Not in a line:** a field the model marks `#[model(no_history)]` (a
  password hash, a token), and timestamps.
- **`Model::history(db, key, page)`**: the lines for one record.

### Kept over Laravel

- **`use ElyraHistory;`** on a model: `created`, `updated` (from
  `getDirty()` and `getOriginal()`), `deleted`, `restored` events write to
  `elyra_history` (the package's migration, `ElyraBackend::history()`).
  `$historyHidden` leaves fields out, as `$hidden` does.
- **A batch:** `elyraUpdateMany`, `elyraDestroyMany` and
  `elyraRestoreMany` (RFCs 0086–0088) wrap their writes in one batch id.
- **`Route::elyraHistory()`:** `GET /api/{resource}/{id}/history`, for the
  models the app names, each checked with the model's `view` policy.

### The command and the component

- **`{p}_history(id, cursor) -> Page<HistoryLine>`** with the view
  ability, newest first, 25 a page.
- **`<History of fields refs>`**: `of(cursor)` fetches a page; `fields`
  maps a key to its label (the list's columns serve); `refs` gives a
  related field's `ref` (RFC 0082) for its names. A line per change, the
  newest first, *Show more* for the next page. A batch says how many
  others it touched ("with 339 other invoices"). Long values are cut,
  with the whole in a tooltip.
- **Live:** the history re-reads when the record is written (its live
  query hears `_elyra_history`).

### `make:resource --history`

The model gets `history` (or, over a backend, the hint for `use
ElyraHistory;`), the commands `{p}_history`, and the detail view a
*History* card under the fields.

### Words

`history`, `created(user)`, `updated(user)`, `changedFrom(field, before,
after)`, `set(field, value)`, `emptied(field)`, `deleted(user)`,
`restored(user)`, `batch(n, name)`, `theApp`, `showMore`, `noHistory`,
in `words.js` and `en`/`nb`.

## Implementation plan

1. `elyra-db`: the history table's migration, the model's `history`
   attribute (`macros`), the reads before a write, the batch for a
   query's many-row writes, `no_history`, `Model::history`; the user from
   the command.
2. `@elyra/ui`: `<History>`, its words and docs page.
3. `ratatosk`: `--history` (the attribute, `{p}_history`, the card),
   over a backend the hint; tests and the smoke.
4. The Laravel package: `ElyraHistory`, the migration, `elyraHistory()`,
   the batch in the many-row macros; the test app and
   `framework/tests/laravel_history.rs`.
5. Docs: `models.md`, `ui/history.md`, `backend.md`, `resources.md`,
   the skills, CHANGELOG.

## Open questions

1. **Every field, or only the ones the model names?** *Recommendation:*
   every field but the ones marked `no_history` (and timestamps). An
   audit that's opt-in per field is one that misses the field that
   mattered.
2. **A set of 340 rows: 340 lines, or one?** *Recommendation:* a line per
   row, with one `batch`: each record's history is whole on its own, and
   the timeline shows the batch once with its size.
3. **How long is history kept?** *Recommendation:* forever by default,
   with `History::prune(older_than)` (and the package's `elyra:history:prune`)
   for an app that must not.
4. **Undo from the history (put a value back)?** *Recommendation:* not in
   this RFC. It's a write with its own ability and conflicts; the
   history shows what to put back, and the form does it.

## Decisions

Accepted 2026-11-30, with the open questions' recommendations:

1. **Every field but `no_history`'s** (and timestamps).
2. **A line per row**, a set's with one `batch`.
3. **Kept until pruned**, with `History::prune` and `elyra:history:prune`.
4. **No putting a value back** from the history in this RFC.

## As built

As designed, with these differences:

- **A line's shape** is the framework's: `at` in unix seconds and
  `batch_size` in snake_case, as `Page`'s `per_page` is, from both the
  Rust model layer and the Laravel package (`elyra::db::history::Line`).
- **`{p}_history(id, before)` answers `Vec<Line>`**, 25 newest first;
  `before` is a line's id, so a page never skips or repeats a line
  written meanwhile. A page as long as `pageSize` offers *Show more*.
- **The reads are `elyra::db::history`'s:** `lines(db, table, record,
  before, limit)`, `prune(db, seconds)` and `acting(actor, fut)` for a
  write of one's own, rather than methods on the model.
- **`_elyra_history` is made the first time a line is written**
  (`model`, `record`, `action`, `changes`, `user_id`, `user_name`,
  `batch`, `batch_size`, `at`, indexed by model and record), not by a
  migration of the app's.
- **The user** is set around each command's run from `Auth` (its id, and
  its name or else its email); a write outside a command is the app's.
- **A model with `history` needs a single key:** a composite key with it
  is a compile error.
- **Live:** `<History watch={record}>` reads the newest page again
  whenever the record it's given changes; the generated detail view
  passes the record from its live query, which a write here, on another
  machine or on the web (broadcast) already re-reads.
- **Over Laravel**, `$hidden`'s fields are left out too, not only
  `$historyHidden`'s; a restore's own `deleted_at` update is no line
  beside its `restored`; `elyraUpdateMany`'s `quietly` writes no lines
  (it skips Eloquent's events). `History::batch($size, fn)` is public
  for an app's own many-row writes. The history route answers a
  soft-deleted record's too, after its `view` policy, and a 404 for one
  that isn't there. The migration is loaded by `ElyraBackend::history()`
  and published with `--tag=elyra-history`.
- **The words** are `history`, `created(name)`, `updated(name)`,
  `deleted(name)`, `restored(name)`, `changedFrom(field, before,
  after)`, `set(field, value)`, `emptied(field)`, `batch(count)`,
  `theApp`, `showMore`, `noHistory`, `empty`, `yes`, `no` and `loading`.
- **Tested** against real SQLite (`framework/tests/history.rs`), in the
  component's tests, by `make:resource --history` in the smoke (a local
  resource and a Laravel one compiled, linted and tested), and against
  the test app the Laravel CI job builds: its customers `use
  ElyraHistory`, and `framework/tests/laravel_history.rs` is a step of
  its own.

## Not in this RFC

- Putting a value back from the history.
- History of a relation's pivot (`belongs_to_many` attach/detach).
- A history of all records (an audit page across resources).
- Raw SQL's writes (RFC 0043's capture says a table changed, not which
  fields).

## Alternatives considered

- **Each app's own `_audit` table and observer.** What apps do today:
  written per app, usually without the batch, the user or the before.
- **Database triggers.** They see raw SQL too, but not the signed-in user,
  and differ per database.
- **Event sourcing.** The record as its history: a different model of
  data than Elyra's, for what most apps want as a trail.
