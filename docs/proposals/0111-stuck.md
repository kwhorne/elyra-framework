# RFC 0111 — Stuck: someone told when work sits in a stage too long

**Status:** implemented (2026-12-02) · **Target:** 0.71.0 · builds on [RFC 0107](0107-stages.md), [RFC 0109](0109-escalation.md) and [RFC 0110](0110-time-in-stage.md) · see [Decisions](#decisions)

## Summary

A case has been in *Waiting for the customer* for nine days. Since RFC
0110 the board marks it *Stale*, but only for whoever opens the board.
It has no due date, so escalation (RFC 0109) never fires: nothing is
late, it's only stuck. RFC 0110 left this out: "telling someone a record
is stale (escalation on time in stage)".

This RFC lets a stage say when it's worth telling someone:

- **The stage says when:** `'escalate' => '5 days'` beside its `'stale'`,
  or `true` for as soon as it's stale.
- **The model says who:** the same `escalateTo($why)` as RFC 0109, with
  `$why` `stale`.
- **Told once per stay:** *Case 2041 has been in Waiting for 9 days:
  Grace has it*. Moved out and back in, it's a new stay and can be told
  again.
- **Kept in sight:** in *Escalated to me* while it's still in that
  stage, with how long. A line in its history. Nothing moves.

## Motivation

- **"Stuck" is not "late".** Much work has no deadline but a normal
  pace: a quote waiting for approval, a candidate waiting for an
  interview, a case waiting for a supplier. Leads ask for "anything that
  sat in a stage over a week", and today that's someone's own scheduled
  job.
- **The pieces are all there:** a stage's `stale` and since when (RFC
  0110), who to tell and the tell-once table, the stand-in, the notice,
  the inbox's section and the history's line (RFC 0109). This RFC
  connects them with a third reason.
- **Shown isn't enough when nobody looks.** The board's mark serves the
  person working the column. The lead wants to be told.

## Current state (0.71)

- A stage's `'stale' => '3 days'` marks a card and a badge. Nobody is
  told.
- `elyra:due` escalates what's overdue and approvals that wait, over the
  models `ElyraBackend::due([...])` names, to `escalateTo('due')` and
  `escalateTo('approval')`. It runs only when `due()` is called.
- `Stages::sinceMany()` says since when each record is in its stage,
  from the moves `ElyraBackend::stages()` keeps.

## Design

### Over Laravel

