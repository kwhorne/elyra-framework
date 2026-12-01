# RFC 0098 — Waiting for me: a list filtered by its approvals

**Status:** accepted (2026-12-01) · **Target:** 0.69.0 · builds on [RFC 0071](0071-lists-over-laravel.md), [RFC 0096](0096-assigned-to.md) and [RFC 0097](0097-approvals.md) · see [Decisions](#decisions)

## Summary

RFC 0097 gave a record an approval, and the person asked gets a notice.
What they can't do yet is open the list and see *every* record waiting
for them: the notice is gone once it's read, and the list can only filter
by the model's own columns, while an approval lives in `elyra_approvals`.

This RFC lets a list answer by approval:

```php
Invoice::query()->elyraList($request, [
    'filters' => ['status' => 'options', 'approval' => 'approval'],
]);
```

- **`waiting for me`, `waiting`, `approved`, `declined`, `not asked`:** the
  record's *current* approval, as `<Approval>` shows it; several at once
  are any of them.
- ***Waiting for me*** beside *Assigned to me* in the generated list, one
  press, and *Approval* among the list's filters.
- **The state on the row** (`approval: { state, asked_of_name }`), so the
  list can show a badge without asking per record.

## Motivation

- **An approver's day starts with the list.** "What's waiting for me" is
  the question; a notice per request doesn't answer it, and a
  notifications panel with forty unread doesn't either.
- **The one asking needs it too:** *Waiting* (everything still out),
  *Declined* (what to fix).
- **RFC 0097 left it out on purpose:** `elyraList` filters columns, and
  the approval is a row in another table. That's the gap.

## Current state (0.68)

- `elyraList` filters `text`, `options`, `range` and `dates`, each on a
  column of the model's table.
- `ElyraApprovals` has `isApproved()` and the `approved` scope; nothing
  answers "waiting for this user".
- The generated list has *Assigned to me* (RFC 0096), a filter on the
  person column; `--approval` adds the card, not a filter.

## Design

### Over Laravel

- **A filter kind `approval`,** named under any key (`'approval' =>
  'approval'` by convention), only for a model with `ElyraApprovals`:
  - the values sent are any of `mine`, `waiting`, `approved`,
    `declined`, `none`; unknown ones are ignored, as every filter's are;
  - each is the record's current approval (its latest row in
    `elyra_approvals`): `mine` is `waiting` asked of the signed-in user,
    `none` is never asked or withdrawn;
  - one `whereIn` on the key, bound, as the `approved` scope does; with
    the search, the other filters, the totals and the groups as before.
- **The scopes,** for the app's own queries too:
  `Invoice::waitingFor($user)`, `::approvalState('declined')`.
- **The state on each row:** with the kind among the filters, each item
  of the page gets `approval` (`state`, `asked_of`, `asked_of_name`, or
  `null`), in one query for the page.

### `@elyra/ui`

- **`<Table>`'s filter menu** takes `{ kind: "options", values: [...] }`
  for the key as for any options filter; the words are the `approval`
  group's (`waitingForMe`, `waiting`, `approved`, `declined`,
  `notAsked`).
- **`<ApprovalBadge state name>`:** *Waiting for Grace*, *Approved*,
  *Declined*, small enough for a cell.

### rata

- **`make:resource --backend --approval`** also:
  - writes the filter into the controller's `elyraList` options;
  - puts *Waiting for me* beside *Assigned to me* (`filters.approval =
    ["mine"]`, pressed again to clear), and *Approval* among the
    filters;
  - adds an *Approval* column with the badge.

## Implementation plan

1. Laravel: the kind in `ElyraList`, the scopes on `ElyraApprovals`,
   the state on the rows; `framework/tests/laravel_approvals.rs`
   extended (mine, waiting, declined, none, with a search).
2. `@elyra/ui`: `<ApprovalBadge>`, the words; docs, gallery.
3. `ratatosk`: the options, the button, the filter and the column; tests
   and the smoke.
4. Docs: `backend.md`, `resources.md`, `ui/approval.md`, the skills,
   CHANGELOG.

## Open questions

1. **A new filter kind, or a general "scope" filter** (`'scopes' =>
   ['waiting_for_me' => fn ($q, $user) => ...]`)? *Recommendation:* the
   kind. It's what this needs, it's bound and tested once; a general
   scope filter is a door to SQL the framework can't check, and can come
   when a second case asks.
2. **The state on every row, or only when filtered?** *Recommendation:*
   whenever the kind is in the options, one query per page; the badge is
   most useful in the unfiltered list.
3. **A count on the button** (*Waiting for me · 3*)? *Recommendation:*
   not in this RFC. It's a second query on every page load; a count
   belongs with an inbox across models (below).
4. **Locally?** *Recommendation:* no, as RFC 0097: approvals are over
   Laravel only.

## Decisions

Accepted 2026-12-01, with the open questions' recommendations:

1. **A filter kind `approval`,** not a general scope filter.
2. **The state on every row** whenever the kind is in the options, one
   query per page.
3. **No count on the button;** a count belongs with an inbox across
   models.
4. **Over Laravel only.**

## Not in this RFC

- An inbox across models ("everything waiting for me, assigned to me,
  due today"), which this and RFC 0096 are the parts of.
- Approving from the list, one or many at once.
- Filtering by who asked.

## Alternatives considered

- **A `status` column kept in sync** by a listener: two truths, and the
  history already has the real one.
- **The filter in the generated controller only:** every app would
  rewrite it; the next model with approvals would too.
