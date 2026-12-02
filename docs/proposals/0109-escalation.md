# RFC 0109 — Escalation: when work waits too long

**Status:** implemented (2026-12-02) · **Target:** 0.71.0 · builds on [RFC 0097](0097-approvals.md), [RFC 0099](0099-for-me.md), [RFC 0102](0102-teams.md), [RFC 0105](0105-away.md) and [RFC 0106](0106-due-by.md) · see [Decisions](#decisions)

## Summary

Case 2041 was due on Monday. Grace was told on Sunday morning and again
on Monday night when it passed (RFC 0106). It's Wednesday. Grace is
swamped, the case is still at the top of her inbox, and the person who
leads support doesn't know. An invoice has been waiting for Omar's
approval for six days. Whoever asked for it can see that, but nobody
else can. RFC 0106 left both out: "escalation of overdue work to a lead
or a team" and "escalating an approval that waits too long".

This RFC tells someone else when work waits too long:

- **The model says who:** `escalateTo()` gives a person, several people
  or a team, such as the case's team lead or the finance manager.
- **And when:** `$escalateAfter`, how long past due (`'1 day'` by
  default). For an approval, `elyra.approvals.escalate_after`, how long
  it may wait (off by default).
- **Told once:** *Case 2041 is 2 days overdue: Grace has it*, a link to
  the record, and a line in its history.
- **Kept in sight:** the inbox gains *Escalated to me* for as long as the
  record is still overdue, or the approval still waits.
- **Nothing is moved.** The case stays with Grace and the approval stays
  Omar's. Whoever is told decides, and reassigning is one click (RFC
  0096).

## Motivation

- **A deadline without escalation is a reminder to one person.** If
  that person is the reason the work is late (swamped, ill but not
  marked away, or ignoring it), nobody else learns of it until a
  customer complains. Every service agreement and approval policy has a
  "then it goes to …" step.
- **Apps do it today with their own scheduled job:** a query for overdue
  work, a table so it tells once, a notice, and a page for the lead.
  It's the same job as `elyra:due`'s, with a different person told.
- **The pieces are there:** the due date and its told-once table (RFC
  0106), approvals with `at` and `asked_of` (RFC 0097), teams and their
  members (RFC 0102), a stand-in for someone away (RFC 0105), and the
  inbox's sections (RFC 0099).

## Current state (0.71)

- `elyra:due` tells the person assigned the morning before and once when
  overdue, keeping each notice in `elyra_due_told`. A record with only a
  team, or with nobody, isn't told.
- A waiting approval (`elyra_approvals`, `state = waiting`) shows in the
  approver's *Waiting for my approval* and in *My requests* for whoever
  asked. Nothing happens if it waits.
- A team is `{ id, name }` with members. It has no lead: the framework
  can't know who leads a team. That's the app's to say.

## Design

### Over Laravel

- **The model says who is told:**

  ```php
  class CaseFile extends Model
  {
      use ElyraAssignments;
      protected $dueField = 'due_on';
      protected $escalateAfter = '1 day';   // past due; '4 hours', '2 days'

      /** Who is told when it's late: a user, users, a Team, or null. */
      public function escalateTo(string $why): mixed
      {
          return $this->team?->lead ?? User::role('support-lead')->get();
      }
  }
  ```

  `$why` is `due` or `approval`, so a model can name different people
  for each. Null, or no `escalateTo()`, means the model's work isn't
  escalated. A team means its members (`Teams::members`).
- **When:** a record whose due moment plus `$escalateAfter` has passed,
  that the model's `scopeInbox` still keeps (open; a closed stage under
  RFC 0107), assigned or not. An unassigned overdue record is the case
  that most needs someone. An approval escalates when it has waited
  `elyra.approvals.escalate_after` (`'3 days'`, say; null by default)
  for a model with `escalateTo()`.