- **The stage opts in:**

  ```php
  protected function stages(): array
  {
      return [
          'waiting' => ['next' => ['open', 'solved'], 'stale' => '3 days', 'escalate' => '5 days'],
          'review'  => ['next' => ['done'], 'stale' => '2 days', 'escalate' => true],  // when stale
          // ...
      ];
  }

  public function escalateTo(string $why): mixed   // `due`, `approval` or `stale`
  {
      return $this->team?->lead;
  }
  ```

  A stage without `escalate`, or a closed one, is never escalated.
  Neither is a record whose since is unknown (its moves weren't kept).
- **Told once per stay:** kept in `elyra_escalations` with `why` `stale`
  and `key` the moment it entered the stage, so the same stay is told
  once, and a stay after moving out and back is told again. As in RFC
  0109: someone away through their stand-in, not the person who has it,
  not anyone who can't `view` it.
- **Run by `elyra:due`,** over the models `Route::elyraStages()` names as
  well as `due()`'s. `ElyraBackend::stages()` schedules `elyra:due`
  too, so an app with stages and no due dates gets it.
- **The notice** (`RecordEscalated`, `why: "stale"`): *Case 2041 has been
  in Waiting for 9 days: Grace has it* (*nobody has it*, *team Support
  has it*).
- **The history:** *Escalated to Lena: in Waiting 9 days*.
- **The inbox:** *Escalated to me* lists it while it's still in that
  stage since the same moment. Its item has `why: "stale"`, `stage` (`{
  key, label }`) and `since`.

### `@elyra/ui`

- **`<Inbox>`:** a `stale` item says who has it and *in Waiting for 9
  days*.
- **`<History>`:** *Escalated to Lena: in Waiting too long*.

### rata

- The `stages()` hint shows `'escalate'` beside the commented `'stale'`.

## Implementation plan

1. Laravel: `escalate` in `Stages::of()`, the `stale` reason in
   `Escalations` (find, tell once, still stuck), the models from
   `elyraStages`, `stages()` scheduling `elyra:due`, the inbox's item;
   the test app (*Waiting* escalates after 5 days) and a case in
   `framework/tests/laravel_escalation.rs`.
2. `@elyra/ui`: the inbox's and history's words; tests.
3. `ratatosk`: the hint.
4. Docs: `backend.md` (*Escalation*, *Time in stage*), the skill,
   CHANGELOG.

## Open questions

1. **What opts a stage in?** *Recommendation:* its own `'escalate'`, a
   duration or `true` (as soon as it's stale). `stale` alone only marks,
   as RFC 0110 decided: a board's mark at three days and a lead told at
   five are different thresholds, and many stale marks aren't worth a
   notice.
2. **Who is told?** *Recommendation:* `escalateTo('stale')`, the same
   method as RFC 0109 with a third reason. A model can tell someone else
   for stuck work, or nobody (`null`).
3. **Once per what?** *Recommendation:* once per stay, keyed by the
   moment it entered the stage. Bouncing between *Waiting* and *In
   progress* resets the clock, as the board's time does.
4. **Which models?** *Recommendation:* those `Route::elyraStages()`
   names, and `ElyraBackend::stages()` schedules `elyra:due`. An app with
   stages shouldn't also have to call `due()` for this.
5. **Is the person who has it told first?** *Recommendation:* no, as
   RFC 0109 decided for approvals: the board's *Stale* is their sign,
   and the escalation is the nudge.
6. **Working days?** *Recommendation:* no, as RFCs 0106, 0109 and 0110
   decided.

## Decisions

Accepted 2026-12-02, with the open questions' recommendations:

1. **A stage opts in with its own `'escalate'`,** a duration or `true`;
   `stale` alone only marks.
2. **`escalateTo('stale')` says who;** `null` is nobody.
3. **Once per stay,** keyed by the moment it entered the stage.
4. **Over the models `Route::elyraStages()` names;**
   `ElyraBackend::stages()` schedules `elyra:due`.
5. **The person who has it isn't told first.**
6. **No working days.**

## As built

As designed, with these differences:

- **`escalate`** is in `Stages::of()` as seconds: `true` is the stage's
  `stale` (none without one), `false` or absent none.
- **Run once a minute, scheduled once:** `ElyraBackend::stages()` and
  `due()` both schedule `elyra:due`, and it's in the schedule once
  however many ask. Overdue and approvals stay over `due()`'s models;
  stuck is over `Route::elyraStages()`'s.
- **The history's line** has `stage` (the stage's label) beside `why` and
  `to`: *Escalated to Lena: in Waiting too long*.
- **The inbox's item** has `stage` (`{ key, label, closed }`) and `late`
  (when it entered); `<Inbox>` says *in Waiting for 6 days* by the
  answer's `now`.
- **Tested** in `framework/tests/laravel_escalation.rs` (its own CI step
  already): a customer in *Waiting* not told at once, told to Ada once
  when its move is six days back (`php artisan tinker`), not to Bob who
  has it; *Escalated to me* with its stage; the history's line; out of
  the inbox once it moves on. The components' tests for the inbox's and
  the history's words.

## Not in this RFC

- Several levels (the lead at five days, the head at ten).
- Moving a stuck record on automatically.
- Stuck by person or team ("Grace's cases waiting over a week").
- A digest instead of one notice per record.

## Alternatives considered

- **Escalate every stale stage:** one setting fewer, but turns every
  visual mark into a notice; teams would drop `stale` to stop them.
- **A due date set on entering a stage** (an observer on `StageMoved`):
  reuses RFC 0109 as it is, but overwrites a real deadline, and the
  "due" would be a made-up one in the list and the inbox.
- **A scheduled job in the app:** what apps do today; the same query,
  tell-once table and notice in every app.
