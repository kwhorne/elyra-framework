# RFC 0095 — A reminder on a record: "remind me about this on Friday"

**Status:** implemented (2026-12-01) · **Target:** 0.67.0 · builds on [RFC 0008](0008-laravel-notifications.md), [RFC 0089](0089-a-records-history.md) and [RFC 0094](0094-watching-a-record.md) · see [Decisions](#decisions)

## Summary

RFC 0094 tells a user when someone else does something to a record.
Much of a business day is the opposite: nothing happens, and that's the
problem. The invoice isn't paid by Friday, the quote isn't answered in a
week, the customer should be called back after the holidays. Today
that's a sticky note, a calendar entry with no link, or memory.

This RFC lets a user set a reminder on a record:

```svelte
<Remind of={() => api.invoices_reminders(id)} onremind={(at, note) => api.invoices_remind(id, at, note)} />
```

- **A reminder** is the user's own: a record, a time, and a note ("Call
  if not paid"). At that time they're told, with a link to the record.
- **Locally too:** a local app's reminder is shown by the OS
  (`Notifier`, RFC 0008) when it's due, by the app's scheduler; a click
  opens the record. Over Laravel, it's a Laravel notification, on the
  web and every desktop the user is on, sent by the server's schedule.
- **Done or snoozed:** a reminder shown can be marked done, or snoozed
  (an hour, tomorrow morning, next week).
- **`<Remind>`** in `@elyra/ui`: a bell-with-clock button in the
  record's header with quick times (*Later today*, *Tomorrow morning*,
  *Next Monday*, *In a week*, or a date and time), a note, and the
  record's open reminders. **`<Reminders>`**: the user's own, due first,
  for a *Reminders* page.
- **`make:resource --remind`** writes the commands and the button;
  `rata make:reminders` the page.

## Motivation

- **Follow-up is most of the work.** Dunning, quotes, support cases and
  sales all run on "check again on…". The record is where the context
  is; the reminder belongs on it.
- **It's the user's own, so it works without a server.** Unlike a
  mention (RFC 0092) or a watcher (RFC 0094), the person told is the one
  who asked, on this machine: a local app can have it as fully as a
  Laravel one.
