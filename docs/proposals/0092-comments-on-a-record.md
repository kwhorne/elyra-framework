# RFC 0092 — Comments on a record: the conversation beside the history

**Status:** implemented (2026-12-01) · **Target:** 0.67.0 · builds on [RFC 0008](0008-laravel-notifications.md), [RFC 0015](0015-presence.md), [RFC 0023](0023-window-channels.md) and [RFC 0089](0089-a-records-history.md) · see [Decisions](#decisions)

## Summary

RFC 0089 keeps what changed on a record, and RFC 0091 puts it back. What
the history can't hold is why: "credited after the call on Monday",
"@Grace, can you check the address before we send this?". Today that
conversation is in email or chat, away from the record, and gone for the
next person who opens it.

This RFC gives a record its comments, beside its history:

```svelte
<Comments
  of={(before) => api.invoices_comments(id, before)}
  onpost={(body) => api.invoices_comment(id, body)}
  people={(search) => api.people_index({ search })}
  channel={`invoices.${id}`}
/>
```

- **A comment** is a record's: its author, when, a body of plain text
  with `@mentions`, edited or deleted by its author.
- **A mention** notifies the person mentioned: over Laravel, a Laravel
  notification (RFC 0008), on the web and on every desktop they're on.
- **Live:** a comment posted on the web or another desktop shows at once
  in every window that has the record open (RFC 0023's channel per
  record, or the live query locally).
- **In the timeline:** `<History comments>` interleaves them with the
  changes, so the record reads as one story; the activity (RFC 0090)
  shows them too.
- **`make:resource --comments`** writes it all; over Laravel the package's
  `ElyraComments` trait and `Route::elyraComments()` answer it.

## Motivation

- **The why is lost.** The history says Ada credited 400 kr; only Ada
  knows it was for the late delivery, and she's on holiday.
- **Asking about a record happens elsewhere.** A link pasted in chat to
  an app the other person may not have open; the answer never comes back
  to the record.
- **Every team app builds this.** A `notes` table, a form, a list, a
  notification: RFC 0009's test app has `customers/{customer}/notes`
  already, written by hand.
- **The pieces exist:** notifications on the desktop (RFC 0008), a
  channel per record a window listens to (RFC 0023), presence on a
  record (RFC 0015), a timeline that words lines (RFC 0089).

## Current state (0.67)

- A record has a history (RFC 0089), shown by `<History>` on its detail
  view, and the app has an activity page (RFC 0090).
- Laravel's notifications reach the desktop (RFC 0008), listed, toasted
  and marked read.
- A window can listen to a record's private channel while it shows it
  (RFC 0023), and see who else has it open (RFC 0015).
- There's no comment, and no mention.

## Design

### A comment

```ts
{
  id: number,
  at: number,                         // unix seconds
  author: { id, name },
  body: string,                       // plain text; `@[Grace](9)` for a mention
  mentions: { id, name }[],
  edited_at: number | null,
}
```

- **Plain text with mentions.** No Markdown or HTML: what's written is
  what's shown, links made clickable. A mention is stored as
  `@[name](id)`, so it reads after a rename and is found by id.
- **Its author may edit or delete it**; a deleted comment is gone (its
  history line says it was). Others may not, unless the app's policy
  says so (`comments.moderate`).

### Kept locally (`#[model(comments)]`)

- **`_elyra_comments`** (`model`, `record`, `author_id`, `author_name`,
  `body`, `mentions`, `at`, `edited_at`), made the first time a comment
  is posted, as `_elyra_history` is.
- **`elyra::db::comments`:** `post`, `edit`, `delete`, `list(model,
  record, before, limit)`; the author is the command's user, as the
  history's is.
- **A mention locally** is kept and shown as one, but notifies no one:
  a local database is one machine's, and the person mentioned isn't on
  it. The app's own code can act on it (`CommentPosted` is dispatched,
  with its `mentions`).

### Kept over Laravel

- **`use ElyraComments;`** on a model; `elyra_comments`, the package's
  migration (`ElyraBackend::comments()`).
- **`Route::elyraComments(['invoices' => Invoice::class])`:**
  `GET /invoices/{id}/comments`, `POST` (to post), `PATCH
  /invoices/{id}/comments/{comment}` and `DELETE`, through the model's
  `view` policy to read and comment, the author (or `moderate`) to edit.
- **A mention** sends `CommentMentioned` (database and broadcast), with
  the record's title and a link the desktop opens (RFC 0008's `url`).
