# Approval

A record's approval ([RFC 0097](../proposals/0097-approvals.md)): sent to
someone to approve, approved or declined by them, and asked again when
it changes after. Over Laravel, `Route::elyraApprovals()` keeps the rules
([backend](../backend.md#approvals)); the component shows the state and
the buttons the server says the user may press.

<!-- example: approval/basic -->
```svelte
<script>
  import { Approval } from "@elyra/ui";

  const ada = { id: "7", name: "Ada" };
  const grace = { id: "9", name: "Grace Hopper" };
  const now = Math.floor(Date.now() / 1000);
  // Grace's view: Ada asked her, so she may approve or decline.
  let state = {
    approval: { id: 1, state: "waiting", asked_by: ada, asked_of: grace, note: "The discount for the renewal", reason: null, at: now - 3600, decided_at: null },
    can: { ask: true, approve: true, decline: true, withdraw: false },
  };

  // In an app, the commands: `api.invoices_approval(id)`, `api.invoices_approve(id)`, …
  const of = async () => state;
  const decided = (to, reason = null) => {
    state = { approval: { ...state.approval, state: to, reason, decided_at: Math.floor(Date.now() / 1000) }, can: { ask: true, approve: false, decline: false, withdraw: false } };
    return state;
  };
  const onapprove = async () => decided("approved");
  const ondecline = async (reason) => decided("declined", reason);
  const onask = async (person, note) => {
    state = { approval: { id: 2, state: "waiting", asked_by: grace, asked_of: [ada, grace].find((p) => p.id === person) ?? ada, note, reason: null, at: Math.floor(Date.now() / 1000), decided_at: null }, can: { ask: true, approve: false, decline: false, withdraw: true } };
    return state;
  };
  const onwithdraw = async () => decided("withdrawn");
  const people = async (search) => [ada, grace].filter((p) => p.name.toLowerCase().includes(search.toLowerCase()));
</script>

<Approval {of} {onask} {onapprove} {ondecline} {onwithdraw} {people} />
```

- **The state:** *Not sent for approval*, *Waiting for Grace*, *Approved
  by Grace* or *Declined by Grace* with the reason, and when; who asked,
  and their note.
- **The buttons** are the server's `can`: *Ask for approval…* (a person
  from `people(search)` and a note) for one who may change the record,
  *Approve* and *Decline…* (with a reason) for the person asked, never the
  one who asked, and *Withdraw* for the one who asked.
- **After a change** to an approved record the server asks again: the
  state is *Waiting* once more, and `watch` reads it.

`rata make:resource --backend --approval` puts it on the detail view,
with *Waiting for me* in the list ([Resources](../resources.md#approvals)).

## In a list

A Laravel list with an `approval` filter ([RFC 0098](../proposals/0098-waiting-for-me.md),
[backend](../backend.md#approvals)) answers each row's approval beside
the page, in `approvals` by the row's key; `<ApprovalBadge>` shows one in
a cell.

<!-- example: approval/badge -->
```svelte
<script>
  import { ApprovalBadge } from "@elyra/ui";

  // Each row's approval, as a list's page gives them in `approvals`.
  const approvals = {
    2041: { state: "waiting", asked_of: "9", asked_of_name: "Grace Hopper" },
    2042: { state: "approved", asked_of: "9", asked_of_name: "Grace Hopper" },
    2043: { state: "declined", asked_of: "7", asked_of_name: "Ada" },
  };
</script>

{#each [2041, 2042, 2043, 2044] as id (id)}
  <p>Invoice {id}: <ApprovalBadge approval={approvals[id] ?? null} /></p>
{/each}
```

- ***Waiting for Grace*** (the warning colour), ***Approved*** (success),
  ***Declined*** (danger); nothing for a row never asked or withdrawn.
- **The list's filter** takes `mine` (*Waiting for me*), `waiting`,
  `approved`, `declined` and `none`: a column's `filter: { options }`
  with the words `waitingForMe`, `waiting`, `approved`, `declined` and
  `notAsked`.

## In steps

An approval with more than one approver
([RFC 0101](../proposals/0101-approval-in-steps.md),
[backend](../backend.md#in-steps)) shows the steps approved before it
and *Step 2 of 2*; the badge says *Waiting for Linus (2/2)*. Its form
asks several in order: pick one, *Then…*, pick the next; `onask(person,
note, then)` gets the first and the rest.

## Away

When the person asked is away
([RFC 0105](../proposals/0105-away.md), [Away](away.md)), the state says
until when and who decides: *Waiting for Linus (away until 14 Dec 2026;
Bob decides)*. The stand-in may approve or decline it in their place; it
then reads *Approved by Bob for Linus* (`decided_by`, `decided_for`).

## Many at once

With rows selected in a list, `<ApproveMany>` in the table's `bulk`
snippet approves or declines them together
([RFC 0100](../proposals/0100-approve-from-where-you-are.md)): the
server decides the ones waiting for the user by the same rules as one,
and skips the rest.

<!-- example: approval/many -->
```svelte
<script>
  import { ApprovalBadge, ApproveMany, Table } from "@elyra/ui";

  const grace = { asked_of: "9", asked_of_name: "Grace Hopper" };
  let approvals = $state({
    2041: { state: "waiting", ...grace },
    2042: { state: "waiting", ...grace },
    2043: { state: "approved", ...grace },
    2044: { state: "waiting", ...grace },
  });
  const rows = [
    { id: 2041, number: "2041", customer: "Ada Lovelace" },
    { id: 2042, number: "2042", customer: "Kristen Nygaard" },
    { id: 2043, number: "2043", customer: "Ole-Johan Dahl" },
    { id: 2044, number: "2044", customer: "Margaret Hamilton" },
  ];
  let selected = $state([]);

  // In an app, the commands: `api.invoices_approve_many(ids)`, `api.invoices_decline_many(ids, reason)`.
  const decide = (ids, state) => {
    const decided = ids.filter((id) => approvals[id]?.state === "waiting");
    for (const id of decided) approvals[id] = { ...approvals[id], state };
    const skipped = ids.filter((id) => !decided.includes(id)).map((id) => ({ id, why: "not-waiting" }));
    return { decided, skipped };
  };
  const onapprove = async (ids) => decide(ids, "approved");
  const ondecline = async (ids) => decide(ids, "declined");
</script>

<Table {rows} bind:selected select label="Invoices" columns={["number", "customer", { key: "approval", label: "Approval" }]}>
  {#snippet cell(row, col)}
    {#if col.key === "approval"}<ApprovalBadge approval={approvals[row.id] ?? null} />{:else}{row[col.key]}{/if}
  {/snippet}
  {#snippet bulk(ids, clear)}
    <ApproveMany {ids} {onapprove} {ondecline} {clear} />
  {/snippet}
</Table>
```

- ***Approve 12*** asks first when it's more than one; ***Decline 12…***
  takes one reason for all.
- **Sent in calls of 500,** so *Select all that match* (every match,
  RFC 0077) works too.
- **After,** a toast says how many were decided and why the rest were
  skipped (*no longer waiting*, *asked of someone else*, *gone*, …), the
  selection is cleared, and `ondone(result)` is called.
- **The person who asked** is told once for many: "Grace approved 12
  invoices".

`make:resource --backend --approval` puts it in the list with
`{p}_approve_many(ids)` and `{p}_decline_many(ids, reason)`
([backend](../backend.md#many-at-once)).

## Accessibility

- A `<section>` named "Approval"; each time a `<time>` with its
  `datetime`; the forms' fields labelled.

## API

### Approval

| Prop | Type | Default | Description |
|---|---|---|---|
| `of` | `() => Promise<{ approval, can }>` | — | The record's approval and what the user may do: `{p}_approval(id)`. |
| `onask` | `(person: string, note: string, then: string[]) => Promise<{ approval, can }>` | — | Asks someone, and `then` after them in order: `{p}_ask_approval(id, person, note, then)`. |
| `onapprove` | `() => Promise<{ approval, can }>` | — | Approves: `{p}_approve(id)`. |
| `ondecline` | `(reason: string) => Promise<{ approval, can }>` | — | Declines: `{p}_decline(id, reason)`. |
| `onwithdraw` | `() => Promise<{ approval, can }>` | — | Withdraws: `{p}_withdraw_approval(id)`. |
| `people` | `(search: string) => Promise<{ id, name }[]>` | — | Who may be asked: `{p}_people(search)`. |
| `watch` | `unknown` | — | Reads again whenever it changes. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<section>`.

### ApprovalBadge

| Prop | Type | Default | Description |
|---|---|---|---|
| `approval` | `{ state, asked_of, asked_of_name, step?, steps? } \| null` | `null` | A row's approval: a page's `approvals[key]`, or `<Approval>`'s current one. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<Badge>`'s `<span>`.

### ApproveMany

| Prop | Type | Default | Description |
|---|---|---|---|
| `ids` | `(string \| number)[]` | `[]` | The selected keys: the `bulk` snippet's first argument. |
| `onapprove` | `(ids) => Promise<{ decided, skipped }>` | — | Approves them: `{p}_approve_many(ids)`. |
| `ondecline` | `(ids, reason: string) => Promise<{ decided, skipped }>` | — | Declines them: `{p}_decline_many(ids, reason)`. |
| `clear` | `() => void` | — | Empties the selection after: the `bulk` snippet's second argument. |
| `ondone` | `(result: { decided, skipped }) => void` | — | Called after, with every call's answer together. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<span>`.
