# RFC 0094 — Watching a record: told when it changes or is commented on

**Status:** implemented (2026-12-01) · **Target:** 0.67.0 · builds on [RFC 0008](0008-laravel-notifications.md), [RFC 0089](0089-a-records-history.md) and [RFC 0092](0092-comments-on-a-record.md) · see [Decisions](#decisions)

## Summary

RFC 0092 tells a person when they're mentioned. Most of what a team
needs to hear isn't a mention: the invoice I sent was paid, the customer
I look after changed address, someone answered in the comments of the
case I opened. Today the only way to know is to open the record again.

This RFC lets a user watch a record:

```svelte
<Watch of={() => api.invoices_watching(id)} onwatch={(on) => api.invoices_watch(id, on)} />
```

- **Watching** a record means being told, in Laravel's notifications
  (RFC 0008), on the web and every desktop, when someone else changes
  it, deletes or restores it, or comments on it.
- **Watched without asking:** whoever creates a record, comments on it
  or is mentioned in it watches it from then on, and may stop.
- **One notice per act:** a change to 340 rows at once (RFC 0084) is one
  notification per watcher, not 340; one's own changes tell no one
  but the others.
- **`<Watch>`** in `@elyra/ui`: a toggle in the record's header,
  *Watch* / *Watching*, with how many watch it.
- **Over Laravel:** `use ElyraWatchers;` on a model,
  `Route::elyraWatchers([...])`; `make:resource --backend --watch`
  writes the commands and the toggle.

## Motivation

- **A record has people who care about it.** The one who made it, the
  ones in its conversation, the account manager. Each now checks back,
  or asks in chat.
- **A mention is opt-in for the writer, not the reader.** A colleague
  who answers a question in the comments shouldn't have to `@` the asker
  for them to hear it.
- **The pieces exist:** every write of a model with history already
  passes through one place (RFC 0089's lines, with the user, the batch
  and the record's title), comments through another (RFC 0092), and
  notifications reach the web and every desktop (RFC 0008).

## Current state (0.68, with RFC 0089–0093)

- A history line is written for each write of a model with
  `ElyraHistory`, with its `action`, `changes`, user and `batch`.
- A comment notifies the people it mentions (`CommentMentioned`), and
  nobody else.
- `<NotificationBell>` lists Laravel's notifications and opens a
  notification's `url` in the app.
- Nothing records who cares about a record.

## Design

### Over Laravel (`use ElyraWatchers;`)

- **`elyra_watchers`** (`model`, `record`, `user_id`, `since`), the
  package's migration (`ElyraBackend::watchers()`), unique per record and
  user.
- **`Route::elyraWatchers(['invoices' => Invoice::class])`:**
  `GET /invoices/{id}/watchers` answers `{ watching: bool, count }` for
  the user; `PUT` watches, `DELETE` stops; through the model's `view`
  policy.
- **Who is told:** after a write's history line (RFC 0089) or a comment
  (RFC 0092), each watcher but the one who did it, who may still `view`
  the record, gets `RecordChanged`: "Ada changed invoice 2041" with the
  fields changed, "Ada commented on invoice 2041" with its first line,
  "Ada deleted invoice 2041". A mention already told is not told again.
- **A batch is one notice:** for a write of many rows (RFC 0086's
  macros, one batch), each watcher of any of its rows gets one: "Ada
  changed 12 invoices you watch", linked to the activity's batch
  (RFC 0090) when there is one.
- **Sent after the response,** queued when the app has a queue
  (`ShouldQueue`), so a write isn't slower for its watchers.
- **Watched without asking:** created (the `created` line's user),
  commented (the author), mentioned (each person mentioned who may see
  it). `config('elyra.watchers.auto')` turns each off.

### `<Watch>`

- **A toggle,** *Watch* / *Watching* (an eye), and the count beside it
  ("3 watching"); `of()` reads, `onwatch(on)` writes, `watch` reads
  again.
- **In the detail view's header,** beside `<Presence>`, by `make:resource
  --backend --watch`; the commands are `{p}_watching(id)` and
  `{p}_watch(id, on)`.

### Locally

Not in this RFC: a local database is one person's, and there's no one
else to tell. A local `--watch` is refused, as `--presence` is.

### Words

`watch`, `watching`, `watchers(count)`, and the notifications'
`:name changed :title`, `:name commented on :title`, `:name deleted
:title`, `:name restored :title`, `:name changed :count :many you
watch`, in `words.js`, `en`/`nb` and the package's translations.

## Implementation plan

1. The Laravel package: `ElyraWatchers`, the migration,
   `elyraWatchers()`, `RecordChanged`, the hooks in `History::record`,
   `History::batch` and `CommentsController`; the test app and
   `framework/tests/laravel_watchers.rs`.
2. `@elyra/ui`: `<Watch>`; words, docs, gallery.
3. `ratatosk`: `--watch` over a backend, the commands and the toggle;
   tests and the smoke.
4. Docs: `backend.md`, `ui/watch.md`, `resources.md`, the skills,
   CHANGELOG.

## Open questions

1. **Watched without asking, or only by the toggle?** *Recommendation:*
   without asking, for the one who made it, commented on it or was
   mentioned in it, each one config away. A watcher list nobody joins
   tells no one; GitHub and Linear do it this way.
2. **Every change, or only some fields?** *Recommendation:* every write
   in this RFC, with the fields changed in the notice. A model can say
   which fields matter later (`$watchedFields`), when apps ask.
3. **A notice per act, or a digest?** *Recommendation:* per act, and
   one per batch. A digest needs a schedule and a template; Laravel's
   notification preferences are where an app adds one.
4. **Locally too?** *Recommendation:* no. A local app has one user;
   RFC 0092's mention notifies no one locally for the same reason.
5. **Should a watcher see who else watches?** *Recommendation:* the
   count only. Who watches a record is a list nobody needs to read, and
   is easy to add (`GET .../watchers?list=1`) if it's asked for.

## Decisions

Accepted 2026-12-01, with the open questions' recommendations:

1. **Watched without asking** by the one who made it, commented on it
   or was mentioned in it, each one config away.
2. **Every write** is told, with the fields changed.
3. **A notice per act,** one per batch; no digest.
4. **Over Laravel only;** a local `--watch` is refused.
5. **The count** of watchers is shown, not who they are.

## As built

As designed, with these differences:

- **The notices come from the package's own hooks:** a change, delete or
  restore from `History::record` (so a model's changes are told when it
  uses `ElyraHistory` too), a comment from `CommentsController::store`
  (`ElyraComments`). An edited comment tells no one; a new one does.
- **Sent as the write happens,** not after the response: `RecordChanged`
  is `ShouldQueue`, so an app with a queue sends it there, and one
  without sends it at once. A notice that fails is reported and doesn't
  undo the write.
- **A notice's data** is `title`, `body`, `url`, `model` (the resource),
  `record`, `action` (`updated`, `deleted`, `restored`, `commented`), and
  `comment` or `count`. A change to many has `record: null` and links to
  the list (`/{resource}`), not the activity's batch, which a user may not
  have a page for.
- **The words in a notice** come from the model: `watchedName()` and
  `watchedNames()` ("invoice", "invoices", from the class) and
  `watchedTitle()` (the comments' title, else the history's), each one a
  model may override. The sentences go through `__()`: the package has
  no translations of its own, so the app's `lang/*.json` has them.
- **A link's resource** is the name `Route::elyraWatchers()` gives the
  model, else its table.
- **The generated commands** answer `Watching { watching, count }`, a
  struct in the resource's commands.
- **The UI's words** are `watch`, `watching`, `watchers(count)`,
  `watchHint` and `stopHint`.
- **Tested** in the component's tests (watch, stop, a failed write put
  back, read again on `watch`), by `make:resource --backend --watch` in
  the smoke (its commands built, linted, formatted and tested), and
  against the test app the Laravel CI job builds:
  `framework/tests/laravel_watchers.rs` is a step of its own (its maker
  watches it, another user asks to; told of a change and a comment, not
  of their own, not twice for a mention, once for a change to many, and
  no more after stopping).

## Not in this RFC

- Watching a whole model ("every new invoice") or a saved view
  (RFC 0070).
- Email or push notifications beyond Laravel's channels (the
  notification's `via` is the app's to extend).
- Per-user notification preferences and quiet hours.
- Watching locally.

## Alternatives considered

- **Mentions only (today).** Puts the burden on the writer, and nothing
  tells anyone about a change that isn't a comment.
- **Broadcast every change to every user who may view it.** That's the
  live update (RFC 0006) a window already gets; a notification is for
  the people who asked, or are part of the record.
