# RFC 0097 — Approvals: a record sent to someone to approve

**Status:** implemented (2026-12-01) · **Target:** 0.68.0 · builds on [RFC 0089](0089-a-records-history.md), [RFC 0092](0092-comments-on-a-record.md), [RFC 0094](0094-watching-a-record.md) and [RFC 0096](0096-assigned-to.md) · see [Decisions](#decisions)

## Summary

A purchase over a limit, a discount, a credit note, a contract, a
leave request: before it counts, someone else says yes. Today an app
writes this as a `status` field, a person field and a comment, and every
app gets the rules wrong in its own way: the approver approves their own
request, a change after the approval goes unnoticed, nobody knows who
it waits for.

This RFC gives a record an approval:

```svelte
<Approval of={() => api.invoices_approval(id)} onask={(person, note) => api.invoices_ask_approval(id, person, note)} />
```

- **Asked of a person** (RFC 0096's people), with a note: they're told
  ("Ada asks you to approve invoice 2041") and watch the record
  (RFC 0094).
- **Approved or declined,** with a reason when declined; the one who
  asked is told. Nobody approves their own request.
- **A change after approval undoes it:** an approved record that's
  changed in the fields the model names goes back to *Waiting*, and the
  approver is asked again.
- **Kept in the history:** each request, approval and decline is a line
  (RFC 0089) with its note, so the record says who approved what, when.
- **`<Approval>`** in `@elyra/ui`: the record's state (*Not asked*,
  *Waiting for Grace*, *Approved by Grace*, *Declined by Grace*: the
  reason), and the buttons the user may press. *Waiting for me*
  beside the list's views.

## Motivation

- **Every business app has an approval somewhere,** and it's the step
  whose mistakes cost money: approving one's own expense, paying an
  invoice changed after it was approved.
- **The pieces exist:** people and their notices (RFC 0096), watching
  (RFC 0094), a history that names people (RFC 0089, 0096) and a
  conversation for the back and forth (RFC 0092). What's missing is the
  state between them and its rules.

## Current state (0.68, with RFC 0089–0096)

- A person field can say who should approve; nothing says whether they
  did.
- The history shows a `status` change, not who was allowed to make it.
- Nothing stops a change to an approved record, or tells anyone of it.

## Design

### Over Laravel (`use ElyraApprovals;`)

- **`elyra_approvals`** (`model`, `record`, `asked_by`, `asked_of`,
  `note`, `state`: `waiting`, `approved`, `declined`, `reason`, `at`,
  `decided_at`), the package's migration (`ElyraBackend::approvals()`):
  a record's current approval, its earlier ones kept as history lines.
- **`Route::elyraApprovals(['invoices' => Invoice::class])`:**
  - `GET /invoices/{id}/approval`: the current one, and what the user may
    do (`can: { ask, approve, decline, withdraw }`);
  - `POST .../approval` (`{ person, note }`): ask, through the model's
    `update` policy; asking again replaces a waiting one;
  - `POST .../approval/approve`, `.../decline` (`{ reason }`): by the
    person asked only, never the one who asked;
  - `DELETE .../approval`: withdrawn by the one who asked.
- **`$approvalFields`** (default: every field but the bookkeeping): a
  change to one of them on an approved record puts it back to *Waiting*,
  asked of the same person, and tells them ("Invoice 2041 was changed
  after you approved it").
- **The notices:** `ApprovalAsked` to the person asked, `ApprovalDecided`
  to the one who asked; database and broadcast, queued when the app has
  a queue.
- **`$model->isApproved()`** for the app's own rules ("don't send an
  invoice that isn't"), and the `approved` scope for its queries.

### `<Approval>`

- **The state,** with who and when, the note and the reason.
- **The buttons the user may press:** *Ask for approval…* (a person
  picker and a note), *Approve*, *Decline…* (a reason), *Withdraw*; from
  `can`, so the server's rules are the ones shown.

### rata

- **`make:resource --backend --approval`:** the commands
  `{p}_approval`, `{p}_ask_approval`, `{p}_approve`, `{p}_decline`,
  `{p}_withdraw_approval`, `<Approval>` on the detail view, and *Waiting
  for me* in the list (a filter the index takes, `approval=mine`).

### Words

`approval`, `notAsked`, `waitingFor(name)`, `approvedBy(name)`,
`declinedBy(name)`, `ask`, `approve`, `decline`, `withdraw`, `reason`,
`note`, `waitingForMe`, and the notices' `:name asks you to approve
:one :title`, `:name approved :one :title`, `:name declined :one
:title`, `:one :title was changed after you approved it`.

## Implementation plan

1. The Laravel package: `ElyraApprovals`, the migration, the routes,
   the notices, the history's lines, the change rule; the test app and
   `framework/tests/laravel_approvals.rs`.
2. `@elyra/ui`: `<Approval>`; words, docs, gallery.
3. `ratatosk`: `--approval`, the commands, the card and *Waiting for me*;
   tests and the smoke.
4. Docs: `backend.md`, `resources.md`, `ui/approval.md`, the skills,
   CHANGELOG.

## Open questions

1. **One approver, or a chain (team lead, then finance)?**
   *Recommendation:* one at a time in this RFC; a chain is asking the
   next person after an approval, which the app can do in its own
   `ApprovalDecided` listener. Rules for chains are their own RFC.
2. **Locally?** *Recommendation:* no. Approval is between two people; a
   local app has one, as RFC 0094 and 0096 say.
3. **Does a change after approval undo it, or is it refused?**
   *Recommendation:* undo it and ask again. Refusing every change to an
   approved record makes a typo a support case; the app can still refuse
   in its policy.
4. **Which fields count?** *Recommendation:* all but the bookkeeping by
   default, `$approvalFields` to narrow it (an invoice's `total`, not its
   `notes`).
5. **Who may ask?** *Recommendation:* anyone the model's `update` policy
   lets change it; who may be asked is the people (RFC 0096), and only
   someone who may `view` it is told.

## Decisions

Accepted 2026-12-01, with the open questions' recommendations:

1. **One approver at a time;** a chain is the app's, from its
   `ApprovalDecided` listener.
2. **Over Laravel only.**
3. **A change after approval undoes it** and asks the same person again.
4. **Every field but the bookkeeping counts,** `$approvalFields` to
   narrow it.
5. **Who may ask is the model's `update` policy;** who may be asked is
   the people (RFC 0096), told only if they may `view` it.

## As built

As designed, with these differences:

- ***Waiting for me* isn't in the list yet:** it needs the list's index
  to filter by the approvals table, which `elyraList` doesn't do. The
  notice and the card say it; the list's filter is a follow-up.
- **Asking yourself is refused** ("Ask someone else to approve it"), as
  approving one's own request is; asking again while one waits withdraws
  the waiting one first.
- **The history's lines** are `History::note()`'s, written only for a
  model with `ElyraHistory`: `asked` (the approver and the note, the
  person named), `approved`, `declined` (the reason), `withdrawn` and
  `reopened`. `<History>` and `<Activity>` word each.
- **Asked again after a change** to `$approvalFields` (every field but
  the bookkeeping by default); the person isn't told when they made the
  change themselves.
- **The people to ask** are RFC 0096's: `--approval` writes
  `{p}_people(search)` too, and the app adds `Route::elyraPeople()`.
- **The commands answer the route's JSON** (`{ approval, can }`) as a
  `serde_json::Value`; `<Approval>` reads it.
- **A withdrawn approval** shows as *Not sent for approval*.
- **The words** are the `approval` group (`approval`, `notAsked`,
  `waitingFor`, `approvedBy`, `declinedBy`, `askedBy`, `ask`, `send`,
  `person`, `note`, `approve`, `decline`, `declineAction`, `reason`,
  `withdraw`, `cancel`, `waitingForMe`), the history's `asked`,
  `approved`, `declined`, `withdrawn`, `reopened`, and the activity's
  `…Record` of each.
- **Tested** against the test app the Laravel CI job builds (a
  customer's `credit` counts): `framework/tests/laravel_approvals.rs` is a
  step of its own (who may ask, asking oneself refused, told, approved by
  the person asked only, asked again after a change, declined with a
  reason, withdrawn, each step in the history); in the component's tests;
  and by `make:resource --backend --approval` in the smoke.

## Not in this RFC

- Chains and rules ("over 10 000, finance too").
- Approving many records at once.
- Approvals locally.
- Signatures (a legal one is a document's, not a record's).

## Alternatives considered

- **A `status` field and a person field.** What apps do today; every rule
  above is then the app's to remember.
- **A generic workflow engine.** States, transitions and roles for every
  model; far more than "someone else says yes", and harder to read.