- **Live:** a posted, edited or deleted comment broadcasts
  `CommentPosted` / `CommentChanged` on `private-{resource}.{id}` (the
  record's channel), which `<Comments channel>` listens to.

### `<Comments>`

- **The list,** oldest first (a conversation reads down), the newest page
  first, *Earlier comments* above; each with its author, relative time,
  "edited", and its own *Edit* / *Delete* for the author.
- **The box** below: a `Textarea` that grows; `@` opens a list of people
  (`people(search)`), ↑/↓ and Enter pick one, and the mention is a token
  that's deleted whole. ⌘Enter posts.
- **Offline over Laravel,** a comment goes through the outbox (RFC 0007)
  and shows as *Sending…* until it's sent.
- **`<History comments={…}>`** interleaves comments with the history's
  lines by time; `<Activity>` shows "Ada commented on invoice 2041" with
  the comment's first line.

### `make:resource --comments`

The model gets `comments` (or the hint for `use ElyraComments;`), the
commands `{p}_comments`, `{p}_comment`, `{p}_comment_edit`,
`{p}_comment_delete`, and the detail view a *Comments* card; with
`--history` too, one *Activity* card with both.

### Words

`comments`, `earlier`, `write`, `post`, `edit`, `delete`, `edited`,
`deleteAsk`, `sending`, `noComments`, `mentioned(name, title)`,
`commented(name, one, title)`, in `words.js` and `en`/`nb`.

## Implementation plan

1. `elyra-db`: `_elyra_comments`, `#[model(comments)]`,
   `elyra::db::comments`; tests over SQLite.
2. `@elyra/ui`: `<Comments>` with mentions; `<History comments>`;
   `<Activity>`'s comment line; words, docs, gallery.
3. `ratatosk`: `--comments` (local and `--backend`), the card; tests and
   the smoke.
4. The Laravel package: `ElyraComments`, the migration,
   `elyraComments()`, `CommentMentioned`, the broadcasts; the test app
   and `framework/tests/laravel_comments.rs`.
5. Docs: `models.md`, `ui/comments.md`, `backend.md`, `resources.md`,
   the skills, CHANGELOG.

## Open questions

1. **Plain text, or Markdown?** *Recommendation:* plain text with
   mentions and clickable links. Markdown in a comment box is a second
   editor to learn and to sanitize; a business note rarely needs a
   heading.
2. **Who may edit or delete a comment?** *Recommendation:* its author,
   and a user with `comments.moderate`. A conversation others can
   rewrite isn't one to rely on.
3. **Comments in the history, or beside it?** *Recommendation:* kept
   apart (their own table, edited and deleted as comments are), shown
   together when the app asks (`<History comments>`). The history stays
   a record of writes, which a comment isn't.
4. **Locally, without a server?** *Recommendation:* yes, the same API
   over `_elyra_comments`, so a local app and a Laravel one are written
   alike; a mention notifies only over Laravel, where the other person
   is.
5. **Attachments on a comment?** *Recommendation:* not in this RFC.
   RFC 0009's files are a record's; a comment's would need their own
   storage and permissions.

## Decisions

Accepted 2026-11-30, with the open questions' recommendations:

1. **Plain text** with mentions and clickable links, no Markdown.
2. **Its author edits or deletes a comment**, and a user with
   `comments.moderate`.
3. **Kept apart from the history**, shown together when the app asks
   (`<History comments>`).
4. **Locally too**, the same API over `_elyra_comments`; a mention
   notifies only over Laravel.
5. **No attachments** in this RFC.

## As built

As designed, with these differences:

- **One broadcast, `ElyraComment`**, on `private-{resource}.{id}`, with
  `{ comment, deleted }` for a comment posted, edited or deleted, instead
  of `CommentPosted` and `CommentChanged`: `<Comments channel>` listens
  to one event. It's sent to the others (`toOthers`), and a broadcast
  that fails doesn't fail the comment.
- **Who may be mentioned** is a route of its own:
  `GET /{resource}/{id}/comments/people?search=`, the users whose name or
  email match and who may `view` the record, eight at most; the generated
  `{p}_comment_people` command calls it. A mention of someone who may not
  see the record is kept, but notifies no one; nor does one of the
  author, or one already notified before an edit.
- **Locally, a comment is told through the live query:** the generated
  commands are `live`, so every window with the record open reads them
  again. No `CommentPosted` is dispatched, and a local app has no people
  to mention unless it passes its own `people`.
- **`me={null}`** says the comments are the app's own (a local app
  without users): a comment without an author may be edited and deleted
  in the box, and is shown as *The app*'s.
- **A deleted comment is gone**, without a line in the history: the
  history keeps a record's writes, which a comment isn't (decision 3).
- **An empty comment** is refused with Laravel's `required` message over
  Laravel (its `TrimStrings` makes it null first), and "a comment can't be empty"
  locally; longer than 10,000 characters is refused both
  places.
- **Not yet:** a comment in `<Activity>` (RFC 0090), a comment through
  the outbox (RFC 0007) when offline, and one *Activity* card for
  `--history --comments` (the detail view gets a *History* card and a
  *Comments* card). These come in a follow-up,
  [RFC 0093](0093-comments-everywhere.md).
- **The words** are `comments`, `earlier`, `write`, `post`, `edit`,
  `save`, `cancel`, `delete`, `edited`, `deleteAsk`, `sending`,
  `noComments`, `theApp`, `loading` and `people`, and the history's
  `commented(name)`; the notification's `:name mentioned you on :title`
  is the package's, through `__()`.
- **Tested** against real SQLite (`framework/tests/comments.rs`: post,
  list a page at a time, edit and delete by the author or a moderator),
  in the component's tests (mentions typed, picked and removed whole;
  links; live), by `make:resource --comments` in the smoke (its commands
  built, linted, formatted and tested), and against the test app the
  Laravel CI job builds: `framework/tests/laravel_comments.rs` is a step
  of its own (a mention that notifies once, another's comment refused,
  an empty one refused).

## Not in this RFC

- Attachments and images in a comment.
- Reactions, threads (a reply to a comment), and read receipts.
- Comments on something that isn't a model's record.
- Email notifications of a mention (the app's Laravel notification can
  add `mail` to its `via`).

## Alternatives considered

- **A `notes` field on the record.** One text for everyone, overwritten
  in turn, without who or when.
- **Comments as history lines.** The history is what was written to the
  record; a comment can be edited and deleted, and mixing them makes
  both harder to read and to prune.
- **A chat integration (Slack, Teams).** Away from the record, and not
  every user of the app is in the same chat.
