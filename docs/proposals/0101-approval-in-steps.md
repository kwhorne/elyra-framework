# RFC 0101 — An approval in steps: one after another, and by rule

**Status:** implemented (2026-12-01) · **Target:** 0.70.0 · builds on [RFC 0097](0097-approvals.md), [RFC 0098](0098-waiting-for-me.md), [RFC 0099](0099-for-me.md) and [RFC 0100](0100-approve-from-where-you-are.md) · see [Decisions](#decisions)

## Summary

RFC 0097 gave a record one approver. Real approvals often have more: the
team lead, then finance when it's over 10 000; the project manager, then
the customer's contact. Today the app writes that itself, in an
`ApprovalDecided` listener that asks the next person, and every app gets
the edge cases wrong: a decline in the middle, a change after the first
yes, who it waits for now.

This RFC lets an approval have steps:

```php
class Invoice extends Model
{
    use ElyraApprovals;

    // After the person asked: finance, when it's large.
    public function approvalSteps(): array
    {
        return $this->total > 10_000 ? [User::role('finance')->first()] : [];
    }
}
```

- **One after another:** the person asked, then each step the model
  adds, or the asker picks (*Ask Grace, then Linus*). The next is asked
  when the one before approves; the record is approved when the last
  does.
- **A decline ends it,** at whichever step; asked again from the start.
- **A change after a yes** (RFC 0097's rule) goes back to the first step.
- **`<Approval>` shows the steps:** *Approved by Grace · Waiting for
  Linus (2 of 2)*; the list's badge, the inbox and *Waiting for me* see
  only the step that waits.

## Motivation

- **Two-step approval is the common case** past the smallest company:
  expenses, purchases, credit, discounts, contracts all have a limit
  above which someone else must agree too.
- **The rules RFC 0097 keeps** (nobody approves their own, a change undoes
  it, the history says who) are the ones a hand-written chain breaks;
  they belong in the same place.
- **RFC 0097 left chains out on purpose** ("one at a time; a chain is
  asking the next person after an approval"), and RFC 0100 again.

## Current state (0.69, with RFC 0100)

- One approver per request; `isApproved()` is that one's yes.
- An app can ask the next person in an `ApprovalDecided` listener; the
  record then reads *Approved* in between, and the history doesn't know
  it was one approval.

## Design

### Over Laravel

- **`elyra_approvals` gains `step`, `steps` and `chain`** (the request's
  id, shared by its steps): each step a row, as today; the current one
  is the latest. A migration adds them, `1`, `1` and the row's own id for
  the rows there.
- **Asking:** `POST .../approval` takes `person` (one) or `people` (in
  order); the model's `approvalSteps()` (users, or ids) are added after,
  without anyone twice and never the one who asked.
- **An approval of step *k* of *n*:** the step is approved and kept in
  the history; step *k + 1* is asked (told, watching it); at *n*, the
  record is approved and the one who asked is told.
- **A decline** at any step ends the request; the one who asked is told
  who declined and why.
- **A change after a yes,** to `$approvalFields`, asks again from step 1
  with the same people; one in the middle (not yet approved by all) is
  asked again from step 1 too.
- **`state`, the filter and the inbox** read the current row: a request
  at step 2 is *waiting*, for step 2's person; `approved` only at the
  end. `isApproved()` and the `approved` scope are unchanged in meaning.

### `@elyra/ui`

- **`<Approval>`** shows each step done and the one waiting (*Approved by
  Grace, 3 Dec · Waiting for Linus · 2 of 2*), and its ask form takes
  more than one person, in order.
- **`<ApprovalBadge>`** says the step: *Waiting for Linus (2/2)*.

### rata

- Nothing new: `--approval`'s commands send `people` when the form has
  several; the card and the list read the steps.

### Words

`step(at, of)`, `then`, `addPerson`, and the notices' `:name approved
:one :title, now waiting for :next`.

## Implementation plan

1. Laravel: the columns and their migration, `approvalSteps()`, asking
   with `people`, the next step, a decline and a change in a chain;
   `framework/tests/laravel_approvals.rs` (two steps, a rule's step,
   declined at step 2, changed after the first yes).
2. `@elyra/ui`: `<Approval>`'s steps and its form; the badge; words,
   docs, gallery.
3. `ratatosk`: `people` in `{p}_ask_approval`; tests and the smoke.
4. Docs: `backend.md`, `ui/approval.md`, the skills, CHANGELOG.

## Open questions

1. **Steps from the model, the asker, or both?** *Recommendation:* both.
   The model knows the rule (finance above a limit), the asker knows the
   person (their own lead); the model's come after.
2. **Steps one after another, or at the same time ("any two of
   three")?** *Recommendation:* one after another only. In order is what
   limits mean, and it keeps "who does it wait for" one person; a quorum
   is its own RFC if apps ask.
3. **A change in the middle of a chain:** from step 1, or from where it
   was? *Recommendation:* from step 1, as a change after a yes is in
   RFC 0097. The first approver approved something else.
4. **A role or a team as a step** ("anyone in finance")?
   *Recommendation:* not in this RFC. A step is a person; `approvalSteps()`
   picks one (the finance lead). A team as approver goes with teams as
   assignees, which RFC 0096 left out.
5. **Approving many (RFC 0100) across steps?** *Recommendation:* yes,
   unchanged: each record's current step, if it's the user's.

## Decisions

Accepted 2026-12-01, with the open questions' recommendations:

1. **Steps from both:** the people the asker picks, then the model's
   `approvalSteps()`.
2. **One after another only;** it waits for one person at a time.
3. **A change in the middle of a chain** asks again from step 1.
4. **A step is a person;** a role or a team goes with teams as
   assignees, later.
5. **Approving many (RFC 0100)** decides each record's current step, if
   it's the user's.

## As built

As designed, with these differences:

- **The steps' people are on each row** (`people`, `{ id, name }` in
  order), with `step`, `steps` and `chain` (the first step's id); the
  answer's `done` is the steps approved before the current one, `{ id,
  name, at }`. A row from before the columns is a request of one step.
- **`approvalSteps()`** returns users or ids; one that is the asker, one
  already picked or one that doesn't exist is left out.
- **The history:** `asked` names everyone in the request; each step's
  `approved` (and a `declined`) has `step` (`1/2`); the next step being
  asked isn't a line of its own.
- **The one who asked** is told of each step's yes ("…, now waiting for
  Linus") when it's decided alone; approving many (RFC 0100) tells them
  once per call, as before.
- **`<Approval>`'s form** keeps the picked people above the picker
  (*Then…* adds the one picked, × takes one out); `onask(person, note,
  then)`. `{p}_ask_approval` takes `then: Vec<String>` and sends
  `people`.
- **The words** are the `approval` group's `stepOf`, `waitingForStep`,
  `then` and `removeStep`, and the notice's `:name approved :one :title,
  now waiting for :next`.
- **Upgrading:** `2026_12_05_000000_add_steps_to_elyra_approvals_table`
  adds the columns to a table made by 0.69's migration; the table's own
  migration has them since.
- **Tested** against the test app the Laravel CI job builds, with a third
  user (Cy) and a customer's rule (over 10 000 of credit, Cy after):
  `framework/tests/laravel_approvals.rs` (two steps by the rule, the next
  asked and told, *Waiting for me* following the step, approved at the
  last, a change after the yes and part way starting again, a decline at
  step 2, the people picked in order, the asker refused among them); the
  upgrade migration by dropping the columns and migrating again; the
  steps, the form and the badge in the component's tests; and
  `make:resource --backend --approval` in the smoke.

## Not in this RFC

- Several approving at the same time, or any *n* of *m*.
- Teams or roles as a step.
- Skipping a step ("finance is away"); the asker withdraws and asks
  again without it.

## Alternatives considered

- **The app's listener, as RFC 0097 said:** works for the happy path; the
  state between steps, a decline and a change are where it goes wrong,
  and every app writes them again.
- **A workflow engine** (states, transitions, roles): RFC 0097 turned it
  down; steps are the part of it business apps actually use.
