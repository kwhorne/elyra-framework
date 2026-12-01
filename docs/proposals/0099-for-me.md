# RFC 0099 — For me: one inbox across the app

**Status:** implemented (2026-12-01) · **Target:** 0.69.0 · builds on [RFC 0095](0095-a-reminder-on-a-record.md), [RFC 0096](0096-assigned-to.md), [RFC 0097](0097-approvals.md) and [RFC 0098](0098-waiting-for-me.md) · see [Decisions](#decisions)

## Summary

A user's work is spread over the app: an invoice waiting for their
approval, three cases assigned to them, a reminder about a customer due
this morning. Each list can now answer its part (*Assigned to me*,
*Waiting for me*, the reminders page), but nobody opens six lists to find
out what to do today.

This RFC gives the app one page for it:

```svelte
<Inbox of={() => api.inbox_index()} />
<NavItem path="/inbox" count={inboxCount}>For me</NavItem>
```

- **Three sections:** *Waiting for my approval*, *Assigned to me*,
  *Reminders due*; each item the record's title, its kind ("Invoice"),
  since when, and a link to it.
- **Across every model the app names,** each through its `view` policy,
  newest first.
- **A count in the navigation,** read again when a notice that changes it
  arrives (asked to approve, assigned, a reminder due), not polled.

## Motivation

- **"What do I do now?"** is the question a business app's day starts
  with. The notifications answer "what happened", in order, and are read
  and gone; an inbox answers what's still open.
- **The parts are there:** approvals (RFC 0097) and the filter by them
  (RFC 0098), person fields (RFC 0096), the user's reminders (RFC 0095),
  the notices on the user's channel (RFC 0008). What's missing is one
  question across them, and one place to show it.
- **RFC 0096 and RFC 0098 left it out on purpose,** as "an inbox across
  models", which this is.

## Current state (0.68, with RFC 0098)

- A list has *Assigned to me* (a person field) and *Waiting for me* (its
  approvals): one model at a time.
- `<Reminders>` lists the user's reminders, due or not.
- `<NotificationBell>` counts unread notices, not open work.

## Design

### Over Laravel

- **`Route::elyraInbox(['invoices' => Invoice::class, 'cases' => CaseFile::class])`:**
  - `GET /elyra/inbox`: `{ waiting, assigned, reminders }`, each a list
    of `{ model, record, title, url, since }`, newest first, the first
    50 of each;
  - `GET /elyra/inbox/counts`: `{ waiting, assigned, reminders }`, for
    the navigation.
- **Waiting:** each model with `ElyraApprovals`, its records waiting for
  the user (RFC 0098's `waitingFor`), since they were asked.
- **Assigned:** each model with `ElyraAssignments`, its records with the
  user in one of `$assignees`, since they were changed; narrowed by the
  model's `scopeInbox` when it has one (an app's "not closed").
- **Reminders:** the user's reminders that are due and not done, on the
  models named, since they were due.
- **Each record through its `view` policy;** one the user may no longer
  see isn't listed, nor counted.

### `@elyra/ui`

- **`<Inbox of>`:** the three sections, each with its count, an empty
  one saying so (*Nothing waits for you*); an item is a link to the
  record (`url`), with its kind, title and *since*; a reminder's *Done*
  and *Snooze* as `<Reminders>` has them.
- **`inboxCount(read)`** in `@elyra/runtime`: a store of the sum, read
  once and again when a notice of the kinds above arrives on the user's
  channel; `<NavItem count>` takes it.

### rata

- **`rata make:inbox --backend /api/elyra/inbox`:** `inbox_index()` and
  `inbox_counts()`, the page at `/inbox`, the navigation item with its
  count, and the Laravel side printed (`Route::elyraInbox([...])` with
  the backend resources that have approvals, a person field or
  reminders).

### Words

`inbox`, `waiting`, `assigned`, `reminders`, `since`, `nothingWaiting`,
`nothingAssigned`, `nothingDue`, `done`, `snooze`.

## Implementation plan

1. Laravel: `Route::elyraInbox()`, its controller, `scopeInbox`; the
   test app's customers in it, and `framework/tests/laravel_inbox.rs`
   (each section, the policy, the counts, a reminder done).
2. `@elyra/runtime`: `inboxCount`. `@elyra/ui`: `<Inbox>`; words, docs,
   gallery.
3. `ratatosk`: `make:inbox`; tests and the smoke.
4. Docs: `backend.md`, `resources.md`, `ui/inbox.md`, the skills,
   CHANGELOG.

## Open questions

1. **Which sections?** *Recommendation:* the three above. Mentions in
   comments are notices (RFC 0092), read and done; watched records
   (RFC 0094) change too often to be work.
2. **Every record assigned, or only open ones?** *Recommendation:* every
   one, unless the model has `scopeInbox`. The framework doesn't know an
   app's "closed"; a scope is where it says it.
3. **A count in the navigation, and how fresh?** *Recommendation:* yes,
   from `counts`, read again on the notices that change it (approval
   asked, assigned, reminder due) and when the page acts; no polling.
   Work that ends elsewhere (someone else approved it) is seen at the
   next notice or the next visit.
4. **How many per section?** *Recommendation:* the first 50, newest
   first, with the count of all; the model's list, with *Assigned to me*
   or *Waiting for me*, for the rest.
5. **Locally?** *Recommendation:* no. Without a backend there are no
   approvals or person fields, and `<Reminders>` is already the page for
   a local app's reminders.

## Decisions

Accepted 2026-12-01, with the open questions' recommendations:

1. **Three sections:** waiting for my approval, assigned to me,
   reminders due.
2. **Every record assigned,** unless the model narrows it with
   `scopeInbox`.
3. **A count in the navigation,** read again on the notices that change
   it and when the page acts; no polling.
4. **The first 50 per section,** newest first, with the count of all.
5. **Over Laravel only.**

## As built

As designed, with these differences:

- **`GET /elyra/inbox` has the counts too** (`counts`), so the page
  needs one request; `/elyra/inbox/counts` is the navigation's.
- **An item** is `{ model, record, kind, title, url, since }`: `kind` is
  the model's word ("customer"), the title the one its notices use. A
  reminder's has `reminder` (`id`, `at`, `note`); it's done and snoozed
  at the package's `/elyra/reminders/{id}`, so rata writes
  `inbox_done(id)` and `inbox_snooze(id, at)`, named apart from
  `make:reminders`' commands, which an app may have too.
- ***Since*** is when it was asked for a waiting one, the record's
  `updated_at` for an assigned one (none without timestamps), when it was
  due for a reminder.
- **A reminder on a record that's gone,** or that the user may no longer
  see, isn't in the inbox; the reminders page still has it.
- **Counted as listed:** each record is loaded and asked its `view`
  policy, so a count is never of what the user can't open. An app with
  thousands assigned to one person narrows them with `scopeInbox`.
- **`inboxCount(read)`** reads again on a notice whose `action` is
  `approval` or `assigned`, or that has a `reminder`; a failed read keeps
  the last count. The generated page reads again when the count changes
  (`watch={$count}`), and calls its `refresh` after a reminder is done or
  snoozed (`onchange`).
- **The words** are the `inbox` group (`inbox`, `waiting`, `assigned`,
  `reminders`, `nothingWaiting`, `nothingAssigned`, `nothingDue`,
  `allClear`, `more`, `done`, `snooze`, `anHour`, `tomorrowMorning`,
  `nextMonday`, `loading`), in English and Norwegian.
- **Tested** against the test app the Laravel CI job builds (its
  customers in the inbox, `scopeInbox` leaving out a closed one, a
  hidden one no one may view): `framework/tests/laravel_inbox.rs` is a
  step of its own (waiting for the person asked and not the one who
  asked, assigned as narrowed and through the policy, a reminder due and
  not one later, the counts from either route, gone once approved and
  done); `inboxCount` in the runtime's tests; `<Inbox>` in the
  component's; and `make:inbox --backend` in the smoke.

## Not in this RFC

- Acting on an item from the inbox beyond a reminder (approving from
  it, reassigning).
- Teams' inboxes ("everything waiting for finance").
- Priorities and due dates on assignments.

## Alternatives considered

- **The notifications as the inbox:** they're events, not state; a
  record approved by someone else stays unread and wrong.
- **A saved view per list** (*Assigned to me* in each): six pages, and
  no count in one place.