- **Told once:** `elyra:due` (already scheduled every minute) escalates
  too. Each escalation is kept in `elyra_escalations` (`model`,
  `record`, `why`, `key` (the due moment, or the approval's id),
  `user_id`, `at`). A new due date, or a new approval request, escalates
  again; the same one doesn't. Someone away is replaced by their
  stand-in (RFC 0105), as approvals already do. Whoever can't `view` the
  record isn't told, and neither is the person who has it, nor the
  approver.
- **The notice** (`RecordEscalated`, through the app's channels): *Case
  2041 is 2 days overdue: Grace has it* (*nobody has it*, *team Support
  has it*), or *Invoice 88 has waited 6 days for Omar's approval*. It
  carries a link to the record. In a desktop notification its actions
  (RFC 0103) are *Open* and, for an overdue record, *Assign to me*.
- **The history:** a line, *Escalated to Lena: 2 days overdue*, by *the
  app*.
- **The inbox:** a section `escalated`, *Escalated to me*: the records
  escalated to the user that are still overdue (by the same due date)
  or still waiting (the same approval) and still open. Each item has
  `{ ..., why, due, holder }`, where `holder` is who has it. The section
  sorts most overdue first. `counts` gains `escalated`.
- **For the app's own queries:** `Escalations::of($user)` and the event
  `RecordEscalated` (`$record, $why, $to`), for a webhook or a chat
  message.

### `@elyra/ui`

- **`<Inbox>`:** the *Escalated to me* section after *Waiting for my
  approval*. Each item shows the due badge and who has it.

### rata

- **`make:resource --backend --generate`** with a `:due` field prints a
  hint for `escalateTo()` and `$escalateAfter` beside the due one. It
  generates nothing: who is told is the app's.
- **`make:inbox`** shows the new section (the component does).

### Words

`escalated`, `escalatedToMe`, `nobodyHasIt`, `hasIt(name)`, the notices'
*:one :title is :days overdue: :holder has it* and *:one :title has
waited :days for :name's approval*, and the history's *Escalated to
:name*.

## Implementation plan

1. Laravel: `escalateTo()` and `$escalateAfter`, `Escalations` (find,
   tell once, stand-in, history), the table, `elyra.approvals.
   escalate_after`, `elyra:due` calling it, the inbox's section, the
   notice and the event; the test app (a customer's lead) and
   `framework/tests/laravel_escalation.rs`.
2. `@elyra/ui`: the inbox's section; words, docs, gallery.
3. `ratatosk`: the hint; tests.
4. Docs: `backend.md` (*Escalation*), the skills, CHANGELOG.

## Open questions

1. **Who is told?** *Recommendation:* whoever the model's `escalateTo()`
   gives: a user, users or a team. The framework has no lead or manager,
   and one rule ("the team's lead") wouldn't fit an app where it's the
   customer's account manager or a role. The method gets `$why`, so due
   and approval can differ.
2. **Does escalation move the work?** *Recommendation:* no, it only
   tells. Taking work from someone automatically is a decision about
   people, and a lead often knows why it's late. *Assign to me* and
   reassigning (RFC 0096) are one click.
3. **One level, or several** (the lead after a day, the head of support
   after three)? *Recommendation:* one. A second level is the same
   machinery with a list. It can come when an app needs it, and most
   never will.
4. **Is an unassigned overdue record escalated?** *Recommendation:* yes.
   `elyra:due` tells nobody about it today, so it's the case where an
   escalation matters most.
5. **Approvals: escalate by default?** *Recommendation:* no, only with
   `elyra.approvals.escalate_after` set. How long an approval may wait
   is policy, and turning the setting on is that choice.
6. **Is the approver also nudged** before the escalation?
   *Recommendation:* no. *Waiting for my approval* already shows it, and
   being told it's escalated is the nudge. A reminder before that is an
   app's own `Reminders` (RFC 0095).
7. **Working days** for `$escalateAfter`? *Recommendation:* no, as RFC
   0106 decided. `'1 day'` is 24 hours, and an app that needs business
   days writes `escalateAfter()` as a method that returns the moment.

## Decisions

Accepted 2026-12-02, with the open questions' recommendations:

1. **Whoever `escalateTo($why)` gives is told:** a user, users or a team;
   the framework has no lead.
2. **Escalation only tells;** the work stays where it is.
3. **One level.**
4. **An unassigned overdue record is escalated.**
5. **Approvals escalate only with `elyra.approvals.escalate_after` set.**
6. **No nudge to the approver first;** the escalation is the nudge.
7. **No working days;** `$escalateAfter` is read as given.

## As built

As designed, with these differences:

- **Over `due()`'s models:** `elyra:due` escalates the records of the
  models `ElyraBackend::due([...])` names, the approvals too; a model
  with approvals and no due date is named there for its approvals to
  escalate. `$escalateAfter` is `'1 day'`, `'4 hours'` or seconds; a
  method `escalateAfter(int $due): int` returns the moment instead (for
  working days).
- **Who isn't told:** the person who has it (the first person field),
  and, for an approval, who decides it (the person, or a team's people).
  Someone away is replaced by their stand-in before that, so a stand-in
  who has it isn't told either.
- **The notice's buttons:** the notice is `action: "escalated"` with
  `why`, `model` and `record`, so an app's `NotificationActions` (RFC
  0103) put *Assign to me* on it; the framework doesn't, as RFC 0103
  keeps a notice's buttons the app's.
- **The inbox's section** is `escalated`, after `waiting`, each item
  with `why`, `late`, `holder` and, for a due one, `due` and `overdue`;
  `<Inbox>` shows it only when it has items (it's the exception), and
  `inboxCount` reads again on an `escalated` notice.
- **The history's line** is `action: "escalated"`, `changes: { why, to }`
  (the ids, named in `names`); `<History>` says *Escalated to Ada, Lena:
  overdue* (or *: the approval waited*).
- **`elyra:due --now=<unix>`** runs it as at that moment, for a test or a
  replay.
- **rata** prints `$escalateAfter` and `escalateTo()` beside the due
  hint; `make:inbox` needs nothing new.
- **Tested** against the test app the Laravel CI job builds:
  `framework/tests/laravel_escalation.rs` is a step of its own (Ada told
  once of a customer two days late that Bob has, and of one nobody has;
  not Bob, nor one late since midnight; *Escalated to me* longest late
  first with who has it; the history's line; out of the inbox when the
  date moves; Cy told of an approval waiting four days, out when it's
  approved); the components' tests (`<Inbox>`'s section and holders,
  `<History>`'s line) and `inboxCount`'s.

## Not in this RFC

- Several escalation levels.
- Reassigning or taking work automatically.
- A team lead, a manager or an org chart in the framework.
- SLA policies: a response time computed per customer or priority.
- Working days, holidays and business hours.

## Alternatives considered

- **Tell the team as well as the person** when overdue: RFC 0102 decided
  a team isn't told of each record, and twelve people told of every late
  case is noise. The app can name a team in `escalateTo()` when that's
  what it wants.
- **A `lead_id` on teams:** gives one answer to "who", but the wrong one
  for apps where it's a role, a customer's manager or the person who
  asked. It's easy to write in `escalateTo()` when it's right.
- **Reminders (RFC 0095) set for the lead when the date is set:** don't
  move when the date moves, aren't told once per due date, and don't
  leave when the work is done.
