# Activity

The app's activity ([RFC 0090](../proposals/0090-the-apps-activity.md)):
every record's history in one place, by day, newest first. It reads the
lines `#[model(history)]` keeps ([History](history.md)) across records:
who changed what, and when, filtered by who, which model, what and when.

<!-- example: activity/basic -->
```svelte
<script>
  import { Activity } from "@elyra/ui";

  const now = Math.floor(Date.now() / 1000);
  const ada = { id: "7", name: "Ada" };
  const grace = { id: "9", name: "Grace" };
  const lines = [
    { id: 9, model: "invoices", record: "2041", title: "2041", at: now - 120, user: ada, action: "updated", changes: { status: ["open", "paid"] }, batch: null, batch_size: null },
    { id: 8, model: "invoices", record: "2040", title: "2040", at: now - 3600, user: grace, action: "updated", changes: { status: ["open", "sent"] }, batch: "b1", batch_size: 3 },
    { id: 4, model: "customers", record: "12", title: "Fjord AS", at: now - 26 * 3600, user: grace, action: "deleted", changes: {}, batch: null, batch_size: null },
    { id: 3, model: "customers", record: "13", title: "Nord Bygg", at: now - 27 * 3600, user: null, action: "created", changes: {}, batch: null, batch_size: null },
  ];
  const rows = [
    { id: 6, model: "invoices", record: "2038", title: "2038" },
    { id: 7, model: "invoices", record: "2039", title: "2039" },
    { id: 8, model: "invoices", record: "2040", title: "2040" },
  ];

  const notes = [
    { id: 5, model: "invoices", record: "2041", title: "2041", at: now - 600, author: grace, body: "@[Ada](7), paid by card, so no reminder.", mentions: [ada], edited_at: null },
  ];

  // In an app, the commands: `api.activity_index`, `api.activity_comments`, `api.activity_batch`, `api.activity_users`.
  const of = async (query) =>
    query.before !== null
      ? []
      : lines.filter(
          (l) => query.models.includes(l.model) && (!query.user || l.user?.id === query.user) && (!query.actions.length || query.actions.includes(l.action)),
        );
  const comments = async (query) =>
    query.before !== null
      ? []
      : notes.filter(
          (c) => query.models.includes(c.model) && (!query.user || c.author?.id === query.user) && (!query.actions.length || query.actions.includes("commented")),
        );
  const batch = async () => rows;
  const users = async () => [ada, grace];
  const models = {
    invoices: { label: "Invoices", one: "invoice", fields: { status: "Status" } },
    customers: { label: "Customers", one: "customer" },
  };
</script>

<Activity {of} {comments} {batch} {users} {models} href={(model, id) => `#/${model}/${id}`} />
```

- **A line** says who, what and which record: "Ada changed invoice
  2041", its changes under it, the record a link (`href`). A deleted
  record reads by its title, without a link.
- **A batch** (a column set for 340 rows, a delete of many) is one line,
  "Grace changed 340 invoices", with what it set; *Show the 340* lists
  its records, fetched with `batch(id)`.
- **Filters:** *Who* (from `users()`, when given), *Which* (when there's
  more than one model), *What* and *When* (today, the last 7 or 30
  days). `bind:filter` keeps them, for a page that puts them in its URL.
- **By day:** "Today", "Yesterday", then the date; each line's time, the
  whole date and time in its tooltip.
- **Comments** ([RFC 0093](../proposals/0093-comments-everywhere.md)):
  with `comments(query)`, the comments on the models with them are among
  the lines by time, "Grace commented on invoice 2041" with the
  comment's first line under it (a mention as `@Ada`), and *What* has
  *Commented*. `activity_comments` answers it.
- *Show more* fetches the next page, `of({ ...query, before: lastId })`;
  with comments, of whichever feed's oldest is newer, so neither runs
  ahead of the other. `watch` reads the newest again when it changes.

`rata make:activity` writes the commands and an `#/activity` page over
the app's models with history ([Resources](../resources.md#the-apps-activity)).

## Accessibility

- A `<section>` named "Activity"; each day a heading, its lines an
  ordered list; the time a `<time>` with its `datetime`.
- ↑/↓ move between the feed's links and buttons; a batch's button says
  whether it's open (`aria-expanded`).

## API

### Activity

| Prop | Type | Default | Description |
|---|---|---|---|
| `of` | `(query: ActivityQuery) => Promise<Line[] \| Page<Line>>` | — | A page of lines, newest first: `activity_index`. The query has `models`, `user`, `actions`, `since`, `until` and `before`. |
| `models` | `Record<string, { label, one, many?, fields? }>` | `{}` | The models the feed shows, by their name: a filter's label, a line's word for one record and for many, and their fields' labels. |
| `batch` | `(id: string) => Promise<Line[]>` | — | A batch's lines: `activity_batch`. Without it, a batch doesn't open. |
| `comments` | `(query: ActivityQuery) => Promise<Comment[] \| Page<Comment>>` | — | A page of comments, newest first, with the same query: `activity_comments`. Without it, no comments. |
| `users` | `() => Promise<{ id, name }[]>` | — | Who wrote lines: `activity_users`. Without it, no *Who* filter. |
| `href` | `(model: string, record: string) => string` | — | A record's link. |
| `filter` (bindable) | `{ user?, model?, action?, when? }` | `{}` | The filters. `when` is `today`, `week` or `month`. |
| `pageSize` | `number` | `25` | A page's size: a page as long as this has more after it. |
| `watch` | `unknown` | — | Reads the newest page again whenever it changes. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<section>`.
