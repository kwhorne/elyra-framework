# RFC 0104 — *Done* and *Snooze* in a reminder's notice

**Status:** accepted (2026-12-01) · **Target:** 0.70.0 · builds on [RFC 0095](0095-a-reminder-on-a-record.md) and [RFC 0103](0103-act-from-the-notification.md) · see [Decisions](#decisions)

## Summary

"Reminder: invoice 2041 — call if not paid" pops up at nine. Most of the
time the answer is *done* (they paid) or *not now*. Today both mean
opening the app, finding the reminder, and pressing the button there.

RFC 0103 gave Laravel's notices the app's buttons and left the app's own
notices out, with *Snooze* as the first. This RFC gives a reminder's
notice two buttons, locally and over Laravel:

- ***Done*:** the reminder is done; nothing comes forward.
- ***Snooze*:** it's moved an hour on, and told again then.
- **A click** opens the record, as today.

## Motivation

- **A reminder's notice is a question** ("did you?"), and both answers
  are one press; the record is only needed when the answer is neither.
- **The parts exist:** RFC 0103's buttons and answers in the `Notifier`,
  RFC 0095's `done` and `snooze`, locally and over Laravel.

## Current state (0.70, with RFC 0103)

- Locally, `RemindersProvider` shows a due reminder through the
  `Notifier`; a click opens its record.
- Over Laravel, `ReminderDue` is a notice like any other: its data has
  `reminder` (the id), `model` and `record`, and no `action`.
- `NotificationActions` (RFC 0103) puts the app's buttons on Laravel's
  notices, by their kind.

## Design

### Locally

- **`RemindersProvider` shows *Done* and *Snooze*** with each due
  reminder; pressed, `reminders::done` or `reminders::snooze(now + 1h)`
  in the app's database, and the live lists follow (RFC 0005).

### Over Laravel

- **`ReminderDue`'s data gains `action: "reminder"`**, so it has a kind.
- **`NotificationActions::reminders(path)`:** *Done* and *Snooze* on
  `reminder` notices, through the package's `PATCH {path}/{id}` (`{ done:
  true }`, `{ at }`); added with `.merge(...)` to the app's own.
- **`make:reminders --backend`** prints the line for the `App`.

### Words

`done`, `snooze` (the labels; the app may pass its own).

## Implementation plan

1. `elyra`: the provider's buttons; `NotificationActions::reminders` and
   `merge`; tests with the fake notifier, locally (an in-memory database)
   and over an `HttpFake`.
2. The Laravel package: `action` in `ReminderDue`;
   `framework/tests/laravel_reminders.rs` checks it.
3. `ratatosk`: `make:reminders --backend`'s hint; tests and the smoke.
4. Docs: `backend.md`, `ui/remind.md` (its notices), CHANGELOG.

## Open questions

1. ***Snooze* for how long?** *Recommendation:* an hour, fixed. Two
   buttons is what every OS shows; a choice of times needs a menu macOS
   hides and Linux lacks. The reminders page keeps the choices.
2. **Locally too, or only over Laravel?** *Recommendation:* both. A local
   app's reminders are the more common case, and the buttons are the
   same.
3. **The labels' language?** *Recommendation:* the app's words
   (`elyra.reminders.done`, `.snooze`) when its catalog has them, else
   English, as the rest of the shell's own text.

## Decisions

Accepted 2026-12-01, with the open questions' recommendations:

1. ***Snooze* is an hour,** fixed; the reminders page keeps the choices.
2. **Locally and over Laravel.**
3. **The labels are the app's words** when its catalog has them, else
   English.

## Not in this RFC

- A choice of snooze times in the notice.
- Buttons on other local notices (an app's own `Notifier::show`; it can
  call `show_with` itself).

## Alternatives considered

- **The click asks** (*Done*, *Snooze*, *Open*) in a small window: one
  more window for what the OS's notice can hold.
