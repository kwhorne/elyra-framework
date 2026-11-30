# History

A record's history ([RFC 0089](../proposals/0089-a-records-history.md)):
who changed what, and when, newest first. A model with `#[model(history)]`
keeps a line for each create, update, delete and restore; `{p}_history(id,
before)` answers them a page at a time.

<!-- example: history/basic -->
```svelte
<script>
  import { History } from "@elyra/ui";

  const now = Math.floor(Date.now() / 1000);
  const lines = [
    { id: 4, at: now - 120, user: { id: "7", name: "Ada" }, action: "updated", changes: { status: ["open", "paid"] }, batch: "b1", batch_size: 340 },
    { id: 3, at: now - 3 * 3600, user: { id: "9", name: "Grace" }, action: "updated", changes: { amount: [12000, 12400], due: [null, "2026-12-05"] }, batch: null, batch_size: null },
    { id: 1, at: now - 3 * 86400, user: null, action: "created", changes: { number: [null, "2041"] }, batch: null, batch_size: null },
  ];

  // In an app, the command: `(before) => api.invoices_history(id, before)`.
  const of = async (before) => (before === null ? lines : []);
</script>

<History {of} fields={{ status: "Status", amount: "Amount", due: "Due" }} />
```

- **A line** says who ("The app" for a write without a signed-in user),
  what (each field from its value before to its value after), and when
  ("2 hours ago", the exact time in its tooltip).
- **A batch** (a column set for 340 rows, a delete of many) says how many
  others it changed with it: "with 339 others".
- **`fields`** names a key by its label; without it, the key itself
  ("due_date" → "Due date"). **`refs`** gives a related field its `ref`
  ([a related record](table.md#a-related-record)), so its keys read as
  names.
- *Show more* fetches the next page, `of(lastId)`.
- **`watch`** (the record, from its live query) reads the newest page
  again when it changes: a write, here or on another machine, shows at
  once.

## Accessibility

- A `<section>` named "History", its lines an ordered list, each change a
  list item; the time a `<time>` with its `datetime`.

## API

### History

| Prop | Type | Default | Description |
|---|---|---|---|
| `of` | `(before: number \| null) => Promise<Line[] \| Page<Line>>` | — | The lines before the line `before`, newest first: the history command. |
| `fields` | `Record<string, string>` | `{}` | A field's label, by its key. |
| `refs` | `Record<string, Ref>` | `{}` | A related field's `ref`, for its names. |
| `pageSize` | `number` | `25` | A page's size: a page as long as this has more after it. |
| `watch` | `unknown` | — | Reads the newest page again whenever it changes: the record, so a write shows at once. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<section>`.
