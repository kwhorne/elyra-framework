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

## Accessibility

- A `<section>` named "Approval"; each time a `<time>` with its
  `datetime`; the forms' fields labelled.

## API

### Approval

| Prop | Type | Default | Description |
|---|---|---|---|
| `of` | `() => Promise<{ approval, can }>` | — | The record's approval and what the user may do: `{p}_approval(id)`. |
| `onask` | `(person: string, note: string) => Promise<{ approval, can }>` | — | Asks someone: `{p}_ask_approval(id, person, note)`. |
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
| `approval` | `{ state, asked_of, asked_of_name } \| null` | `null` | A row's approval: a page's `approvals[key]`, or `<Approval>`'s current one. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<Badge>`'s `<span>`.
