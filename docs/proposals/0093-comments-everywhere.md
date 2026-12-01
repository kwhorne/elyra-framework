# RFC 0093 — Comments everywhere: in the activity, offline, and one card

**Status:** implemented (2026-12-01) · **Target:** 0.68.0 · builds on [RFC 0007](0007-offline-and-sync.md), [RFC 0090](0090-the-apps-activity.md) and [RFC 0092](0092-comments-on-a-record.md) · see [Decisions](#decisions)

## Summary

RFC 0092 gave a record its comments. Its *As built* left three things
for a follow-up, and this RFC does them:

```svelte
<Activity
  of={(query) => api.activity_index(query)}
  comments={(query) => api.activity_comments(query)}
  {models}
/>

<Comments … queued={$outbox} />
```

- **A comment in the activity:** "Ada commented on invoice 2041", with
  the comment's first line, in the app's *Activity* page (RFC 0090),
  filtered by who and when as a history line is, and *Commented* in
  its *What*.
- **A comment offline:** over Laravel, a comment posted, edited or
  deleted without the network waits in the outbox (RFC 0007), shows as
  *Waiting to be sent* until it's sent, and is still there when the
  app is opened again.
- **One card:** `make:resource --history --comments` gives the detail
  view one *Activity* card, with *Comments* and *History* as its tabs,
  instead of two cards.

## Motivation

- **The activity is where a team looks.** RFC 0090's page answers
  "what happened this morning?". A comment asking Grace to check an
  address is part of that answer, and today it's only on the record.
- **Comments are written where the network isn't.** A note after a
  customer visit is written in the car or on site. Every other write of
  a generated resource already waits in the outbox; a comment is lost,
  or put back in the box with an error, which is worse for the one
  write that's most often typed by hand.
- **Two cards for one conversation.** With both `--history` and
  `--comments`, the detail view has a *History* card and a *Comments*
  card, one under the other, and the record's own fields are pushed
  up and away.

## Current state (0.68, with RFC 0092)

- `_elyra_comments` and Laravel's `elyra_comments` keep `model`,
  `record`, the author, `body`, `mentions`, `at` and `edited_at`; not
  the record's title, which `_elyra_history` keeps (RFC 0090's `title`).
- `elyra::db::comments::list(db, model, record, before, limit)` reads
  one record's comments; nothing reads them across records.
- `<Activity>` reads the history's lines through `of(query)`;
  `ActivityFilter` has `models`, `user`, `actions`, `since`, `until`.
- The generated `{p}_comment` posts without `.queue_offline()`; offline
  it fails, and `<Comments>` puts the text back in the box with the
  error. Its *Sending…* is the post's own promise, gone with the window.
- `$outbox` (RFC 0007) lists the writes waiting, each with its
  `method`, `path`, `body` and `status`, kept across restarts.
- `<History comments>` (RFC 0092) already shows comments among the
  lines, read-only.

Nothing has shipped yet: RFC 0089–0092 are on `main` for 0.67.0 and
0.68.0, so the comments table can still change without a migration of
its own.

## Design

### A comment's title

- **`title`** is kept with each comment, as RFC 0090 keeps it with each
  history line: the record's title when the comment was posted, from
  the model's `title = "…"` (RFC 0090's `HISTORY_TITLE`) or Laravel's
  `$historyTitle`/`commentTitle()`. A comment on a deleted record still
  reads "on invoice 2041".
- It's a column of RFC 0092's table, local and in the package's
  migration, which haven't shipped.

### Comments in the activity

- **`elyra::db::comments::activity(db, filter, before, limit)`:** the
  comments across records, newest first, with the same
  `ActivityFilter`: `models` (the ones with comments the user may
  view), `user` (the author), `since`, `until`. `actions` given without
  `commented` is no comments.
- **Over Laravel:** `Route::elyraActivity([...])` answers
  `GET /api/elyra/activity/comments` too, for the models named that use
  `ElyraComments`, each only for a user its `viewAny` policy lets list
  them, as the lines are.
- **`<Activity comments={(query) => …}>`** fetches the comments beside
  the lines and shows them in the same feed by time, as `<History
  comments>` does: "Ada commented on invoice 2041", the first line of the
  comment below it (mentions as `@Grace`), linked by `href`. *Earlier*
  fetches the next page of whichever feed has the newer oldest entry,
  so neither runs ahead of the other.
- **The filter's *What*** gets *Commented*; the *Who* filter's people
  (`users()`) include the authors.
- **`rata make:activity`** writes `activity_comments` (local, over
  `elyra::db::comments::activity`, or the route over Laravel) when a
  model has `comments`, and passes it to the page.

### A comment offline

- **The generated `{p}_comment`, `{p}_comment_edit` and
  `{p}_comment_delete` over Laravel** are `.queue_offline()`, as the
  resource's own writes are: without the network they answer `queued`
  and wait.
- **`<Comments queued={$outbox}>`** shows the writes waiting for this
  record's comments (the outbox's items whose `path` is the comments'
  own, given by `queued`'s filter in the generated view):
  - a post, below the list as *Waiting to be sent*, without *Edit* or
    *Delete* (it has no id yet);
  - an edit, the new text with *Waiting to be sent*;
  - a delete, the comment hidden.
