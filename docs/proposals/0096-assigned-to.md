# RFC 0096 — Assigned to: a person on a record

**Status:** accepted (2026-12-01) · **Target:** 0.70.0 · builds on [RFC 0082](0082-a-related-record-in-a-cell.md), [RFC 0083](0083-a-filter-by-a-related-record.md), [RFC 0089](0089-a-records-history.md) and [RFC 0094](0094-watching-a-record.md) · see [Decisions](#decisions)

## Summary

RFC 0095 left out "remind Grace on Friday": that's an assignment, with
its own questions. Most team records have one: the case's handler, the
lead's owner, the invoice's accountant. Today an app writes it as a
`references:User` field (RFC 0082), and then finds that the users
aren't a resource it has, that nobody is told they've been given
something, that "mine" is a filter everyone builds, and that the
history says `assigned_to: 7 → 9`.

This RFC makes a person a field type:

```sh
rata make:resource Case --backend /api/cases --generate title:string handler:user? --watch
```

- **`handler:user`** is a user's id on the record, shown by their name
  and avatar, picked by searching the people who may see it, in the
  form, the table (RFC 0082's `ref`) and the filters (RFC 0083's).
- **Told:** the person a record is assigned to gets a notification
  ("Ada assigned you case 2041"), and watches it (RFC 0094), unless
  they assigned it to themselves.
- **"Mine":** the list gets *Assigned to me* beside its saved views
  (RFC 0070), the signed-in user's own as a filter.
- **Read in the history:** a change to a person field reads "Handler
  from Ada to Grace", not ids (RFC 0089 keeps the names beside them).

## Motivation

- **Every team app has an owner field,** and every one builds the same
  four things around it: a people picker, a notification, a "mine"
  view, a readable history line.
- **The users aren't the app's resource.** A `references:Team` field
  points at a resource with an index command to search; the users are
  the server's (`App\Models\User`), with their own visibility. A person
  field needs to search them as the comments' mentions do (RFC 0092's
  `people`), not as a resource.
- **Being given something is the notification that matters most.** A
  watcher (RFC 0094) hears about a change; the person assigned should
  hear it first, and by name.

## Current state (0.69, with RFC 0082–0095)

- `references:User` makes a `user_id` with `belongs_to(User)`; without a
  `users` resource, its `ref` has no `search` to call.
- RFC 0092 has `{p}_comment_people(id, search)`: the users who may see a
  record, by name, eight at most.
- RFC 0094's watchers are told of a change; the history line says the
  field's ids.
- A list's saved views (RFC 0070) are the user's to make; there's no
  "mine" without one.

## Design

### The field: `name:user` (and `name:user?`)

- **Over Laravel:** a nullable or required `{name}_id` column (`string`,
  as users' ids are kept elsewhere, RFC 0089), validated as `exists` on
  the users' table; the resource's JSON gains `{name}: { id, name } |
  null` beside the id, so a list shows the name without a second
  request.
- **`Route::elyraPeople()`** answers `GET /elyra/people?search=` (and
  `?ids[]=` to name a page's keys): the users the signed-in user may
  see, by name or email, 20 at most. The model's `view` policy can't
  be asked for a record not made yet, so this is the app's
  `elyra.people` gate (default: any signed-in user).
- **Locally:** refused. A local app has one user; a person field there
  is a `string`.

### Shown and picked

- **`<Person>`** in `@elyra/ui`: an avatar and a name, for a cell, a
  detail view, a chip.
- **The form:** a `Combobox` over `people(search)`, the person's avatar
  in each option; *Assign to me* beside it.
- **The table:** the column is a `ref` (RFC 0082) with `search` and
  `find` over the people, shown with `<Person>`, edited in place and
  filtered (RFC 0083) as any reference is.

### Told, and watching

- **`ElyraAssignments`** (`use ElyraAssignments;` with `protected
  $assignees = ['handler_id'];`): when one of those fields changes to
  someone other than the user making the change, that person gets
  `RecordAssigned` (database and broadcast): "Ada assigned you case
  2041", linked to it. With `ElyraWatchers` (RFC 0094), they watch it
  from then on; the one it was taken from keeps watching until they
  stop.
- **A change to many** (RFC 0086) is one notice: "Ada assigned you 12
  cases".

### Mine

- **The generated list** gets an *Assigned to me* toggle when the
  resource has a person field: the filter `{name}_id = me`, in the URL
  as the other filters (RFC 0069), and kept as RFC 0070's views keep
  theirs.

### Read in the history

- **RFC 0089's line keeps the names:** for a person field, a change
  `[7, 9]` is kept with `names: { "7": "Ada", "9": "Grace" }`, and
  `<History>` and `<Activity>` say "Handler from Ada to Grace".

### Words

`assignToMe`, `assignedToMe`, `nobody`, `person(name)`, and the
notification's `:name assigned you :one :title` and `:name assigned you
:count :many`.

## Implementation plan

1. The Laravel package: `Route::elyraPeople()`, `ElyraAssignments`,
   `RecordAssigned`, the names in the history's lines; the test app and
   `framework/tests/laravel_assignments.rs`.
2. `@elyra/ui`: `<Person>`; the form's and table's person column;
   *Assigned to me*; `<History>`'s names.
3. `ratatosk`: `name:user` in `--generate` (with `--backend`), the
   `{p}_people` command, the form, column, filter and toggle; tests and
   the smoke.
4. Docs: `backend.md`, `resources.md`, `ui/person.md`, the skills,
   CHANGELOG.

## Open questions

1. **One person, or many (`watchers`, `reviewers`)?** *Recommendation:*
   one per field in this RFC; a record can have several fields
   (`handler`, `reviewer`). Many on one field is a pivot (RFC 0046) with
   its own questions.
2. **Who may be assigned?** *Recommendation:* the people the `people`
   route answers (the app's `elyra.people` gate), not checked against
   the record's `view` policy at assignment; the notification is sent
   only if they may view it, as RFC 0094's are.
3. **Should the one it was taken from be told?** *Recommendation:* no
   separate notice; they watch it (RFC 0094) and hear the change there.
4. **Locally?** *Recommendation:* no. A local app has one user; RFC 0094
   draws the same line.
5. **The history's names: kept, or looked up when shown?**
   *Recommendation:* kept with the line, as RFC 0090 keeps a record's
   title: a person who leaves is still named in what they did.

## Decisions

Accepted 2026-12-01, with the open questions' recommendations:

1. **One person per field;** a record may have several person fields.
2. **Who may be assigned** is the `people` route's (the `elyra.people`
   gate); the notice goes only to someone who may view the record.
3. **The one it was taken from** isn't told apart; they watch it.
4. **Over Laravel only;** a local person field is refused.
5. **The names are kept** with the history's line.

## Not in this RFC

- Teams or groups as an assignee.
- Many people on one field.
- Workload views ("everything assigned to Grace") beyond the list's
  filter.
- Assignment rules (round robin, by region).

## Alternatives considered

- **`references:User` as it is.** Works only when the app makes the
  users a resource, and still lacks the notice, "mine" and the names.
- **A watcher with a role.** RFC 0094's watchers are many and equal; an
  assignee is one, shown on the record, filtered by, and owned.
