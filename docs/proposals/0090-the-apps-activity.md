# RFC 0090 — The app's activity: every record's history in one place

**Status:** implemented (2026-11-30) · **Target:** 0.67.0 · builds on [RFC 0010](0010-laravel-abilities.md), [RFC 0073](0073-every-row-out.md) and [RFC 0089](0089-a-records-history.md) · see [Decisions](#decisions)

## Summary

RFC 0089 keeps each record's history and shows it on the record. The
next question is asked from the other end: "what happened in the app
this morning?", "what did Ada change last week?", "who deleted those
invoices?". The lines are already in one table; nothing reads them
across records.

This RFC gives the app an *Activity* page over every model with history:

```rust
// The lines of every model with history the user may view, newest first.
#[command(live)]
pub async fn activity_index(ctx: Ctx, query: ActivityQuery) -> Result<Vec<ActivityLine>>
```

```svelte
<Activity of={(query) => api.activity_index(query)} models={models} href={(m, id) => `#/${m}/${id}`} />
```

- **A line names its record:** `#[model(history, title = "number")]`
  keeps the record's title with each line, so "Ada changed invoice
  2041" reads even after the invoice is deleted.
- **`elyra::db::history::activity(db, filter, before, limit)`:** the
  lines across records, filtered by model, user, action and time.
- **`<Activity>`** in `@elyra/ui`: a feed by day ("Today", "Yesterday",
  "Monday 23 November"), each line linked to its record, a batch as
  one line ("Ada set Status to Paid on 340 invoices") that opens to
  its records, and filters for who, what and when.
- **Over Laravel:** `Route::elyraActivity([...])` answers `GET
  /api/elyra/activity` for the models named, each one only for a user
  its `viewAny` policy lets list them.
- **`rata make:activity`** writes the command, its query and an
  `#/activity` page over the app's models with history.

## Motivation

- **An audit is asked for across records.** Finance asks what changed
  in a period, support what a user did, an admin who deleted rows. A
  record's history answers only for a record you already have.
- **Bulk changes are found from the change, not the row.** A set of 340
  rows (RFC 0084) is one act; on an *Activity* page it's one line, and
  from there each row.
- **A deleted record has no detail view.** Its history is kept, but
  nothing leads to it; the activity does, by its title.
- **The pieces exist:** one table of lines with model, record, user,
  batch and time (RFC 0089), live queries that re-run when it's written,
  abilities per model (RFC 0010), and a `<History>` that already words a
  line.

## Current state (0.67, with RFC 0089)

- `_elyra_history` (and Laravel's `elyra_history`) has a line per write
  of a model with `history`: `model` (its table), `record`, `action`,
  `changes`, the user's id and name, `batch`, `batch_size`, `at`.
- `history::lines(db, table, record, before, limit)` reads one record's;
  `Line` doesn't say which record it's of.
- A line knows a record by its key only: after a delete, "invoice 812"
  is all that's left.
- `<History>` words a line ("Ada changed it", "Status from Open to
  Paid") for one record.

## Design

### A line names its record

- **`#[model(history, title = "number")]`** (default: a `name`, `title`
  or `number` field if the model has one, else none): each line keeps
  the record's title as it was then, in a new `title` column.
- **Over Laravel:** `$historyTitle = 'number'` on the model, with the
  same default.
- **`Line` gains `model`, `record` and `title`** (`title` null when the
  model has none); `<History>` ignores them.

### Reading across records

```rust
pub struct ActivityFilter {
    pub models: Vec<String>,          // the tables to read; empty is none
    pub user: Option<String>,         // a user's id
    pub actions: Vec<String>,         // created, updated, deleted, restored
    pub since: Option<i64>,           // unix seconds, inclusive
    pub until: Option<i64>,           // exclusive
}

history::activity(&db, &filter, before, limit) -> Result<Vec<Line>>
```

- **Newest first, a page at a time**, `before` a line's id as in RFC
  0089; an index on `at` serves it.
- **A batch is one line** in the answer: the newest of its lines, with
  `batch_size` and its changes (the same for every row of a set); its
  rows are `history::batch(&db, id)`. A batch's lines are never split
  across pages.
- **`models` is the caller's to give:** the command passes the models
  the user may view, so a model the user can't see never answers.

### The command

`rata make:activity` writes `activity_index(ctx, query) ->
Vec<ActivityLine>` and `activity_batch(ctx, batch) -> Vec<ActivityLine>`
in `src/resources/activity/`:

- **The models it reads** are those with `history`, each only if the
  user has its `{p}.view` ability (with abilities on); a model asked for
  that the user may not view is left out, not an error.
- **The users to filter by** are the lines' own (`activity_users`: the
  ids and names that wrote lines the user may see), so the filter needs
  no user list of its own.
- **Live:** the command is `#[command(live)]` and re-runs when
  `_elyra_history` is written; the page shows a new line as it happens.

### Over Laravel

```php
Route::elyraActivity([
    'invoices' => Invoice::class,
    'customers' => Customer::class,
]);
```

- `GET /elyra/activity?models[]=invoices&user=7&actions[]=deleted&since=…&until=…&before=…`
  answers the lines, `GET /elyra/activity/batches/{batch}` a batch's,
  `GET /elyra/activity/users` the users.
- Each model only for a user its policy's `viewAny` lets list it; the
  others are left out.
- `make:activity --backend /api/elyra/activity` writes the commands over
  it, as `make:resource --backend` does.

### `<Activity>`

```svelte
<Activity
  of={(query) => api.activity_index(query)}
  batch={(id) => api.activity_batch(id)}
  users={() => api.activity_users()}
  models={{ invoices: { label: "Invoices", one: "invoice", fields: invoiceLabels } }}
  href={(model, id) => `#/${model}/${id}`}
/>
```

- **A feed by day**, each line "Ada changed invoice 2041: Status from
  Open to Paid · 10:42", worded as `<History>` words it, the record a
  link (`href`), a deleted record's title without one.
- **A batch** is "Ada set Status to Paid on 340 invoices"; opening it
  lists its records, each a link, fetched with `batch(id)`.
- **Filters** above the feed: who (from `users()`), which models, what
  (created, changed, deleted, restored) and when (today, the last 7
  days, a range by `DatePicker`); kept in the URL's query like a list's.
- **Show more** for the next page; a new line from the live query shows
  at the top.
- **Keys:** the feed is a list; ↑/↓ move, Enter opens the record.

### Words

`activity`, `today`, `yesterday`, `changedRecord(user, one, title)`,
`createdRecord`, `deletedRecord`, `restoredRecord`, `batchSet(user,
field, value, count, many)`, `batchDeleted`, `batchRestored`, `who`,
`what`, `when`, `everyone`, `lastWeek`, `noActivity`, in `words.js` and
`en`/`nb`.

## Implementation plan

1. `elyra-db`: the `title` column and attribute, `model`/`record`/`title`
   on `Line`, `history::activity`, `history::batch`, `history::users`;
   the `at` index; tests over SQLite.
2. `@elyra/ui`: `<Activity>`, its words, docs page and gallery example.
3. `ratatosk`: `make:activity` (local and `--backend`), its page and
   route; tests and the smoke.
4. The Laravel package: `$historyTitle`, the `title` column (a migration
   of its own for apps on 0089's table), `Route::elyraActivity()`; the
   test app and `framework/tests/laravel_activity.rs`.
5. Docs: `models.md`, `ui/activity.md`, `backend.md`, `resources.md`,
   the skills, CHANGELOG.

## Open questions

1. **A batch as one line, or its rows?** *Recommendation:* one line
   that opens to its rows. A set of 340 rows is one act; 340 lines would
   push the rest of the day off the page.
2. **Who may see the activity?** *Recommendation:* per model, by the
   ability to view it (`{p}.view` locally, `viewAny` over Laravel), not
   a separate "audit" ability. A user sees the activity of what they may
   already see; an app that wants an admin-only page gates the page.
3. **The record's title: kept with the line, or looked up when read?**
   *Recommendation:* kept with the line. It reads after a delete, it
   says what the record was called then, and a page of lines needs no
   lookups.
4. **CSV out of the activity?** *Recommendation:* not in this RFC. The
   feed isn't a table; an export of a period's lines is RFC 0073's
   fetching through a `Table` over `activity_index`, which an app can
   build today.

## Decisions

Accepted 2026-11-30, with the open questions' recommendations:

1. **A batch is one line** that opens to its rows.
2. **Per model, by the ability to view it** (`{p}.view` locally,
   `viewAny` over Laravel); no separate audit ability.
3. **The record's title is kept with the line.**
4. **No CSV out of the activity** in this RFC.

## As built

As designed, with these differences:

- **The `title` column is part of RFC 0089's table**, local and
  Laravel's migration, rather than a migration of its own: both RFCs
  ship in 0.67.0, so no app has the table without it.
- **`history::batch(db, id, after, limit)`** reads a batch a page at a
  time (the command asks for 1000); `history::users(db, models)` gives
  each user once, by their newest name.
- **A line's `model`** is the table locally and, over Laravel, the
  resource's name as `Route::elyraActivity()` names it, so a page links
  it the same way in both.
- **`elyra::security::may(ctx, ability)`** is new: an ability checked as
  a command that takes it would be (the app's grant, the inspector's
  mask, a Laravel user's list), for the local commands' models.
- ***When* offers today, the last 7 days and the last 30 days.** The
  query has `since` and `until` for a range; the component doesn't pick
  one by date yet.
- **The filters are in the page's URL through `bind:filter`:** the
  component keeps them, the generated page puts them in `$route.query`.
- **Live:** `activity_index` and `activity_users` are live locally; the
  generated page passes the users' store as `watch`, so a new line reads
  the feed again. Over Laravel the page reads on open and *Show more*.
- **`make:activity`** finds the resources whose model has `history`
  under `src/resources/`: the local ones, or with `--backend` the ones
  over Laravel. A model's ability is its view command's (`can =
  "{plural}.view"`); one generated without abilities shows to every
  user. A line links to its record when the resource has a detail page.
- **Over Laravel, one row is no batch**, as in the model layer (a
  "many" write of one row from RFC 0086–0088's macros was a batch of 1).
- **Keys:** ↑/↓ move between the feed's links and buttons; Enter follows
  a link as a link does.
- **The words** are `activity`, `today`, `yesterday`, `createdRecord`,
  `changedRecord`, `deletedRecord`, `restoredRecord` (each `(name,
  one)`), `changedMany`, `deletedMany`, `restoredMany` (each `(name,
  count, many)`), `showRows(count)`, `hideRows`, `who`, `which`, `what`,
  `when`, `everyone`, `everything`, `allChanges`, `created`, `updated`,
  `deleted`, `restored`, `anyTime`, `lastWeek`, `lastMonth`,
  `noActivity`, `showMore` and `loading`.
- **Tested** against real SQLite (`framework/tests/history.rs`: titles,
  the activity's filters, a batch as one line, its rows, the users), in
  the component's tests, by `make:activity` in the smoke (its commands
  linted and formatted, its page built), and against the test app the
  Laravel CI job builds: `Route::elyraActivity()` and a `viewAny`, and
  `framework/tests/laravel_activity.rs` is a step of its own.

## Not in this RFC

- Putting a value back from a line (RFC 0089's own "not").
- Activity that isn't a model's write: sign-ins, exports, a command run.
- Notifications when something changes (RFC 0008 is the way, from the
  app's own code).
- Lines of models without `history`.

## Alternatives considered

- **Every model's history page side by side.** The question is asked
  across them; a page per model repeats the filters and splits a day.
- **A separate audit log beside the history.** Two tables of the same
  writes, kept in step; the history already has what an audit needs
  but the title.
- **Looking titles up at read time.** A page of 25 lines across 6 models
  is 6 queries, and a deleted record has no title to find.
