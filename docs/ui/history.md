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

## Putting a value back

With `onputback`, a change can be put back ([RFC 0091](../proposals/0091-a-value-put-back.md)):

```svelte
<History
  of={(before) => api.invoices_history(id, before)}
  onputback={(line, fields) => api.invoices_put_back(id, line.id, fields)}
  onputbackbatch={(line) => api.invoices_put_back_batch(line.batch)}
  watch={record}
/>
```

- **A change** has *Put back* (on hover and focus), a line of several
  *Put back all*; each asks first, with the value it puts back.
- **A batch** (with `onputbackbatch`) has *Put back on all 340*: each row
  goes back to its own value from before, and the rows that couldn't be
  are listed with why.
- **Only what nobody changed since:** a field changed after the line is
  left as it is, and the history says who changed it and when.
- Putting back is a change of its own: "Ada put it back", with what it
  set. A `created`, `deleted` or `restored` line has no action; the
  trash restores ([RFC 0088](table.md#the-trash)).

## Accessibility

- A `<section>` named "History", its lines an ordered list, each change a
  list item; the time a `<time>` with its `datetime`.
- Each *Put back* is named by what it does ("Put Status back to Open");
  what a putting back did is said in a `status`.

## API

### History

| Prop | Type | Default | Description |
|---|---|---|---|
| `of` | `(before: number \| null) => Promise<Line[] \| Page<Line>>` | — | The lines before the line `before`, newest first: the history command. |
| `fields` | `Record<string, string>` | `{}` | A field's label, by its key. |
| `refs` | `Record<string, Ref>` | `{}` | A related field's `ref`, for its names. |
| `pageSize` | `number` | `25` | A page's size: a page as long as this has more after it. |
| `watch` | `unknown` | — | Reads the newest page again whenever it changes: the record, so a write shows at once. |
| `onputback` | `(line: Line, fields: string[]) => Promise<PutBack>` | — | Puts a line's fields back: `{p}_put_back(id, line.id, fields)`. Without it, no *Put back*. |
| `onputbackbatch` | `(line: Line) => Promise<PutBackMany>` | — | Puts a batch's rows back: `{p}_put_back_batch(line.batch)`. |
| `comments` | `Comment[]` | `[]` | The record's comments, put among the changes by time ([Comments](comments.md)). |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<section>`.
