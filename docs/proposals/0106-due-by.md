# RFC 0106 — Due by: a date on a record's work, and told before it's late

**Status:** implemented (2026-12-02) · **Target:** 0.71.0 · builds on [RFC 0095](0095-a-reminder-on-a-record.md), [RFC 0096](0096-assigned-to.md), [RFC 0099](0099-for-me.md) and [RFC 0102](0102-teams.md) · see [Decisions](#decisions)

## Summary

Grace has twelve cases assigned. Two must be answered by tomorrow under
the customer's agreement, one was due on Monday. The inbox (RFC 0099)
lists all twelve newest first, the same, and nothing tells Grace before
one is late. RFC 0099 left it out: "priorities and due dates on
assignments".

This RFC gives a record's work a date it's due by:

- **A due field** (`due_on:due` in `make:resource --generate`): a date,
  or a date and time, the model names as its due field.
- **Seen where the work is:** a badge (*Due tomorrow*, *2 days overdue*)
  in the list, on the record and on each item in the inbox; the inbox
  puts what's overdue first, then what's due soonest.
- **Filtered:** the list's *Due* filter: overdue, today, this week, no
  date; and *Overdue* beside *Assigned to me*.
- **Told before it's late:** the person it's assigned to, the day before
  it's due and once when it's overdue; nobody while nobody has it.

## Motivation

- **Work with a deadline is the common case** in support (an agreement's
  response time), finance (an invoice's due date), HR and sales. Without
  a date the inbox can't say what to do first, and every app adds its
  own column, badge, sort and scheduled job.
- **Reminders (RFC 0095) are one person's own note**, set by hand; a due
  date belongs to the record, is the same for whoever has it, and moves
  with it when it's reassigned or taken from a team.
- **The pieces are there:** a person on a record (RFC 0096), the inbox
  (RFC 0099), a team's queue (RFC 0102), and the schedule that tells
  reminders (`elyra:reminders`). The due date ties them together.

## Current state (0.71)

- A person field (`$assignees`) and a team field (`$teamFields`); the
  inbox's *Assigned to me* and *For my teams*, newest first, each item
  `{ model, record, kind, title, url, since }`.
- A date field (`since:date`) is a plain column: the list filters it by
  range (`dates`), nothing reads it as a deadline.
- `elyra:reminders` tells due reminders every minute.

## Design

### Over Laravel

- **The model names its due field:**

  ```php
  class CaseFile extends Model
  {
      use ElyraAssignments;
      protected $assignees = ['handler_id'];
      protected $dueField = 'due_on';   // a date or datetime column
  }
  ```

  A date is due by the end of that day in the app's timezone
  (`config('app.timezone')`); a datetime at that moment.
- **The inbox:** each item of a model with a due field has `due` (Unix
  seconds, the moment it's due) and `overdue`; *Assigned to me* and *For
  my teams* sort overdue first, then by `due` ascending, then the rest
  newest first; `counts` gains `overdue` (the user's own assigned and
  overdue).
- **The list:** `elyraList` takes a filter of kind `due` (`'due_on' =>
  'due'`): `overdue`, `today`, `week` (within seven days), `none`, any
  of them; and answers the server's `now` beside the page, so the
  badges agree with the filter whatever the desktop's clock says.
- **Scopes for the app's own queries:** `overdue()`, `dueBefore($at)`.
- **Told:** `elyra:due` in the schedule (every minute, with
  `ElyraBackend::due()`): the person assigned is told *Case 2041 is due
  tomorrow* once on the morning before (at `elyra.due.morning`, 08:00 by
  default, in the app's timezone) and *Case 2041 is overdue* once when
  it passes. A record narrowed out by the model's `scopeInbox` (an app's
  "closed") isn't told. Each told is kept in `elyra_due_told` (`model`,
  `record`, `kind`, `due`), so a moved date tells again and a reassigned
  record tells the new person; a record with only a team isn't told.
- **In the history,** a due field's change is a line as any field's.

### `@elyra/ui`

- **`<DueBadge due now>`:** *Due today*, *Due tomorrow*, *Due Fri 12
  Dec*, *1 day overdue*, *3 days overdue*, the overdue in the danger
  colour; nothing without a date. `now` from the page's answer, else the
  clock.
- **`<Inbox>`:** an item's `due` as the badge beside its title.
- **`<Table>`:** the `due` filter's options as chips, as `approval`'s.

### rata

- **`due_on:due`** in `make:resource --backend --generate`: a date
  column, `$dueField`, the badge as the list's column and on the detail
  view, the *Due* filter, and *Overdue* beside *Assigned to me* when the
  model has a person field. `due_at:due:datetime` for a time of day.
- **`make:inbox`** shows the badge (nothing else: the server sorts).

### Words

`dueToday`, `dueTomorrow`, `dueOn(date)`, `overdueDays(count)`,
`overdue`, `dueThisWeek`, `noDueDate`, the filter's `due`, and the
notices' *:one :title is due tomorrow* and *:one :title is overdue*.

## Implementation plan

1. Laravel: `$dueField` in `ElyraAssignments`, the scopes, the list's
   `due` filter and `now`, the inbox's `due`, `overdue` and order, the
   table and `elyra:due`; the test app (a customer's `due_on`) and
   `framework/tests/laravel_due.rs`.
2. `@elyra/ui`: `<DueBadge>`, the inbox's badge, the table's filter;
   words, docs, gallery.
3. `ratatosk`: the `:due` field, the filter, *Overdue*; tests and the
   smoke.
4. Docs: `backend.md`, `resources.md`, `ui/due-badge.md`, the skills,
   CHANGELOG.

## Open questions

1. **A date, or a date and time?** *Recommendation:* both, by the
   column's type. Most deadlines are a day ("by Friday"); an agreement's
   response time is a moment ("within 4 hours").
2. **Who is told?** *Recommendation:* the person assigned, the morning
   before and once when overdue. Not the team (RFC 0102 decided a team
   isn't told of each record; its inbox shows the badge), not whoever
   asked for it.
3. **Does the inbox put overdue first?** *Recommendation:* yes, in
   *Assigned to me* and *For my teams*: overdue, then soonest due, then
   newest. *Waiting for my approval* stays newest first; an approval's
   own due date is a later RFC.
4. **When is a record done?** *Recommendation:* the model's `scopeInbox`
   says, as it already does for the inbox: one rule for "not open any
   more", not a second.
5. **Working days?** *Recommendation:* no. "Due in 2 working days" is the
   app's to compute when it sets the date; the framework reads the date
   as given.
6. **Told again when it's still overdue?** *Recommendation:* no, once.
   The inbox's order and count keep it in sight; a daily notice for each
   late case is what makes people turn notices off.

## Decisions

Accepted 2026-12-02, with the open questions' recommendations:

1. **A date or a date and time,** by the due column's type.
2. **The person assigned is told,** the morning before and once when
   overdue; not the team, not whoever asked for it.
3. **The inbox puts overdue first** in *Assigned to me* and *For my
   teams*, then soonest due, then newest; *Waiting for my approval*
   stays newest first.
4. **A record is done when the model's `scopeInbox` leaves it out.**
5. **No working days;** the date is read as given.
6. **Told once** when overdue.

## As built

As designed, with these differences:

- **`ElyraBackend::due(['cases' => CaseFile::class])`** names the models
  `elyra:due` tells about, by resource (for the notice's link), beside
  turning on the table and the schedule.
- **A moment is a column the model casts to `datetime`**
  (`immutable_datetime`, `timestamp`); any other column is read as a day
  (its first ten characters), due at the midnight after it.
- **The list doesn't answer `now`:** that would be a new field on
  substrate's `Page`. `<DueBadge>` uses the desktop's clock in a list;
  the inbox answers `now` and its badges use it.
- **The inbox's `overdue`** is beside `counts`, not in it: the
  navigation's `inboxCount` adds `counts` up.
- **Told:** the notice is `RecordDue` (`action: "due"`, `kind` `soon` or
  `overdue`, `due`). `soon` from the morning before (`elyra.due.morning`,
  08:00 in the app's timezone): *Customer 2041 is due tomorrow*, or *… is
  due today* when the day has come before it was told; `overdue` once
  it's past: *… is overdue*. Each told is a row of `elyra_due_told`
  (model, record, kind, due, person), so a moved date or another person
  tells again. Only the first person field is told.
- **rata:** `due_on:due` is a day (a date column and picker); a moment is
  the model's cast, by hand. The badge is the list's cell (the last column
  when the field comes after the first five) and the detail view's;
  *Overdue* toggles `filters.due_on = ["overdue"]`; `make:inbox`
  needs nothing, `<Inbox>` shows the badge. A `due` field is refused
  without `--backend`.
- **Tested** against the test app the Laravel CI job builds (a
  customer's `due_on`, Bob's): `framework/tests/laravel_due.rs` is a step
  of its own (each state of the filter and two at once; Bob's inbox in
  order, `due`, `overdue` and `now`, `overdue` not in `counts`; with the
  app's folder, `php artisan elyra:due` telling the late one and today's,
  tomorrow's only after 08:00, the later one not, once each, and again
  for a moved date); the components' tests; and `make:resource ...
  due:due?` in the smoke.

## Not in this RFC

- An approval's due date ("approve by Friday") and escalating an
  approval that waits too long.
- Escalation of overdue work to a lead or a team.
- Priorities other than the date (*urgent*, *low*).
- Working days, holidays and business hours.
- Computing a date from rules (an agreement's response time per
  customer); the app sets the column.

## Alternatives considered

- **A reminder set for the person assigned** (RFC 0095): reuses the
  table, but a reminder is one person's and doesn't move with the
  record, and the list can't filter or sort by it.
- **The app's own date column and a badge in its views:** what apps do
  today; every one writes the same sort, filter, scheduled job and
  notice.
- **A priority field instead of a date:** says what's important, not
  when it's late; a date sorts and tells, and a priority can come later.
