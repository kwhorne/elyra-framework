# RFC 0100 — Approve from where you are: the inbox and many at once

**Status:** implemented (2026-12-01) · **Target:** 0.69.0 · builds on [RFC 0077](0077-every-match-selected.md), [RFC 0097](0097-approvals.md), [RFC 0098](0098-waiting-for-me.md) and [RFC 0099](0099-for-me.md) · see [Decisions](#decisions)

## Summary

An approver with twelve expense claims waiting opens each one, presses
*Approve* and goes back, twelve times. The inbox (RFC 0099) shows what
waits, and the list filters it (RFC 0098), but approving still happens
one record at a time on its detail view.

This RFC lets them approve where they are:

- **In the inbox:** *Approve* and *Decline…* on each item waiting for
  them, as a reminder has *Done* and *Snooze*.
- **In the list, many at once:** with rows selected, *Approve* and
  *Decline…* in the selection's bar; the ones waiting for the user are
  decided, the rest are skipped and said.
- **The same rules:** only the person asked, never the one who asked;
  each decision a history line; the one who asked told, once for many.

## Motivation

- **Approving is repetitive work** for the person who does it most: a
  team lead's expenses on a Monday, a finance clerk's invoices at month's
  end. One at a time is what makes people approve without looking, or
  not at all.
- **RFC 0097 and RFC 0099 left it out on purpose** ("approving many
  records at once", "acting on an item from the inbox"); the rules and
  the places now exist.

## Current state (0.69, with RFC 0099)

- `POST /{resource}/{id}/approval/approve` and `.../decline`, one record.
- `<Approval>` on the detail view; `<Inbox>` links to the record.
- `<Table>`'s `bulk(selected, clear)` snippet holds actions for the
  selection; `make:resource` puts none there for approvals.

## Design

### Over Laravel

- **`POST /{resource}/approvals/approve`** (`{ ids }`) and
  **`.../decline`** (`{ ids, reason }`), added by `Route::elyraApprovals()`:
  - each record's waiting approval decided as one by
    `POST .../approval/approve` would be, in one transaction per record;
  - the ones that aren't waiting for the user (approved meanwhile, asked
    of someone else, asked by them) skipped;
  - answers `{ decided: [ids], skipped: [{ id, why }] }`;
  - at most 500 ids a call, as `elyraUpdateMany`.
- **One notice per person who asked:** "Grace approved 12 invoices" when
  a call decides several of theirs, linked to the list; one record's is
  RFC 0097's.

### `@elyra/ui`

- **`<Inbox onapprove ondecline>`:** *Approve* and *Decline…* (a reason)
  on a waiting item; then it reads again and calls `onchange`.
- **`<ApproveMany ids onapprove ondecline>`:** the two buttons for a
  `bulk` snippet, *Approve 12…* asking first, *Decline 12…* with a reason;
  after, a toast says how many were decided and how many skipped, and
  the selection is cleared.

### rata

- **`make:resource --backend --approval`** also writes
  `{p}_approve_many(ids)` and `{p}_decline_many(ids, reason)`, and
  `<ApproveMany>` in the list's `bulk` snippet.
- **`make:inbox`** passes `onapprove` and `ondecline` to `<Inbox>`,
  through each model's `{p}_approve` and `{p}_decline`.

### Words

`approveMany(count)`, `declineMany(count)`, `confirmApprove(count)`,
`decided(count)`, `skipped(count)`, and the notices' `:name approved
:count :many`, `:name declined :count :many`.

## Implementation plan

1. Laravel: the two routes, the skip rules, the notice for many; the
   test app and `framework/tests/laravel_approvals.rs` (many decided,
   the others skipped, one notice for many, each in the history).
2. `@elyra/ui`: `<ApproveMany>`, `<Inbox>`'s buttons; words, docs,
   gallery.
3. `ratatosk`: the commands, the bulk buttons, the inbox's; tests and the
   smoke.
4. Docs: `backend.md`, `resources.md`, `ui/approval.md`, `ui/inbox.md`,
   the skills, CHANGELOG.

## Open questions

1. **Decline many at once?** *Recommendation:* yes, with one reason for
   all. Declining a batch of duplicates is as common as approving one,
   and the reason is required as for one.
2. **What if some can't be decided?** *Recommendation:* decide the rest
   and say how many were skipped, and why on hover. Failing the whole
   batch for one approved meanwhile makes the user do it again.
3. **Ask before approving many?** *Recommendation:* yes, for more than
   one: "Approve 12 invoices?". One from the inbox is a single press, as
   on the detail view.
4. **One notice per record, or per person who asked?**
   *Recommendation:* per person who asked, per call, as RFC 0096's
   assignment does for many; each record still has its history line.
5. **"Every match" (RFC 0077)?** *Recommendation:* yes, in calls of 500,
   as setting a value for every match does; the bar says how many.

## Decisions

Accepted 2026-12-01, with the open questions' recommendations:

1. **Decline many at once,** with one reason for all.
2. **Decide the rest** and say how many were skipped, and why.
3. **Ask before approving more than one;** one from the inbox is a single
   press.
4. **One notice per person who asked, per call;** each record still has
   its history line.
5. **Every match,** in calls of 500.

## As built

As designed, with these differences:

- **Why one is skipped** is `missing`, `hidden` (its `view` policy),
  `not-waiting` or `not-asked`; `own` too, though asking oneself is
  already refused. `<ApproveMany>`'s toast says them in words
  (`skippedNotWaiting`, `skippedNotAsked`, `skippedOwn`,
  `skippedMissing`, `skippedHidden`), each once.
- **Each record in its own transaction:** one that fails doesn't undo
  the ones before it; the answer says what was decided.
- **The notice for many** links to the list (`/{resource}`) and has
  `records`, the keys decided; for one it's RFC 0097's, by the title.
- **Declining many** takes its reason in a field beside the buttons, not
  a dialog, as `<Approval>` and `<Inbox>` do.
- **The generated list's rows can be selected** with `--approval`
  (`select`), the buttons in its `bulk` snippet.
- **`make:inbox`** approves and declines through each model's own
  `{p}_approve` and `{p}_decline`, by the item's `model`; a model without
  approvals gets no buttons.
- **The words** are the `approval` group's `approveMany`,
  `declineMany`, `confirmApprove`, `decided`, `skipped` and the skips',
  in English and Norwegian.
- **Tested** against the test app the Laravel CI job builds:
  `framework/tests/laravel_approvals.rs` (many decided, one no longer
  waiting and one gone skipped, the one who asked told once for two, the
  one who asked not deciding, a decline needing its reason); in the
  components' tests (asked first for many, not for one, calls of 500,
  the toast, declining with a reason, the inbox's buttons); and by
  `make:resource --backend --approval` and `make:inbox` in the smoke.

## Not in this RFC

- Rules that approve by themselves ("under 1 000, approved").
- Approving from a notification in the OS.
- Chains (finance after the team lead).

## Alternatives considered

- **A "next" button on the detail view** (approve and open the next
  waiting): still one at a time, and the list's filter is already the
  queue.
- **Approving many as setting a `status` for the selection** (RFC 0080):
  skips every rule RFC 0097 keeps (who may, the history, the notice).