- **A post answered `queued`** isn't put back in the box: it's saved,
  and `queued` shows it. When an item leaves `queued` without being
  refused, the newest page is read again, so the sent comment takes its
  place.
- **Refused once back online** (the record was deleted, the comment is
  someone else's): the item stays in the outbox, as every refused write
  does, and `<OutboxDrawer>` shows it to retry or discard.
- **Mentions offline:** the people list is read through the offline
  copy (RFC 0007's cache of each `GET`); what isn't there isn't offered,
  and `@` stays text.
- **Locally,** nothing changes: the database is on the machine.

### One *Activity* card

- **`make:resource --history --comments`** gives the detail view one
  card, *Activity*, with `<Tabs>`: *Comments* first, *History* second,
  each the component it is today (`<Comments>` with its box,
  `<History>` with *Put back*).
- With only one of them, the card is as today.
- **`<History comments>`** stays for an app that wants one read-only
  timeline; the generated view doesn't use it.

### Words

`activity.commented(name, one, title)`, `activity.commentedFilter`,
`comments.queued` ("Waiting to be sent"), and the card's
`activity` title, in `words.js` and `en`/`nb`.

## Implementation plan

1. `elyra-db`: `title` on `_elyra_comments`, `comments::activity`;
   tests over SQLite.
2. The Laravel package: `title` in the migration,
   `/api/elyra/activity/comments`; the test app and
   `framework/tests/laravel_activity.rs`.
3. `@elyra/ui`: `<Activity comments>`, `<Comments queued>`; words,
   docs, gallery.
4. `ratatosk`: `make:activity` with comments, `.queue_offline()` and
   `queued` in `--comments --backend`, the *Activity* card; tests and
   the smoke.
5. Docs: `ui/activity.md`, `ui/comments.md`, `resources.md`,
   `backend.md`, the skills, CHANGELOG; RFC 0092's *As built* points
   here.

## Open questions

1. **Edits and deletes offline too, or only a post?** *Recommendation:*
   all three. The outbox already keeps them in order and handles a
   refusal; a post only would make *Edit* fail offline on a comment
   that showed fine a moment ago.
2. **Tabs, or one timeline with the box under it?** *Recommendation:*
   tabs. Each component keeps what it does (the box, mentions, *Put
   back*), and the conversation isn't cut up by field changes. One
   timeline is `<History comments>`, there for the app that wants it.
3. **The activity's comments: their own route, or in the lines'
   answer?** *Recommendation:* their own (`/activity/comments`, and
   `activity_comments` locally). The lines are paged by their id and
   collapse batches; a comment's page is its own, and an app without
   comments doesn't pay for them.
4. **`title` now, or read from the record when shown?**
   *Recommendation:* kept, as the history's is. A deleted record has no
   title to read, and reading one per line is a query per comment.

## Decisions

Accepted 2026-12-01, with the open questions' recommendations:

1. **A post, an edit and a delete** all wait in the outbox offline.
2. **Tabs** in one *Activity* card; one timeline stays `<History
   comments>`.
3. **The activity's comments have their own route**
   (`/api/elyra/activity/comments`, `activity_comments` locally).
4. **`title` is kept** with each comment, as the history's is.

## As built

As designed, with these differences:

- **The API:** `comments::post(db, model, record, title, body)` takes
  the title, which `comments::title_of(&record)` reads as the history
  does (the model's `title = "…"`, else a `name`, `title` or `number`).
  Over Laravel, `commentTitle()` uses `$historyTitle`'s attribute first,
  then those, then the key (`#12`).
- **`comments::authors(db, models)`** gives *Who* the comments' authors:
  `/elyra/activity/users` and the generated local `activity_users`
  merge them with the lines' users, each once.
- **`rata make:activity`** takes a model with `comments` and no
  `history` too; `activity_comments` is `live` locally, as
  `activity_index` is.
- **The query's `actions`** may name `commented` for the lines too:
  Laravel's validation takes it, and no line matches it. `<Activity>`
  doesn't ask for the lines when *What* is *Commented*.
- **`<Comments queued>`** takes the outbox's writes for these comments;
  the generated view filters `$outbox` by the comments' path. A write
  the server refused shows its error where *Waiting to be sent* was.
- **The list view's own writes** are now only the resource's (its path,
  or one record's): a comment refused offline is fixed on the record,
  not offered as the record's edit.
- **The words** are `activity.commentedRecord(name, one)`,
  `activity.commented` and `comments.queued`; the card's title is the
  app's `activity` label.
- **Tested** against real SQLite (`framework/tests/comments.rs`: across
  records, by author and action, a page at a time, the authors), in the
  components' tests (the two feeds paged without either running ahead;
  a post, an edit and a delete waiting, then sent, then refused), by
  the smoke (the team's *Activity* card with tabs, the invoice's
  comments queued and shown, `make:activity`'s `activity_comments`), and
  against the test app the Laravel CI job builds:
  `framework/tests/laravel_activity.rs` has a test of its own for the
  comments in the activity.

## Not in this RFC

- Notifying a mention made offline before it's sent (it's sent, and
  notifies, when the comment is).
- Comments in RFC 0088's trash (a deleted comment is gone, RFC 0092).
- Searching comments' text in the activity.
