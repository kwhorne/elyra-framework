# RFC 0091 — A value put back: undoing a change from the history

**Status:** implemented (2026-11-30) · **Target:** 0.67.0 · builds on [RFC 0084](0084-one-write-for-many-rows.md), [RFC 0086](0086-many-rows-in-laravel.md) and [RFC 0089](0089-a-records-history.md) · see [Decisions](#decisions)

## Summary

RFC 0089 shows what a field was before a change: "Ada changed Status
from Open to Paid". The next thing the user does is put it back, and
today that means opening the form and typing *Open* again, or, for a set
of 340 rows, finding the 340 rows and remembering what each one was.
⌘Z helps only in the window that made the change, and only until it
closes.

This RFC puts a value back from the history:

```svelte
<History of={…} onputback={(line, fields) => api.invoices_put_back(id, line.id, fields)} />
```

- **On a line's change**, *Put back* writes the value from before; on a
  line of several changes, *Put back all*.
- **On a batch**, *Put back on all 340* puts each row back to its own
  value from before, in one call, and says which rows couldn't be.
- **Only what hasn't changed since:** a field someone changed after the
  line is left as it is, and the user is told by whom.
- **It's a change like any other:** a line in the history ("Ada put
  Status back to Open"), by the user, with the `update` ability.
- **`make:resource --history`** writes `{p}_put_back` and
  `{p}_put_back_batch`; over Laravel, `Route::elyraHistory()` answers
  them.

## Motivation

- **A mistake is found later.** A set of the wrong column on 340 rows
  is noticed the next day, from another machine; the history knows each
  row's value, and nothing uses it.
- **Typing a value back is a second chance to get it wrong.** A date, an
  amount, a related record picked by search: the history has the exact
  value.
- **A batch can't be put back by hand.** Its rows had different values
  before; *Set* gives them all one.

## Current state (0.67, with RFC 0089)

- A history line has each changed field's `[before, after]`, the record,
  the user and a `batch`.
- `{p}_update` writes a record's input through its validation and the
  `update` ability; `{p}_update_many` writes one patch to many rows.
- `<History>` shows lines; it has no actions.
- The table's ⌘Z (RFC 0079) undoes the window's own edits, while it's
  open.

## Design

### Putting a line back

`{p}_put_back(id, line, fields) -> PutBack`:

- **Reads the line** (it must be the record's, and an `updated` line);
  `fields` is the fields to put back, all of the line's if empty.
- **For each field, only if it's still the line's `after`:** a field
  changed since is in `skipped` with the line that changed it (who,
  when), and isn't written.
- **Writes the rest in one update**, through the model layer (so it's a
  history line of its own) with the `update` ability. Not through
  `{p}_update`'s input validation: the value was the record's, and a
  rule that has changed since shouldn't keep it from coming back. A
  database constraint (a unique value taken meanwhile) is the answer's
  error, as a write's is.
- **The answer:** `{ put_back: ["status"], skipped: { due: { by, at } } }`.
- **The new line** says what it put back: `put_back: <line id>`, shown
  as "Ada put Status back to Open".

### Putting a batch back

`{p}_put_back_batch(batch) -> PutBackMany`:

- **Each row of the batch** is put back to its own line's `before`, with
  the same rule: a field changed since is skipped, a row whose fields
  are all skipped is in `failed` with why.
- **The `update` ability per row** (over Laravel, each row's policy, as
  `elyraUpdateMany`); the rows that pass in one transaction, as one new
  batch.
- **The answer:** `{ put_back: 338, failed: { "812": "Grace changed it
  since." } }`, as RFC 0086's.

### Over Laravel

`Route::elyraHistory([...])` answers two more routes for its models:

- `POST /{resource}/{id}/history/{line}/put-back` with `{ fields }`.
- `POST /{resource}/history/batches/{batch}/put-back`.

Both through the model's `update` policy, each row's for a batch, with
`forceFill(...)->save()` so the model's events (and its history) run.
`Route::elyraHistory($models, putBack: false)` leaves them out.

### `<History onputback onputbackbatch>`

- **An `updated` line** gets *Put back* on each change (on hover and
  focus, and in the line's menu), and *Put back all* for a line of
  several. A `created`, `deleted` or `restored` line has none: a delete
  is the trash's (RFC 0088).
- **Asked first:** "Put Status back to Open?" with the value; a batch's
  "Put Status back on 340 invoices? Each goes back to what it was before
  this change."
- **What was skipped** shows after: "Due wasn't put back: Grace changed
  it since, 2 hours ago." A batch's failures as RFC 0087's.
- **The history reads again** after (its `watch`, or itself).
- Without `onputback`, no action shows: a history stays read-only unless
  the app gives it.

### Words

`putBack`, `putBackAll`, `putBackAsk(field, value)`,
`putBackBatchAsk(field, count, many)`, `putBackDone`, `putBackLine(user,
field, value)`, `skippedSince(field, user, when)`, `notPutBack(count)`,
in `words.js` and `en`/`nb`.

## Implementation plan

1. `elyra-db`: `history::line(db, id)`, the `put_back` column on a
   line, `history::put_back(db, …)` and its batch form over the model
   layer; tests over SQLite.
2. `@elyra/ui`: `<History>`'s actions, the questions and what was
   skipped; words, docs, gallery.
3. `ratatosk`: `{p}_put_back` and `{p}_put_back_batch` with
   `--history`, local and `--backend`; the card's `onputback`; tests and
   the smoke.
4. The Laravel package: the two routes in `elyraHistory()`, the
   `put_back` column (a migration for apps on 0089's table); the test
   app and `framework/tests/laravel_put_back.rs`.
5. Docs: `models.md`, `ui/history.md`, `backend.md`, `resources.md`,
   the skills, CHANGELOG.

## Open questions

1. **A field changed since: skip it, or put it back anyway?**
   *Recommendation:* skip it and say who changed it. Putting it back
   would undo someone else's later change without either of them
   seeing it; the user can still change it in the form.
2. **Through the update's validation?** *Recommendation:* no, through
   the `update` ability and the database's constraints. The value was
   the record's; a rule added since (a new format, a required field)
   would otherwise keep a mistake in place.
3. **A batch put back as one call?** *Recommendation:* yes, the server
   reads each row's line, as RFC 0084's set is one call; with per-row
   failures in the answer.
4. **Put back a `created` line (delete the record) or a `deleted` one
   (restore it)?** *Recommendation:* no. The delete has its own
   question and the trash restores; the history links there instead.

## Decisions

Accepted 2026-11-30, with the open questions' recommendations:

1. **A field changed since is skipped**, and the user told who changed
   it.
2. **Not through the update's validation:** the `update` ability and
   the database's constraints.
3. **A batch is put back in one call**, with per-row failures.
4. **No putting back a `created` or `deleted` line:** the delete and the
   trash are for those.

## As built

As designed, with these differences:

- **The model layer's API is the query's:** `Model::query().put_back(&db,
  key, line, fields)` answers `PutBack { put_back, skipped: { field:
  Since { by, at } } }`, and `put_back_batch(&db, batch)` answers
  `PutBackMany { put_back, failed: { key: message } }` (for a model with
  an integer key). The query's constraints and scopes apply.
- **`put_back` is a column of RFC 0089's table**, local and Laravel's
  migration, as RFC 0090's `title` is: all three ship in 0.67.0.
- **Locally, a batch is put back a row at a time**, each one update under
  one new batch (`history::batched`), with the command's `update`
  ability; over Laravel, in one transaction with each row's `update`
  policy, as RFC 0086's set.
- **A batch's `failed` messages** are "Grace changed it since.", "It was
  changed since.", "Not found." and "Nothing to put back."; over Laravel
  through `__()`.
- **The generated commands tell each put back as an update**
  (`{Ty}Updated`), as `{plural}_update` does, so the app's listeners and
  the live queries hear it.
- **A batch's line in `<History>` has only *Put back on all N***, when
  `onputbackbatch` is given: one row of a batch is put back from that
  record's own line, which `onputback` handles.
- **The words** are `putBackLine(name)`, `putBack`, `putBackAll`,
  `putBackOnAll(count)`, `putBackField(field, value)`,
  `putBackAsk(field, value)`, `putBackAllAsk(count)`,
  `putBackBatchAsk(count)`, `putBackDone`, `putBackRows(count)`,
  `notPutBack(count)`, `skippedSince(field, name, when)` and `cancel`.
- **Tested** against real SQLite (`framework/tests/history.rs`: a line,
  a field changed since, a wrong line, a batch under one new batch), in
  the component's tests, by `make:resource --history` in the smoke (its
  commands built, linted, formatted and tested), and against the test
  app the Laravel CI job builds: `framework/tests/laravel_put_back.rs`
  is a step of its own, a user without `update` refused row by row.

## Not in this RFC

- Putting a whole record back to how it was at a time (every line
  since).
- Putting back from the activity page (RFC 0090): it can use the same
  commands once both are in.
- Putting back a relation's pivot (RFC 0089 doesn't keep it).

## Alternatives considered

- **The table's ⌘Z kept across sessions.** An undo stack is the
  window's, in its order; a change made elsewhere, or under it, isn't
  in it.
- **Prefilling the form with the old values.** It's the typing without
  the typos, but not for a batch, and it runs validation the old value
  may no longer pass.
- **Put back regardless of later changes, with a warning.** A later
  change by someone else is lost unless they look.