- **The pieces exist:** OS notifications with a click that opens a path
  (RFC 0008's `Notifier` and `elyra:navigate`), the desktop scheduler
  (`Scheduler`), Laravel's notifications and schedule, and the
  record's title as RFC 0090 keeps it.

## Current state (0.69, with RFC 0089–0094)

- `Notifier::show(shown, on_click)` shows an OS notification and runs
  `on_click`; the notification list (RFC 0008) is Laravel's.
- `Scheduler` runs jobs on intervals or clock times, and catches up
  once after the machine wakes.
- Nothing keeps a time and a note against a record for a user.

## Design

### A reminder

```ts
{
  id: number,
  model: string,          // the resource
  record: string,
  title: string | null,   // the record's, when it was set
  at: number,             // unix seconds, when it's due
  note: string,           // plain text, may be empty
  done_at: number | null,
}
```

- **The user's own:** another user never sees it. A reminder outlives
  its record (the title says which one it was); a click on one whose
  record is gone opens the list instead.

### Kept locally (`#[model(reminders)]`)

- **`_elyra_reminders`** (`model`, `record`, `title`, `user_id`, `at`,
  `note`, `done_at`, `told_at`), made on first use, as RFC 0089's table.
- **`elyra::db::reminders`:** `set(db, model, record, title, at,
  note)`, `of_record`, `mine(db, open_only)`, `done`, `snooze(db, id,
  at)`, `delete`, `due(db, now)`; the user is the command's.
- **Told by the app:** `RemindersProvider` checks every minute
  (`Scheduler::every_minutes(1, …)`) for reminders due and not yet told,
  shows each with `Notifier` ("Invoice 2041: Call if not paid"), marks it
  told, and a click navigates to the record's page. Missed while the app
  was closed: told the next time it starts.

### Kept over Laravel (`use ElyraReminders;`)

- **`elyra_reminders`**, the package's migration
  (`ElyraBackend::reminders()`).
- **`Route::elyraReminders(['invoices' => Invoice::class])`:**
  `GET /invoices/{id}/reminders` (the user's own on the record), `POST`
  (`{ at, note }`), and `GET /elyra/reminders` (all the user's own, due
  first), `PATCH /elyra/reminders/{id}` (`{ at }` to snooze, `{ done:
  true }`), `DELETE`; a record through its `view` policy.
- **`php artisan elyra:reminders`**, in the app's schedule every minute,
  sends each one due `ReminderDue` (database and broadcast), which the
  desktop shows (RFC 0008) and opens by its `url`.

### `<Remind>` and `<Reminders>`

- **`<Remind>`:** a button (a count on it while the record has open
  reminders) opening a popover: quick times in the user's locale and
  time zone, a date-time picker, a note, *Remind me*; below, the
  record's open reminders with *Done* and *Delete*.
- **`<Reminders>`:** the user's reminders, *Overdue*, *Today*,
  *Upcoming*, *Done*; each linked to its record, with *Done*, *Snooze*
  and *Delete*.

### rata

- **`make:resource --remind`** (local or `--backend`): the model gets
  `reminders` (or the hint for `use ElyraReminders;`), the commands
  `{p}_reminders(id)` and `{p}_remind(id, at, note)`, and the detail
  view's header `<Remind>`.
- **`rata make:reminders`:** `reminders_index`, `reminders_done`,
  `reminders_snooze`, `reminders_delete` and an `#/reminders` page in the
  navigation; locally, the `RemindersProvider` wired in `main.rs`.

### Words

`remind`, `remindMe`, `laterToday`, `tomorrowMorning`, `nextMonday`,
`inAWeek`, `pickTime`, `note`, `done`, `snooze`, `overdue`, `today`,
`upcoming`, `noReminders`, and the notification's `:title: :note`.

## Implementation plan

1. `elyra-db`: `_elyra_reminders`, `#[model(reminders)]`,
   `elyra::db::reminders`; tests over SQLite.
2. `elyra`: `RemindersProvider` (scheduler and notifier), with a test
   on a paused clock and `Notifier::fake`.
3. The Laravel package: `ElyraReminders`, the migration, the routes,
   `elyra:reminders`, `ReminderDue`; the test app and
   `framework/tests/laravel_reminders.rs`.
4. `@elyra/ui`: `<Remind>`, `<Reminders>`; words, docs, gallery.
5. `ratatosk`: `--remind`, `make:reminders`; tests and the smoke.
6. Docs: `models.md`, `backend.md`, `resources.md`, `ui/remind.md`,
   `ui/reminders.md`, the skills, CHANGELOG.

## Open questions

1. **Locally, or only over Laravel?** *Recommendation:* both. The
   person reminded is the one who asked, on this machine; a local app
   needs it as much, and the OS shows it.
2. **Reminders for someone else ("remind Grace on Friday")?**
   *Recommendation:* not in this RFC. It's an assignment, with its own
   questions (may I, will they see it, who can change it); a mention in
   a comment (RFC 0092) covers "Grace, check this".
3. **Repeating reminders?** *Recommendation:* no. A follow-up is done
   or snoozed; a schedule that repeats is a job, not a reminder.
4. **What a click opens when the record is gone?** *Recommendation:*
   the *Reminders* page, the reminder marked so: a link that goes
   nowhere is worse than one that explains.
5. **Quick times by the user's clock or the server's?**
   *Recommendation:* the user's: "tomorrow morning" is 09:00 where they
   are, sent as unix seconds; the server only compares times.

## Decisions

Accepted 2026-12-01, with the open questions' recommendations:

1. **Locally and over Laravel:** the OS tells a local app's user, Laravel's
   notifications a server's.
2. **Only one's own reminders;** reminding someone else is not in this RFC.
3. **No repeating reminders:** done or snoozed.
4. **A record that's gone** opens the *Reminders* page, the reminder
   marked so.
5. **Quick times by the user's clock,** sent as unix seconds.

## As built

As designed, with these differences:

- **The model layer's API:** `reminders::set(db, model, record, title,
  at, note)`, `of_record`, `mine(db, done, limit)`, `done`, `snooze`,
  `delete`, and for telling them `due(db, now)` and `told(db, id)`;
  `reminders::title_of(&record)` reads the title as the history does.
- **`RemindersProvider` keeps its own minute,** a tokio interval that
  ticks once at start, instead of the app's `Scheduler`: it needs no
  other provider, and an interval counts only awake time, so after a
  sleep it ticks within a minute. It tells every reminder due on this
  machine, whoever's (a local database is one machine's).
- **A record that's gone:** over Laravel, `ReminderDue` links to
  `/reminders` with `gone: true`. Locally the provider doesn't know the
  models, so a click opens the record's page, which says it isn't
  found.
- **Each resource's commands change its own reminders:**
  `{p}_reminder_done(id, reminder)` and `{p}_reminder_delete(id,
  reminder)` beside `{p}_reminders` and `{p}_remind`, so `<Remind>` works
  without `make:reminders`. Over Laravel they ask the package's
  `/elyra/reminders/{id}`.
- **A reminder's `model`** is the table locally and the resource's name
  over Laravel (with the model's class kept as `type`, to see whether
  the record is gone); `make:reminders` keys its links by the resource's
  plural, which `make:resource` makes the table too.
- **`make:reminders`** finds the resources by their `{p}_remind`
  command, local or over Laravel.
- **`ElyraBackend::reminders()` schedules `elyra:reminders`** every
  minute itself; the app only runs the scheduler.
- **The quick times** are *Later today* (three hours on, at the hour),
  *Tomorrow morning*, *Next Monday* and *In a week* (09:00); a snooze is
  *In an hour*, *Tomorrow morning* or *Next Monday*.
- **The words** are the `reminders` group: `reminders`, `remind`,
  `laterToday`, `tomorrowMorning`, `nextMonday`, `inAWeek`, `pickTime`,
  `note`, `notePlaceholder`, `set`, `done`, `snooze`, `anHour`,
  `delete`, `overdue`, `today`, `upcoming`, `finished`, `showDone`,
  `noReminders`, `open(count)`, `gone`, `due(title)` (the OS's
  notification) and `loading`.
- **Tested** against real SQLite (`framework/tests/reminders.rs`: the
  user's own, a record's open ones, done, snoozed, due and told once),
  the provider with `Notifier::fake` (shown once, a click opening the
  record), the components' tests (the quick times by the local clock,
  set with a note, grouped, snoozed, done), by `make:resource --remind`
  and `make:reminders` in the smoke (built, linted, formatted and
  tested, `RemindersProvider` wired), and against the test app the
  Laravel CI job builds: `framework/tests/laravel_reminders.rs` is a
  step of its own (another user's refused, told once and again after a
  snooze, a gone record's to `/reminders`).

## Not in this RFC

- Reminders for other users, assignments and tasks.
- Repeating reminders, and reminders not on a record.
- Email or calendar export of a reminder (an app's `ReminderDue` can add
  `mail`).

## Alternatives considered

- **A calendar entry.** It has no link back, and the calendar isn't
  where the record's context is.
- **A due date field on each model.** One per model, one per purpose,
  and nobody is told when it passes.
