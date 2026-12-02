# RFC 0107 — A record's stage: where its work is, and the ways it moves on

**Status:** implemented (2026-12-02) · **Target:** 0.71.0 · builds on [RFC 0089](0089-a-records-history.md), [RFC 0094](0094-watching-a-record.md), [RFC 0096](0096-assigned-to.md), [RFC 0097](0097-approvals.md), [RFC 0099](0099-for-me.md) and [RFC 0106](0106-due-by.md) · see [Decisions](#decisions)

## Summary

A support case is *New*, then *In progress*, *Waiting for the
customer*, and *Solved*; an invoice is *Draft*, *Sent*, *Paid*. Today
each app writes that as a plain `status` column: any value can be typed,
a solved case can jump back to *New* without anyone noticing, an
invoice can be *Sent* before it's approved, and the inbox (RFC 0099) and
the due notices (RFC 0106) need the app's own `scopeInbox` to know what's
done.

This RFC gives a record a stage, declared by its model:

- **The stages and the ways between them:** *New → In progress →
  Solved*, *Solved → In progress* to reopen; nothing else.
- **Moved by a button, not a field:** the record shows its stage and the
  stages it can go to next; the server refuses a move the model doesn't
  allow, or the person may not make.
- **Closed stages:** a record in *Solved* leaves the inbox and isn't told
  it's overdue, without a `scopeInbox`.
- **A stage that needs an approval:** *Sent* only once the invoice is
  approved (RFC 0097).
- **Filtered and counted:** the list's *Stage* filter, and how many
  records are in each.

## Motivation

- **Every case and order system has stages.** It's the first column
  people look for and the one each app writes again: the options, the
  colours, which moves are allowed, who may make them, and what counts as
  done.
- **A free status field can't be trusted.** A `select` in the edit form
  lets anyone set any value; the rules ("only a manager closes", "not
  sent before it's approved") end up in the app's controller, or nowhere.
- **The pieces want one answer to "is it done?"** The inbox, the due
  notices and a team's queue each ask; today the app's `scopeInbox` says,
  written by hand per model (RFC 0106, decision 4).
- **The history (RFC 0089) and watching (RFC 0094) are there:** a move
  is a change like any other, kept and told, with *from* and *to*.

## Current state (0.71)

- A text field with options is a plain column; `make:resource` writes it
  as a text input, the list filters it by text.
- `scopeInbox` on the model decides what counts in the inbox, and from
  RFC 0106 what `elyra:due` tells.
- Approvals (RFC 0097) know when a record is approved; nothing else uses
  that to allow or refuse a step.

## Design

### Over Laravel

- **The model declares its stages** with the `ElyraStages` trait:

  ```php
  class CaseFile extends Model
  {
      use ElyraAssignments, ElyraStages;

      protected $stageField = 'stage';

      protected function stages(): array
      {
          return [
              'new'      => ['next' => ['open']],
              'open'     => ['next' => ['waiting', 'solved']],
              'waiting'  => ['next' => ['open', 'solved']],
              'solved'   => ['next' => ['open'], 'closed' => true],
          ];
      }
  }
  ```

  The first stage is a new record's. A stage without `next` may go to
  any other. Its label is the words' `stages.case_file.open`, else the
  key humanized.
- **A stage's rules:** `closed` (done: out of the inbox, not told it's
  due, out of a team's queue), `approved` (only an approved record goes
  to it, RFC 0097), and `ability` (a policy ability the person needs to
  move it there, e.g. `'solved' => [..., 'ability' => 'close']`; without
  it, `update`).
- **Moved by one route:** `POST /elyra/stages/{model}/{record}` with
  `{ to }`, through `Route::elyraStages()`: the move must be in the
  current stage's `next`, the person must have the ability, an
  `approved` stage needs the approval; else 422 with why (*A solved case
  can only go back to In progress*, *Not approved yet*), 403 without the
  ability. A write of the stage field through the resource's own update
  is refused the same way (the trait's `saving` hook), so the rule holds
  whatever writes it, except a seeder or a console command that says
  `Stage::force()`.
- **Answered with the record:** `stage` (the key), and `stage_next` (the
  stages this person may move it to, with each one's label), so the
  buttons show only what will work.
- **The list:** `elyraList`'s filter kind `stage` (`'stage' =>
  'stage'`): any of the keys, or `open` (not closed) and `closed`; and
  `GET /elyra/stages/{model}/counts`: how many in each stage, as the
  list's filter narrows them.
- **The inbox and the due notices** leave out a record in a closed stage
  (and still ask `scopeInbox` when the model has one).
- **The history:** a move is the stage field's change, *from* and *to*;
  watchers are told *Case 2041: In progress → Solved*. The stage field
  is bookkeeping for approvals: a move doesn't undo an approval.
- **An event for the app's own:** `StageMoved($record, $from, $to,
  $by)` after each move, for what the app does on entering a stage.

### `@elyra/ui`

- **`<Stage stage next onmove>`:** the stage as a pill (its colour by
  `open`/`closed`, or the model's `color`), and a button for each stage
  in `next`; one primary when there's one way on (*Mark as solved*),
  else a menu (*Move to…*). Busy and the server's refusal as a toast.
- **`<StageBadge>`:** the pill alone, for the list's cell and the inbox.
- **`<Table>`:** the `stage` filter's options as chips, with the counts
  beside each when the page has them.

### rata

- **`stage:stage(new,open,waiting,solved)`** in `make:resource --backend
  --generate`: a string column defaulting to the first, the model's
  `stages()` with each to the next and the last closed (printed as a
  hint to edit), the badge as the list's column, `<Stage>` on the
  detail view (and not a field in the form), the *Stage* filter with
  the counts. Refused without `--backend`.

### Words

`stage`, `moveTo(stage)`, `markAs(stage)`, `open`, `closed`, the
refusals *:from can't go to :to*, *Not approved yet*, and the watchers'
notice *:one :title: :from → :to*.

## Implementation plan

1. Laravel: `ElyraStages` (the declaration, the rules, the `saving`
   hook, `Stage::force()`), `Route::elyraStages()` (move and counts),
   the record's `stage_next`, the list's `stage` filter, the inbox, due
   and team queue leaving closed out, approvals treating the field as
   bookkeeping; the test app (a customer's `stage`) and
   `framework/tests/laravel_stages.rs`.
2. `@elyra/ui`: `<Stage>`, `<StageBadge>`, the table's chips and counts;
   words, docs, gallery.
3. `ratatosk`: the `:stage(...)` field, the filter, the detail view;
   tests and the smoke.
4. Docs: `backend.md`, `resources.md`, `ui/stage.md`, the skills,
   CHANGELOG.

## Open questions

1. **Declared in the model, or in config/a table?** *Recommendation:*
   the model, in code. Stages change with the app's code and its rules
   (abilities, approvals); a table the admins edit is a workflow engine,
   a much bigger thing.
2. **Moves not declared: allowed or refused?** *Recommendation:* a stage
   without `next` may go anywhere; with `next`, only there. An app starts
   with a list of stages and adds rules when it needs them.
3. **Does the update route refuse a stage change, or only the move
   route?** *Recommendation:* both, through the model's `saving` hook: a
   rule only the button keeps isn't a rule. `Stage::force()` for
   seeders, imports and migrations.
4. **Does a closed stage replace `scopeInbox`?** *Recommendation:* it
   adds to it. A model with stages needs no `scopeInbox` for "done"; one
   that has one keeps it for its other rules.
5. **Does a move undo an approval (RFC 0097)?** *Recommendation:* no:
   the stage field is bookkeeping, as `updated_at`. Moving an approved
   invoice to *Sent* mustn't make it unapproved.
6. **Who's told of a move?** *Recommendation:* the watchers, as for any
   change (RFC 0094), and the person assigned when it's someone else who
   moved it. Not the team.
7. **A board (columns by stage, dragged between them)?**
   *Recommendation:* not in this RFC; the stages, rules and counts first,
   the board on them next.

## Decisions

Accepted 2026-12-02, with the open questions' recommendations:

1. **Declared in the model,** in code; not a table the admins edit.
2. **A stage without `next` may go anywhere;** with `next`, only there.
3. **The rule holds on every write,** the move route and the update
   alike, through the model's `saving` hook; `Stage::force()` for
   seeders, imports and migrations.
4. **A closed stage adds to `scopeInbox`,** doesn't replace it.
5. **A move doesn't undo an approval:** the stage field is bookkeeping.
6. **The watchers are told,** and the person assigned when someone else
   moved it; not the team.
7. **No board in this RFC;** it's the next one, on the stages.

## As built

As designed, with these differences:

- **The routes:** the stages and their counts are `GET
  /elyra/stages/{resource}` (under the resource, `GET /{resource}/stages`
  would be its `show`); a record's stage is `GET` and `POST
  /{resource}/{id}/stage`, as the other per-record routes are. The
  counts are over all the model's records, not narrowed as the list is:
  that's the app's controller's filter, not the package's.
- **The record doesn't carry `stage_next`:** a generated model is typed,
  so `{p}_stage(id)` reads `{ stage, label, closed, next }` beside it,
  and `<Stage of>` loads it; `{p}_move(id, to)` answers the same after,
  and dispatches `{Model}Updated` (the record read again) so the lists
  follow.
- **`<Stage>`'s value is `current`** (bindable), not `state`, a name a
  Svelte component can't take beside `$state`. No colour per stage: the
  first plain, a closed one done, the rest under way.
- **`Stages::force(fn () => ...)`** is the way around the rules, a
  callback rather than a flag, so it can't be left on.
- **A new record** may only start as the first stage (an empty one is set
  to it); `force()` for an import that needs another.
- **Who's told:** a move is the history's change, so the watchers get it
  as *Ada moved customer Acme to In progress*, *New → In progress*; the
  person assigned is told the same when they don't watch it and someone
  else moved it (`action: "stage"`).
- **rata:** `status:stage(draft,sent,paid)` is a string; it isn't in the
  form (a new one is the first stage), nor edited in the table, nor set
  for many at once (`ElyraUpdateMany`'s quiet path would skip the rules).
  The list keeps it, as a due date, past the first five columns. The
  inbox shows no stage badge: a closed one isn't there.
- **The list's filter** takes `_open` and `_closed` beside the keys, not
  `open` and `closed`: those are common stage keys (the test app's *In
  progress* is `open`).
- **Tested** against the test app the Laravel CI job builds (a
  customer's stages: *New*, *In progress*, *Waiting*, *Signed* after an
  approval, *Solved* by who may delete customers, closed):
  `framework/tests/laravel_stages.rs` is a step of its own (the stages
  and labels, a new one's, the ways refused on the move and on the
  update, `next` by the user, *Signed* after the approval and the
  approval kept, the watcher told, the list's filter by a stage, open and
  closed, the inbox without the solved one, the counts); the components'
  tests; and a ticket's `status:stage(new,open,solved)` in the smoke.

## Not in this RFC

- A board view, dragging a card from one stage to the next.
- Stages edited by the app's admins at runtime, or one model with
  stages per kind (a *bug* and a *question* with different stages).
- Time in stage and reports on it (the history has the moves).
- Actions on entering a stage (assign, set a due date, notify a team);
  the app's own observer can, on the `StageMoved` event.
- Stages for a local (SQLite) resource.

## Alternatives considered

- **A text field with options and a validation rule:** what apps do
  today; it restricts the value, not the move, and nothing reads it as
  done.
- **An enum cast:** names the values, nothing more; no moves, no rules,
  no labels for the UI.
- **A full workflow engine** (states, guards, side effects, timers, an
  editor): every app pays for what a few need; stages with three rules
  cover cases, orders and invoices, and the `StageMoved` event leaves
  the rest to the app.
