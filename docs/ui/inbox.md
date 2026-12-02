# Inbox

The user's open work across the app ([RFC 0099](../proposals/0099-for-me.md)),
for a *For me* page: what waits for their approval, what's assigned to
them, and their reminders that are due. Over Laravel,
`Route::elyraInbox()` answers it across the models it names, each record
through its `view` policy ([backend](../backend.md#the-inbox)).

<!-- example: inbox/basic -->
```svelte
<script>
  import { Inbox } from "@elyra/ui";

  const now = Math.floor(Date.now() / 1000);
  let inbox = {
    waiting: [{ model: "invoices", record: "2041", kind: "invoice", title: "2041", url: "/invoices/2041", since: now - 3600 }],
    assigned: [
      { model: "cases", record: "88", kind: "case", title: "Broken delivery", url: "/cases/88", since: now - 86400 },
      { model: "cases", record: "91", kind: "case", title: "Refund", url: "/cases/91", since: now - 2 * 86400 },
    ],
    reminders: [{ model: "customers", record: "7", kind: "customer", title: "Grace Hopper", url: "/customers/7", since: now - 600, reminder: { id: 3, at: now - 600, note: "Call about the renewal" } }],
    counts: { waiting: 1, assigned: 2, reminders: 1 },
  };
  const without = (item) => {
    const reminders = inbox.reminders.filter((r) => r.reminder.id !== item.reminder.id);
    inbox = { ...inbox, reminders, counts: { ...inbox.counts, reminders: reminders.length } };
  };
  const decided = (item) => {
    const waiting = inbox.waiting.filter((w) => w.record !== item.record);
    inbox = { ...inbox, waiting, counts: { ...inbox.counts, waiting: waiting.length } };
  };

  // In an app, the commands: `api.inbox_index()`, `api.inbox_done(id)`, `api.invoices_approve(id)`, …
  const of = async () => inbox;
  const ondone = async (item) => without(item);
  const onsnooze = async (item) => without(item);
  const onapprove = async (item) => decided(item);
  const ondecline = async (item) => decided(item);
</script>

<Inbox {of} {ondone} {onsnooze} {onapprove} {ondecline} />
```

- **Three sections,** each with its count: *Waiting for my approval*
  (RFC 0097), *Assigned to me* (RFC 0096, as the model's `scopeInbox`
  narrows it) and *Reminders due* (RFC 0095); each the first 50, newest
  first, and *:count more* beyond them.
- ***For my teams*** (RFC 0102): what's given to a team of the user's
  and taken by nobody yet, each with its team and *Take it*; shown when
  the server answers it.
- **For someone away** (RFC 0105): what's asked of someone the user
  stands in for is in *Waiting for my approval*, marked *for Linus*
  ([Away](away.md)).
- **Due by** (RFC 0106): an item of a model with a due date has its
  [badge](due-badge.md), by the server's `now`; *Assigned to me* and *For
  my teams* put what's due first, soonest (so overdue) first, and the
  answer's `overdue` says how many of the user's own are late.
- **Escalated to me** (RFC 0109): what waited too long and was
  escalated to the user, an overdue record or an approval still waiting,
  each with who has it (*Grace has it*, *nobody has it*, *waiting for
  Omar*), and one stuck in a stage (RFC 0111) *in Waiting for 6 days*;
  the longest late first; shown only when there is some
  ([Escalation](../backend.md#escalation)).
- **An item** is its kind ("Invoice"), its title as a link to the record
  in the app, and since when: asked, last changed, or due.
- **A reminder** has *Done* and *Snooze* (an hour, tomorrow morning, next
  Monday); **an item waiting for approval** has *Approve* and *Decline…*
  (a reason, [RFC 0100](../proposals/0100-approve-from-where-you-are.md));
  after any of them the inbox reads again and calls `onchange`.
- **The count in the navigation** is `inboxCount(read)` from
  `@elyra/runtime`: the sections' sum, read again when a notice that
  changes it arrives (asked to approve, assigned, a reminder due,
  escalated), not
  polled. Pass its `refresh` as `onchange`.

```svelte
<script>
  import { inboxCount } from "@elyra/runtime";
  import { NavItem } from "@elyra/ui";
  import { api } from "./bindings";

  const count = inboxCount(() => api.inbox_counts());
</script>

<NavItem path="/inbox" {count}>For me</NavItem>
```

`rata make:inbox --backend /api/elyra/inbox` writes the commands, the
page and the navigation item ([Resources](../resources.md#the-inbox)).

## Accessibility

- A `<section>` named "For me", each part a `<section>` named by its
  heading; each time a `<time>` with its `datetime`.

## API

### Inbox

| Prop | Type | Default | Description |
|---|---|---|---|
| `of` | `() => Promise<{ waiting, assigned, reminders, counts }>` | — | The user's inbox: `inbox_index()`. |
| `ondone` | `(item) => Promise<unknown>` | — | A reminder done: `reminders_update(item.reminder.id, { done: true })`. |
| `onsnooze` | `(item, at: number) => Promise<unknown>` | — | A reminder moved to `at` (unix seconds). |
| `onapprove` | `(item) => Promise<unknown>` | — | Approves a waiting item: its model's `{p}_approve(item.record)`. |
| `ondecline` | `(item, reason: string) => Promise<unknown>` | — | Declines it, saying why: `{p}_decline(item.record, reason)`. |
| `ontake` | `(item) => Promise<unknown>` | — | Takes an item given to a team of the user's: its model's `{p}_take(item.record)`. |
| `onchange` | `() => void` | — | After an item is acted on: the count's `refresh`. |
| `models` | `Record<string, { one }>` | `{}` | What a model's record is called, over the server's `kind`. |
| `watch` | `unknown` | — | Reads again whenever it changes. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<section>`.
