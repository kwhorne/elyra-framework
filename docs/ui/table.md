# Table and Pagination

A list of records: searched, sorted and paged, with rows that open. Give it
a `live.*` page, and the command does the searching and sorting and keeps
the list current. Give it a plain array, and the table does it itself.

<!-- example: table/rows -->
```svelte
<script>
  import { Badge, Table } from "@elyra/ui";

  const CUSTOMERS = [
    { id: 1, name: "Ada Lovelace", email: "ada@analytical.co", credit: 12400, status: "Active" },
    { id: 2, name: "Grace Hopper", email: "grace@cobol.dev", credit: 860, status: "Overdue" },
    { id: 3, name: "Linus Torvalds", email: "linus@kernel.org", credit: 3150, status: "Active" },
    { id: 4, name: "Margaret Hamilton", email: "margaret@apollo.space", credit: 22000, status: "Paused" },
    { id: 5, name: "Edsger Dijkstra", email: "edsger@goto.nl", credit: 0, status: "Active" },
    { id: 6, name: "Barbara Liskov", email: "barbara@clu.mit.edu", credit: 4700, status: "Active" },
  ];
  const TONE = { Active: "success", Overdue: "danger", Paused: "warning" };
  const euros = (n) => new Intl.NumberFormat("en", { style: "currency", currency: "EUR", maximumFractionDigits: 0 }).format(n);

  let query = $state({});
  let opened = $state(null);
</script>

<Table
  rows={CUSTOMERS}
  bind:query
  perPage={4}
  search
  sortable={["name", "credit"]}
  label="Customers"
  columns={["name", "email", { key: "credit", align: "end", format: euros }, "status"]}
  onrowclick={(row) => (opened = row.name)}
>
  {#snippet cell(row, column)}
    {#if column.key === "status"}
      <Badge variant={TONE[row.status]}>{row.status}</Badge>
    {:else}
      {column.format ? column.format(row[column.key], row) : row[column.key]}
    {/if}
  {/snippet}
</Table>
<p>Opened: {opened ?? "none"} · query: <code>{JSON.stringify(query)}</code></p>
```

Search, sort and the page go into `bind:query`, shown under the table.
Clicking a sortable header sorts by it, and a second click reverses the
order. The rows open with a click, or with <kbd>Enter</kbd> on the keyboard.

## Over a live query

This is what `make:resource` lists are. The index command answers a
`Page<T>`, the table writes the user's search, sort and page into `query`,
and the live query runs again with it:

```svelte
<script>
  import { navigate } from "@elyra/runtime";
  import { live } from "./bindings";
  import { Table } from "@elyra/ui";

  let query = $state({ page: 1 });
  const customers = $derived(live.customers_index(query));
</script>

<Table
  page={customers}
  bind:query
  columns={["name", "email", "country"]}
  sortable={["name", "country"]}
  search
  label="Customers"
  onrowclick={(row) => navigate(`/customers/${row.id}`)}
/>
```

`query` has `search`, `sort`, `direction` (`asc` or `desc`) and `page`. The
search is sent after the user stops typing for a moment. The command sorts
by the columns it allows, so list those in `sortable`.

`page` can be a `live.*` store, which gives `{ value, error, loading }`, or a
plain `Page`. While the first page loads, the table shows placeholder rows:

<!-- example: table/live -->
```svelte
<script>
  import { readable } from "svelte/store";
  import { Table } from "@elyra/ui";

  // What `live.customers_index(query)` gives the table: loading, then a page.
  const customers = readable({ value: undefined, error: null, loading: true }, (set) => {
    const timer = setTimeout(() => {
      const data = [
        { id: 1, name: "Ada Lovelace", email: "ada@analytical.co" },
        { id: 2, name: "Grace Hopper", email: "grace@cobol.dev" },
      ];
      set({ value: { data, total: 2, per_page: 25, current_page: 1, last_page: 1 }, error: null, loading: false });
    }, 2000);
    return () => clearTimeout(timer);
  });
</script>

<Table page={customers} columns={["name", "email"]} label="Customers" />
```

When the query fails, the table says so in a `Callout`, over the last rows it
had.

## Columns

`columns` are keys, or objects for more:

| Key | |
|---|---|
| `key` | The field in the row. |
| `label` | The header. Without one, the key reads as one: `created_at` is "Created at". |
| `sortable` | This column, whatever `sortable` on the table says. |
| `align` | `"end"` for numbers and money. |
| `width` | Its width in pixels, to start from. |
| `format` | `(value, row) => string`, for what's shown. |
| `total` | `"sum"`, `"avg"`, `"min"`, `"max"`, `"count"`, or `(rows, column) => value`: in the table's foot ([totals](#totals)). |
| `hidden` | With `choosable`, hidden until the user shows it ([choosing columns](#choosing-columns)); without, not shown. |
| `required` | With `choosable`, always shown: the column a row is known by. |
| `pin` | `true`: kept at the table's start while the rest scroll ([pinned columns](#pinned-columns)); with `choosable`, the user's choice wins. |
| `filter` | `"text"`, `"range"`, `"dates"`, `{ options: [[value, label], …] }`, `"options"` or `"ref"` (with the column's `ref`): a funnel on its header ([filters](#filters)). |
| `edit` | `"text"`, `"number"`, `"date"`, `"boolean"` or `{ options: [[value, label], …] }`: with the table's `onedit`, the cell is changed where it is ([editing in the table](#editing-in-the-table)). |
| `ref` | `{ search, find, findMany, value, label }`: the column's value is a related record's key, shown by its name and picked by searching ([a related record](#a-related-record)). |
| `create` | The same kinds: the cell's editor in the table's [new row](#a-new-row) only, as for the name a row is opened by. A column with `edit` is edited in the new row too. |

`sortable` on the table is `true` for every column, or a list of keys.

## Filters

A column's `filter` gives its header a funnel, and the list a filter by
it ([RFC 0069](../proposals/0069-filters.md)):

<!-- example: table/filters -->
```svelte
<script>
  import { Table } from "@elyra/ui";

  const INVOICES = [
    { id: 2041, customer: "Ada Lovelace", status: "open", due: "2026-11-05", amount: 12400 },
    { id: 2042, customer: "Grace Hopper", status: "paid", due: "2026-11-07", amount: 860 },
    { id: 2043, customer: "Kristen Nygaard", status: "overdue", due: "2026-10-12", amount: 3150 },
    { id: 2044, customer: "Ole-Johan Dahl", status: "open", due: "2026-11-14", amount: 22000 },
    { id: 2045, customer: "Margaret Hamilton", status: "paid", due: "2026-11-20", amount: 4700 },
  ];
  const STATUS = [["open", "Open"], ["paid", "Paid"], ["overdue", "Overdue"]];
  const named = (s) => STATUS.find(([v]) => v === s)?.[1] ?? s;

  let query = $state({});
</script>

<!-- The funnel on a header filters by it; a chip says what's on, × takes it off. -->
<Table
  rows={INVOICES}
  bind:query
  label="Invoices"
  columns={[
    { key: "customer", filter: "text" },
    { key: "status", format: named, filter: { options: STATUS } },
    { key: "due", filter: "dates" },
    { key: "amount", align: "end", filter: "range", total: "sum" },
  ]}
/>
<pre>{JSON.stringify(query.filters ?? null)}</pre>
```

| `filter` | The panel | `query.filters[key]` | A row passes when |
|---|---|---|---|
| `"text"` | a field | `"ada"` | its value contains it, ignoring case |
| `{ options: [[value, label], …] }` | a checkbox each | `["open", "overdue"]` | its value is one of them |
| `"options"` | a checkbox for each value the rows have (`rows` only) | the same | the same |
| `"range"` | from, to | `{ min, max }` | it's a number, at least `min`, at most `max` |
| `"dates"` | a day range | `{ from, to }` | its day (a date, or the date part of a time) is in it |
| `"ref"` | a search of the column's [related records](#a-related-record), and the chosen | `[1, 2]`, their keys | its key is one of them |

- **A related record** (`"ref"`, [RFC 0083](../proposals/0083-a-filter-by-a-related-record.md)):
  each pick from the search is added to the chosen, listed by name, each
  with a way out ("Remove Acme Ltd"). The chip names them ("Customer:
  Acme Ltd, Globex", and past three "… and 2 more"). Its value is the
  keys, the same shape as an options filter's, so a command's
  `filter_options` and Laravel's `elyraList` `'options'` filter by it as
  they are. A view's keys are named by the `ref`'s `find`.

- **The funnel** opens a panel under the header: <kbd>Enter</kbd> or
  *Apply* sets the filter, *Clear* takes it off, <kbd>Esc</kbd> or a click
  outside closes it as it was. The funnel is named "Filter Status", and
  "Filter Status (filtered)" while it's on.
- **A chip** over the table says each filter that's on ("Status: Open,
  Overdue", "Amount: 10,000 or more", "Due: Nov 1, 2026 – Nov 30, 2026"),
  its × takes it off, and *Clear filters* takes them all. What's shown is
  said as it changes: "3 of 5 shown".
- **`query.filters`** is where they go, with `page: 1`, as the search is.
  A `rows` table filters before it searches and sorts; a live `page`'s
  command gets them: [`make:resource`](../resources.md#its-filters) writes
  one that takes them, typed. An empty filter isn't in it; with none,
  `query.filters` is `null`.
- **The totals** ([totals](#totals)) and what's taken out
  ([taking it out](#taking-it-out)) are of the filtered rows. Filters
  aren't kept with `persist`: a list opens unfiltered.
- **On paper** there are no funnels; a chip's text is printed, so the page
  says what it was filtered by.

## Saved views

A list's question, kept by name: its filters, its search, its sort and its
columns ([RFC 0070](../proposals/0070-saved-views.md)):

<!-- example: table/views -->
```svelte
<script>
  import { Table } from "@elyra/ui";

  const INVOICES = [
    { id: 2041, customer: "Ada Lovelace", status: "open", amount: 12400 },
    { id: 2042, customer: "Grace Hopper", status: "paid", amount: 860 },
    { id: 2043, customer: "Kristen Nygaard", status: "overdue", amount: 3150 },
    { id: 2044, customer: "Ole-Johan Dahl", status: "open", amount: 22000 },
  ];
  const STATUS = [["open", "Open"], ["paid", "Paid"], ["overdue", "Overdue"]];
  const VIEWS = [
    { name: "Overdue", filters: { status: ["overdue"] } },
    { name: "Large", filters: { amount: { min: 10000 } }, sort: "amount", direction: "desc" },
  ];

  let view = $state(null);
</script>

<!-- Views: pick one, change a filter ("Large (changed)"), save your own. -->
<Table
  rows={INVOICES}
  label="Invoices"
  views={VIEWS}
  bind:view
  persist="docs-invoices-views"
  columns={[
    { key: "customer", filter: "text", sortable: true },
    { key: "status", filter: { options: STATUS } },
    { key: "amount", align: "end", filter: "range", sortable: true },
  ]}
/>
<p>View: {view ?? "All"}</p>
```

- **`views`** are the app's: `{ name, filters?, search?, sort?, direction?,
  columns? }`, `columns` being `{ hidden, order }` as with `choosable`.
  `views={[]}` is the user's own only.
- **The *Views* menu** over the table is named by the view the list is in
  ("All" without one): *All*, the app's views, the user's, each a radio
  item. Picking one sets its filters, search and sort at once (a view
  without a sort has the list's own), and its columns with `choosable`;
  the list goes to its first page.
- **A changed view says so**: when a filter, the search, the sort or a
  column has changed since, the button says "Large (changed)". The menu
  has *Save* (over a view of the user's) and *Save as new view…*; picking
  the view again goes back to it.
- **The user's own** are saved from what the list asks now (*Save view…*,
  a name), renamed and deleted from the menu, and kept under `persist`'s
  name: through the runtime's [`views`](../store.md#a-lists-saved-views), on the
  server when the app keeps them there ([below](#on-the-server-and-shared)),
  else in the settings store (`elyra-ui.table.<persist>.views`), on this
  machine. The app's can't be changed, and a user's view can't take an
  app's name ("Overdue 2"). Without `persist` there's no saving.
- **`bind:view`** is the view's name, or `null` for *All*. Set it to open
  the list in a view (from a route: `/invoices?view=Overdue`); a name
  that's neither the app's nor the user's is *All*. A list opens in
  `bind:view`'s view, not the last one used, and not on its page.
- **The widths** aren't in a view: they're the list's look, the same in
  every view.
- **To a screen reader** the table says its view ("View: Large").
- **`make:resource --view`** gives its lists the user's views, in the
  route's `?view=`.

### On the server, and shared

With a Laravel backend that keeps them (`Backend::views()` and the
package's `Route::elyraViews()`, [RFC 0076](../proposals/0076-views-on-the-server.md);
see [the backend](../backend.md#saved-views-on-the-server)), nothing
changes in the page, and:

- **The user's views follow them** to every machine they sign in on;
  offline, the last copy is used and a change waits in the outbox. The
  machine's own views are moved there the first time, unshared.
- **The team's**: the menu has *Shared* (each with who made it, said to a
  screen reader and as a tooltip) and *Mine*, under the app's. A user who
  may (`elyra.views.share`) has *Share with the team* and *Stop sharing*
  on their own view; a shared view is changed or deleted by whoever made
  it, or by a user who may share, and deleting it asks first ("The team
  loses it too").
- **Read again** as the menu opens, and when the user changes them on
  another machine (the package's broadcast on their channel).
- **A view that's gone** (deleted elsewhere) opens the list under *All*,
  and says so. A name the server refuses (one the list has) is a toast.

## Choosing columns

With `choosable`, the user picks the columns, and their order
([RFC 0068](../proposals/0068-columns-the-user-picks.md)):

<!-- example: table/columns -->
```svelte
<script>
  import { Table } from "@elyra/ui";

  const CUSTOMERS = [
    { id: 1, name: "Ada Lovelace", email: "ada@analytical.co", phone: "+47 22 00 00 01", org_number: "912 345 678", balance: 12400 },
    { id: 2, name: "Grace Hopper", email: "grace@cobol.dev", phone: "+47 22 00 00 02", org_number: "998 877 665", balance: 860 },
    { id: 3, name: "Kristen Nygaard", email: "kristen@simula.no", phone: "+47 22 00 00 03", org_number: "987 654 321", balance: 3150 },
  ];
</script>

<!-- Columns: show the org. number, hide the phone, Alt+↑/↓ to move one; or drag a header. -->
<Table
  rows={CUSTOMERS}
  label="Customers"
  choosable
  resizable
  persist="docs-customers"
  columns={[
    { key: "name", required: true },
    "email",
    "phone",
    { key: "org_number", label: "Org. no.", hidden: true },
    { key: "balance", align: "end", hidden: true, total: "sum" },
  ]}
/>
```

- **The *Columns* menu**, over the table on the right (and a right click
  on its head): a checkbox a column, to show or hide it, and *Reset
  columns* for the app's own columns, order and widths. It stays open
  while the user picks. A `required` column can't be hidden, nor the last
  one shown.
- **The order**: <kbd>Alt+↑</kbd> / <kbd>Alt+↓</kbd> on a column's item
  move it, said as it moves ("Phone moved to 2 of 5"); the arrows beside
  it do for the pointer; and a header dragged sideways goes to the place
  of the one it's over. The click that ends a drag doesn't sort.
- **`hidden: true`** starts a column hidden, the user shows it.
- **`persist`** keeps the choice with the widths, as one value in the
  settings store, and the table opens as the user left it. A column the
  app adds later is shown at its place in the app's order (unless it's
  `hidden`); one it took away is forgotten. 0.62's widths are read as they
  were.
- **The search** goes on over every column, hidden ones too. A sort by a
  column the user hid goes on, and the table says so to a screen reader
  ("Sorted by balance").
- **What's taken out** ([taking it out](#taking-it-out)) and **the
  totals** are the shown columns, in the user's order; `csv({ all: true })`
  is every column, in the app's order. Printed, the table is as the user
  sees it; in a [`Report`](report.md), as the app set it.
- **`make:resource --view`** makes its lists `choosable`, and gives each
  column a filter by its field's type.

## Pinned columns

A column's `pin: true` keeps it at the table's start while the rest
scroll sideways, so a wide row is still known by its number or its name
([RFC 0075](../proposals/0075-pinned-columns.md)):

<!-- example: table/pins -->
```svelte
<script>
  import { Button, Table } from "@elyra/ui";

  const INVOICES = [
    { id: 2041, number: "2041", customer: "Ada Lovelace", issued: "2026-10-05", due: "2026-11-05", status: "Open", amount: 12400.5, project: "Analytical engine", note: "Second instalment" },
    { id: 2042, number: "2042", customer: "Grace Hopper", issued: "2026-10-07", due: "2026-11-07", status: "Paid", amount: 860, project: "COBOL training", note: "Two days in Arlington" },
    { id: 2043, number: "2043", customer: "Kristen Nygaard", issued: "2026-10-12", due: "2026-11-12", status: "Open", amount: 3150, project: "Simula review", note: "Class and object" },
  ];
</script>

<!-- Scroll sideways: the number stays, and so does Open; the Columns menu pins others. -->
<Table
  rows={INVOICES}
  choosable
  label="Invoices"
  columns={[
    { key: "number", pin: true, width: 90 },
    { key: "customer", width: 180 },
    { key: "issued", width: 120 },
    { key: "due", width: 120 },
    { key: "status", width: 100 },
    { key: "amount", align: "end", width: 120 },
    { key: "project", width: 200 },
    { key: "note", width: 240 },
  ]}
>
  {#snippet actions(row)}
    <Button size="sm">Open</Button>
  {/snippet}
</Table>
```

- **First, and sticky**: the pinned columns go first, in their order, and
  stay where they are as the table scrolls; the selection's checkboxes are
  pinned with them. While the rest are scrolled, the last pinned column
  has a shadow at its edge.
- **The actions** stay at the end while the table is wider than its view,
  so a row's buttons are in reach; `pinActions={false}` lets them scroll.
- **The user pins** with `choosable`: the *Columns* menu has a pin beside
  each column (and <kbd>Alt</kbd>+<kbd>←</kbd> pins the focused one,
  <kbd>Alt</kbd>+<kbd>→</kbd> unpins it), and a header's menu (a right
  click, <kbd>Shift+F10</kbd>) has *Pin Customer* or *Unpin Customer*. A
  column pinned is the last of the pinned; unpinned, the first of the rest.
  *Reset columns* takes the pins back to the app's.
- **Kept**: with `persist`, beside the widths, the hidden columns and the
  order; and in a [saved view](#saved-views)'s columns.
- **At most half**: pinned columns wider than half the visible width
  don't all stay: the ones past it scroll until there's room.
- **Focus**: a cell's button or field reached by <kbd>Tab</kbd> is
  scrolled clear of the pinned columns. Grouped ([grouped rows](#grouped-rows)),
  a group's header is pinned too.
- **On paper** nothing is sticky: the columns print in their order, the
  pinned ones first.

A pinned cell has the table's background, `--elyra-table-bg` (the
window's, `--elyra-bg`, by default): set it where the table sits on a card.

## Column widths

With `resizable`, each column's header has a grip at its right edge: drag
it, or focus it and press <kbd>←</kbd> <kbd>→</kbd>. The last column (or
the actions, when there are some) takes the rest, so it has no grip. A
double click or <kbd>Enter</kbd> on a grip takes the column back to its
`width`, or to none.

<!-- example: table/widths -->
```svelte
<script>
  import { Table } from "@elyra/ui";

  const INVOICES = [
    { id: 1, number: "F-1042", customer: "Ada Lovelace AS", note: "Analytical engine, second instalment", total: "12 400 kr" },
    { id: 2, number: "F-1043", customer: "Grace Hopper Consulting", note: "COBOL training, two days in Arlington", total: "8 600 kr" },
    { id: 3, number: "F-1044", customer: "Linus Torvalds", note: "Kernel review", total: "3 150 kr" },
  ];
</script>

<!-- Drag a header's right edge, or focus it and press ← →; the note takes the rest. -->
<Table
  rows={INVOICES}
  label="Invoices"
  resizable
  persist="docs-invoices"
  columns={[{ key: "number", width: 90 }, { key: "customer", width: 200 }, { key: "total", align: "end", width: 110 }, "note"]}
/>
```

- **The first change** keeps every other column at the width it has, so
  only the one dragged moves. From then, the table lays out at the widths
  (`table-layout: fixed`), at least as wide as its box, and scrolls
  sideways when they add up to more. A cell's text that doesn't fit ends
  in "…".
- **`persist="invoices"`** keeps the widths in the app's
  [settings store](../store.md) (under `elyra-ui.table.invoices`) when the
  user lets go, or stops pressing the keys, and the table starts from them
  next time. Give each table its own key. Without the shell (in a
  browser, in the tests) there's no store, and the widths start from the
  columns' own.
- **`make:resource --view`** makes its lists `resizable`, kept under the
  resource's name.

## Cells, actions and an empty list

`cell(row, column, text)` draws a cell your way. `column` is the column
object, with `key`, `label` and `format`, and `text` what the table would
show in it. `actions(row)` adds a last column, and a
click there doesn't open the row. `empty()` replaces the empty list's
message.

<!-- example: table/actions -->
```svelte
<script>
  import { Button, Table } from "@elyra/ui";

  let customers = $state([
    { id: 1, name: "Ada Lovelace", email: "ada@analytical.co" },
    { id: 2, name: "Grace Hopper", email: "grace@cobol.dev" },
  ]);
</script>

<Table rows={customers} columns={["name", "email"]} label="Customers">
  {#snippet actions(row)}
    <Button size="sm" href="/customers/{row.id}">Open</Button>
    <Button
      size="sm"
      variant="danger"
      confirm="Delete {row.name}?"
      onclick={() => (customers = customers.filter((c) => c.id !== row.id))}
    >
      Delete
    </Button>
  {/snippet}
  {#snippet empty()}
    <p>Everyone is gone. Reload the page to bring them back.</p>
  {/snippet}
</Table>
```

## Selecting rows

`select` gives the rows checkboxes, and `bind:selected` is the keys of the
ones selected. A bar above the table says how many, with a way to clear
them and the `bulk` snippet's actions: `bulk(selected, clear)`.

<!-- example: table/select -->
```svelte
<script>
  import { Button, Table } from "@elyra/ui";

  const INVOICES = [
    { id: 2041, number: "2041", customer: "Ada Lovelace", due: "2026-11-05", amount: 12400 },
    { id: 2042, number: "2042", customer: "Grace Hopper", due: "2026-11-07", amount: 860 },
    { id: 2043, number: "2043", customer: "Kristen Nygaard", due: "2026-11-12", amount: 3150 },
    { id: 2044, number: "2044", customer: "Ole-Johan Dahl", due: "2026-11-14", amount: 22000 },
    { id: 2045, number: "2045", customer: "Margaret Hamilton", due: "2026-11-20", amount: 4700 },
  ];
  const euros = (n) => new Intl.NumberFormat("en", { style: "currency", currency: "EUR", maximumFractionDigits: 0 }).format(n);

  let selected = $state([]);
  let sent = $state([]);
</script>

<!-- `select="invoices"`: the assistant's note says which are selected too. -->
<Table
  rows={INVOICES}
  bind:selected
  select="invoices"
  perPage={4}
  label="Invoices"
  columns={["number", "customer", "due", { key: "amount", align: "end", format: euros }]}
>
  {#snippet bulk(ids, clear)}
    <Button size="sm" variant="primary" onclick={() => ((sent = ids), clear())}>Send reminders</Button>
  {/snippet}
</Table>
<p>Selected: <code>{JSON.stringify(selected)}</code> · reminded: <code>{JSON.stringify(sent)}</code></p>
```

- **Across pages and searches:** the selection is keys, not rows, so it
  stays while the user pages or searches. The header's checkbox selects or
  clears the page, and shows when only part of it is selected.
- **Rows that go:** a row a live page no longer has, on the same page and
  query, is no longer selected (deleted in another window, say). From a
  plain array, a row that's left the array is dropped.
- **Clicks:** <kbd>Shift</kbd>+click selects every row from the last one
  clicked. When the rows don't open (no `onrowclick`), a click on a row
  selects it. When they do, the click opens it and the checkbox selects it.
  A click on an input, a button or a link in a cell is theirs.
- **The assistant:** `select="invoices"` (a name, rather than `true`) also
  tells the in-app assistant what's selected, as
  [`assistant.selected("invoices", ids)`](../assistant.md#whats-selected),
  so "postpone these to Friday" needs no ids. It says nothing until
  something is selected, and clears it when the table goes. Only the keys
  go, never the rows.

### Every match

The header's checkbox selects the page. When the list has more rows than
the page, the bar then offers the rest:

> All 25 on this page are selected. **Select all 340 that match**

- **A plain array:** every row the search and filters leave, at once.
- **A paged list:** with [`every`](#every-row-of-a-paged-list), the table
  fetches every match page by page with the user's query, as *Copy table*
  does: "Selecting rows… 100 of 340", *Cancel* and <kbd>Esc</kbd>, and
  above `everyLimit` it asks first. Cancelled, or a page that fails, and
  the selection is as it was. Without `every` there's no offer: the table
  can't reach the other pages.
- **The same keys:** `selected` has all 340, and `bulk(selected, clear)`
  runs on them. They join what was selected before. The bar says "All 340
  that match are selected" while that's so; one unticked, it's a count
  again, and so after another search.
- **The rows come too:** *Copy* and <kbd>⌘C</kbd> on a selected row, and
  the foot's *Selected* line, are over every selected row the table has
  had, from any page, not only this page's.
- **A snapshot:** a row that starts to match afterwards isn't selected.
- <kbd>⌘A</kbd> on a row selects the page; again, every match.
- `selectEvery()` does what the offer does, for the app's own button; it
  resolves to the keys, or `null` if the user cancelled.
  `selectedRows()` is the selected rows the table has.
- The assistant is sent the first 1,000 keys and how many there are.

## Editing in the table

A column's `edit` and the table's `onedit` let the user change a cell
where it is, with a spreadsheet's keys ([RFC 0078](../proposals/0078-editing-in-the-table.md)).
`onedit(row, key, value)` writes it: in an app, the update command.

<!-- example: table/edit -->
```svelte
<script>
  import { Table } from "@elyra/ui";

  let invoices = $state([
    { id: 2041, customer: "Ada Lovelace", status: "open", amount: 12400, due: "2026-12-05", sent: true },
    { id: 2042, customer: "Grace Hopper", status: "paid", amount: 860, due: "2026-12-07", sent: true },
    { id: 2043, customer: "Kristen Nygaard", status: "open", amount: 3150, due: "2026-12-12", sent: false },
    { id: 2044, customer: "Ole-Johan Dahl", status: "open", amount: 22000, due: "2026-12-14", sent: false },
  ]);
  const euros = (n) => new Intl.NumberFormat("en", { style: "currency", currency: "EUR", maximumFractionDigits: 0 }).format(n ?? 0);

  // In an app, the update command: `api.invoices_update(row.id, { ...inputOf(row), [key]: value })`.
  async function onedit(row, key, value) {
    await new Promise((r) => setTimeout(r, 400));
    if (key === "amount" && value < 0) throw Object.assign(new Error("invalid"), { errors: { amount: ["Not below zero."] } });
    invoices = invoices.map((i) => (i.id === row.id ? { ...i, [key]: value } : i));
  }
</script>

<!-- A paid invoice isn't changed. -->
<Table
  rows={invoices}
  {onedit}
  editable={(row) => row.status !== "paid"}
  label="Invoices"
  columns={[
    "customer",
    { key: "status", edit: { options: [["open", "Open"], ["paid", "Paid"]] } },
    { key: "amount", align: "end", edit: "number", format: euros, total: "sum" },
    { key: "due", edit: "date" },
    { key: "sent", edit: "boolean" },
  ]}
/>
```

- **The kinds:** `"text"`, `"number"`, `"date"`, `"boolean"` and
  `{ options }`, as a filter's. `onedit` gets the column's type: text
  trimmed (empty is `null`), a number or `null`, a date as `YYYY-MM-DD`,
  the option's value, `true` or `false`.
- **`editable(row)`:** whether this row may be changed (a paid invoice, an
  ability). Its cells are shown as they are.
- **The grid:** with an editable column, the table is a `grid` and its
  cells take the focus. The arrows move between them, and
  <kbd>Home</kbd>/<kbd>End</kbd> go to the row's first and last.
  <kbd>Enter</kbd> or <kbd>F2</kbd> edits a cell, and typing starts over
  its value. While editing, <kbd>Enter</kbd> saves and goes down,
  <kbd>Tab</kbd> saves and goes to the next editable cell, and
  <kbd>Esc</kbd> leaves it as it was. <kbd>Delete</kbd> empties a cell.
  A boolean is its checkbox: <kbd>Space</kbd> or a click.
- **The mouse:** a double click edits. A click on an editable cell is the
  cell's; a click on another cell opens the row, so `onrowclick` and
  editing share a table. Focus leaving the editor saves it.
- **The write:** the cell shows the new value at once, with the dot of a
  [row not yet sent](#rows-not-yet-sent), until `onedit` resolves. The
  foot's totals over a plain array follow it; over a live page, they
  follow when the query runs again. A value that's the same isn't
  written. The value stays shown until the rows change (the live query's
  re-run, or the app's new array).
- **When it fails:** a `ValidationError` with the column's key opens the
  editor again, with what the user typed and the message under it. Any
  other failure takes the value back, and a toast says why.
- **What still works:** the selection's keys (<kbd>Space</kbd> on a cell
  that isn't a boolean, <kbd>⌘A</kbd>), <kbd>⌘C</kbd> and the menu, Quick
  Look, and <kbd>Enter</kbd> on a cell that isn't editable opens the row.
- `rata make:resource --inline` writes a list with it.

## Many cells at once

A range of cells, a block pasted from a spreadsheet, a fill down, and
<kbd>⌘Z</kbd> ([RFC 0079](../proposals/0079-many-cells-at-once.md)), in
any table that's [edited](#editing-in-the-table).
`oneditrow(row, values)` writes a row's changes in one call; without it,
`onedit` is called a cell at a time.

<!-- example: table/cells -->
```svelte
<script>
  import { Table } from "@elyra/ui";

  let products = $state([
    { id: 1, name: "Oak table", group: "furniture", price: 12400, stock: 4, sold: true },
    { id: 2, name: "Pine chair", group: "furniture", price: 860, stock: 26, sold: true },
    { id: 3, name: "Wool rug", group: "textiles", price: 3150, stock: 9, sold: false },
    { id: 4, name: "Linen cushion", group: "textiles", price: 420, stock: 40, sold: true },
    { id: 5, name: "Brass lamp", group: "lighting", price: 2200, stock: 0, sold: false },
  ]);
  const euros = (n) => new Intl.NumberFormat("en", { style: "currency", currency: "EUR", maximumFractionDigits: 0 }).format(n ?? 0);

  // In an app, the update command, once a row: `api.products_update(row.id, { ...inputOf(row), ...values })`.
  async function oneditrow(row, values) {
    await new Promise((r) => setTimeout(r, 300));
    products = products.map((p) => (p.id === row.id ? { ...p, ...values } : p));
  }
</script>

<!-- Shift+↓ marks a range, ⌘V pastes a column of prices, ⌘D fills down, ⌘Z takes it back. -->
<Table
  rows={products}
  {oneditrow}
  label="Products"
  columns={[
    "name",
    { key: "group", edit: { options: [["furniture", "Furniture"], ["textiles", "Textiles"], ["lighting", "Lighting"]] } },
    { key: "price", align: "end", edit: "number", format: euros, total: "sum" },
    { key: "stock", align: "end", edit: "number" },
    { key: "sold", label: "On sale", edit: "boolean" },
  ]}
/>
```

- **A range:** <kbd>Shift</kbd> with the arrows, <kbd>Home</kbd> or
  <kbd>End</kbd>, or a <kbd>Shift</kbd>-click, marks a block of cells from
  the cursor. <kbd>⌘C</kbd> copies its cells, <kbd>Delete</kbd> empties
  the ones that may be empty, and a move without <kbd>Shift</kbd>,
  <kbd>Esc</kbd>, or a new page, sort or filter ends it. It isn't the
  rows' selection: the checkboxes are as they were.
- **Paste:** <kbd>⌘V</kbd> on a cell puts the clipboard's block (from a
  spreadsheet, or this table) into the cells from there, right and down;
  on a range, from its first cell. One value on a range fills the range,
  and a block the range holds a whole number of times is repeated. Each
  value is read by its column's kind, as a typed one is, and also an
  option by its label, a boolean from *yes*/*no*, *true*/*false*, *1*/*0*
  or *x*, and the app's own words for yes and no. Cells that can't be
  changed are left, and lines past the page's last row aren't made; the
  table says how many.
- **All of it or none:** a value that doesn't read (text in a number
  column) writes nothing. The cursor goes to it, and the message says
  which.
- **Fill down:** <kbd>⌘D</kbd> gives a range's cells the values of its top
  row; on one cell, the value of the cell above.
- **Undo:** <kbd>⌘Z</kbd> takes back the table's last change (an edit, a
  paste, a fill, an emptied range), and <kbd>⇧⌘Z</kbd> (<kbd>Ctrl+Y</kbd>
  on Windows and Linux) does it again. A cell that isn't what the change
  left (someone else changed it, or the live query brought a new value),
  or a row that isn't in the table now, is left as it is, and said. The
  table keeps its last 50 changes while it's there. In a cell's editor,
  <kbd>⌘Z</kbd> is the input's own.
- **The write:** a row's changes are one write. Up to four rows are
  written at once, every cell shows its new value as it starts, and past
  20 rows the table shows its progress with *Cancel* (and <kbd>Esc</kbd>):
  the rows not yet sent aren't, and those written stay. A row that fails
  has its values taken back and its cells marked with the message; the
  cursor goes to the first, and a toast says how many.
- **An app's own menu:** `undo()`, `redo()`, `canUndo()` and `canRedo()`,
  for *Undo* and *Redo* items the app enables from them
  ([menus that change](../menu.md)). An Edit menu with the system's
  *Undo* keeps it: the grid takes <kbd>⌘Z</kbd> while it has the focus.
- `rata make:resource --inline` writes `oneditrow`, so a pasted row is one
  update.

## A value for the selected rows

In a table that's [edited](#editing-in-the-table) and has `select`, the
selection bar has *Set*: a column, its value, and every selected row has
it ([RFC 0080](../proposals/0080-a-value-for-the-selected.md)). Nothing
more for the app to write: the columns' `edit`, `editable(row)` and its
`oneditrow` (or `onedit`) are what it uses.

<!-- example: table/set -->
```svelte
<script>
  import { Table } from "@elyra/ui";

  let invoices = $state(
    ["Ada Lovelace", "Grace Hopper", "Kristen Nygaard", "Ole-Johan Dahl", "Margaret Hamilton", "Edsger Dijkstra", "Barbara Liskov"].map((customer, i) => ({
      id: 2041 + i,
      customer,
      status: i % 3 === 0 ? "paid" : "overdue",
      reminded: false,
      owner: "",
    })),
  );
  let selected = $state([]);

  // In an app, the update command, once a row: `api.invoices_update(row.id, { ...inputOf(row), ...values })`.
  async function oneditrow(row, values) {
    await new Promise((r) => setTimeout(r, 200));
    invoices = invoices.map((i) => (i.id === row.id ? { ...i, ...values } : i));
  }
</script>

<!-- Select a few, then Set ▾ in the bar: a column, its value, and every selected row has it. -->
<Table
  rows={invoices}
  {oneditrow}
  select
  bind:selected
  perPage={5}
  label="Invoices"
  columns={[
    "customer",
    { key: "status", edit: { options: [["overdue", "Overdue"], ["paid", "Paid"]] } },
    { key: "reminded", edit: "boolean" },
    { key: "owner", edit: "text" },
  ]}
/>
```

- ***Set*:** its menu has each column with `edit`, shown or hidden, that a
  selected row may change. Picking one opens a panel under the bar with
  the column's editor, and *Set for 12 rows* (or <kbd>Enter</kbd>) writes
  it; <kbd>Esc</kbd> closes it. A value that doesn't read is said under
  the editor.
- **From a cell:** in the editor of a selected row, <kbd>⌘Enter</kbd>
  (<kbd>Ctrl+Enter</kbd>) saves the value into that column for every
  selected row. On a selected row's boolean, <kbd>⌘Enter</kbd> (or
  <kbd>Ctrl+Space</kbd>) gives every selected row the cell's new value.
  On a row that isn't selected, it's <kbd>Enter</kbd>.
- **Past the page:** when some selected rows aren't on the page (other
  pages, or [every match](#every-match)), the user confirms first: "Set
  Status to Paid for 340 rows? 315 of them aren't on this page." A
  selection on the page is set at once.
- **The write** is [many cells at once](#many-cells-at-once)'s: a row at a
  time, four at once, progress with *Cancel* past 20, a failed row taken
  back and marked. Rows that can't be changed, and over a live page
  selected keys the table never had a row for, are left and said. The
  selection stays.
- **The rows off the page** are written as the table has them (as RFC
  0077 fetched them), with the column's new value; an update that takes
  the whole input sends their other fields as fetched. The selection's
  kept rows follow, so *Copy* and the foot's *Selected* line do.
- **Undo:** the set is one step for <kbd>⌘Z</kbd>, the rows off the page
  too. On the page, a cell someone else changed since is left.
- **Thousands at once:** with `onsetmany(ids, values)` (an
  `_update_many` command), a set of more than one row is one call for
  500 keys at a time instead of a write a row
  ([RFC 0084](../proposals/0084-one-write-for-many-rows.md)), with the
  same progress and *Cancel* between calls. A key in its answer's
  `failed` (`{ failed: { [id]: message } }`) is taken back and marked;
  a call that throws fails its chunk, with the column's message on each
  row, or says why and stops. Its undo is a call for each value before.
  A paste, a fill and an edit are still a row at a time.

## Many rows deleted

With `ondeletemany(ids)`, the selection bar has *Delete*
([RFC 0087](../proposals/0087-many-rows-deleted.md)): asked once ("Delete
340 rows? This can't be undone." — with `softDeletes`, "They can be
restored."), then sent 500 keys a call, with the progress and *Cancel*
past 20 rows.

```svelte
<Table page={list} bind:query select every={(q) => api.invoices_index(q)}
  ondeletemany={(ids) => api.invoices_destroy_many(ids)} deletable={(row) => row.status === "draft"} />
```

- **`deletable(row)`:** a row it says no to isn't sent, and is counted in
  the question ("1 can't be deleted.").
- **After:** the deleted rows leave the view and the selection at once; a
  key in the answer's `failed` (`{ failed: { [id]: message } }`) stays
  selected, and a toast says how many and why. A call that throws stops
  the rest.
- **No undo:** a delete isn't a step for ⌘Z.

## The trash

For a list whose rows are deleted softly, `trash` (or `onrestoremany`)
gives the Views menu *Trash* ([RFC 0088](../proposals/0088-the-trash.md)):
`query.trashed = "only"`, the deleted rows, with when (*Deleted*).

```svelte
<Table page={list} bind:query select softDeletes
  ondeletemany={(ids) => api.invoices_destroy_many(ids)}
  onrestoremany={(ids) => api.invoices_restore_many(ids)} />
```

- **In the trash** the table is read-only (no grid, no new row), a callout
  says what it is, and the selection bar has *Restore*: without a
  question, 500 keys a call; the restored leave the trash.
- **Another view, or *All*,** leaves it. A plain array's table keeps the
  rows with `deleted_at` in the trash and the rest out of it.
- **A delete is undone:** with `onrestoremany`, the selection's *Delete*
  is a step for ⌘Z (the rows restored) and ⇧⌘Z (deleted again); its
  toast says so.

## A new row

With `oncreate`, an edited table has an empty row at its end, typed into
with the grid's keys, and made when the focus leaves it
([RFC 0081](../proposals/0081-a-new-row-in-the-table.md)).
`oncreate(values)` makes it: in an app, the store command, resolving to
the row made.

<!-- example: table/new -->
```svelte
<script>
  import { Table } from "@elyra/ui";

  let products = $state([
    { id: 1, name: "Oak table", price: 12400, stock: 4 },
    { id: 2, name: "Pine chair", price: 860, stock: 26 },
  ]);
  let next = 3;

  // In an app, the commands: `api.products_store(...)`, `api.products_update(...)`, `api.products_destroy(...)`.
  async function oncreate(values) {
    await new Promise((r) => setTimeout(r, 300));
    if (!values.name) throw Object.assign(new Error("invalid"), { errors: { name: ["A product needs a name."] } });
    const row = { id: next++, price: null, stock: 0, ...values };
    products = [...products, row];
    return row;
  }
  async function oneditrow(row, values) {
    products = products.map((p) => (p.id === row.id ? { ...p, ...values } : p));
  }
  async function ondelete(row) {
    products = products.filter((p) => p.id !== row.id);
  }
</script>

<!-- Type in the last row, or paste lines from a spreadsheet there; ⌘Z takes them back. -->
<Table
  rows={products}
  {oncreate}
  {oneditrow}
  {ondelete}
  newLabel="New product…"
  label="Products"
  columns={[
    { key: "name", create: "text" },
    { key: "price", align: "end", edit: "number" },
    { key: "stock", align: "end", edit: "number" },
  ]}
/>
```

- **Its cells** are the columns with `create` or `edit`, by those kinds;
  a column's `create` is for the new row only. Its first cell says
  `newLabel` ("New product…") until it has a value.
- **The keys:** <kbd>↓</kbd> from the last row goes to it, and the grid's
  keys edit its cells. In it, <kbd>Enter</kbd> saves a cell and goes on
  to the next, as <kbd>Tab</kbd> does. <kbd>⌘Enter</kbd> makes the row at
  once, and <kbd>Esc</kbd> drops what was typed.
- **Made** when the focus leaves the row with something typed in it (a
  click elsewhere, <kbd>↑</kbd>), not when the window loses the focus.
  While it's made, it has the pending dot; then it's empty for the next.
- **Where it goes:** a row made over a live page stays at the end, marked
  *Added*, until the page, sort or filters change, so it doesn't jump away
  or vanish. A plain array's goes where the app's array puts it.
- **Its defaults:** an options filter with one value (made in *Open*, it's
  open), the group the focus was in, and the app's `newRow` (an object,
  or `(query) => values`), shown in its cells before anything is typed.
- **When it fails:** a `ValidationError` keeps what was typed, opens the
  editor on the first field with its message and marks the others; a
  field with no cell is said in a toast, as any other failure is.
- **Paste:** on the new row, a block from a spreadsheet is a row a line,
  read by the columns from the cursor, all or none as a
  [paste](#many-cells-at-once) is. Past 20 lines the user confirms; the
  rows are made in order, with progress and *Cancel*. A line that fails
  is the new row's again, with its message, and the toast says how many.
- **Undo:** with `ondelete(row)`, <kbd>⌘Z</kbd> removes the rows just made
  (asked first past one), and <kbd>⇧⌘Z</kbd> makes them again. Without
  it, making a row isn't a step.
- `creatable={false}` takes the new row away, for a user who may not make
  rows. `rata make:resource --inline` writes it, through `{plural}_store`
  and `{plural}_destroy`.

## A related record

A column whose value is another record's key (an invoice's customer) has
a `ref`: how to find that record. The table shows its name, and with
`edit: "ref"` the cell picks one by searching
([RFC 0082](../proposals/0082-a-related-record-in-a-cell.md)).

<!-- example: table/ref -->
```svelte
<script>
  import { Table } from "@elyra/ui";

  const customers = [
    { id: 1, name: "Ada Lovelace" },
    { id: 2, name: "Grace Hopper" },
    { id: 3, name: "Kristen Nygaard" },
    { id: 4, name: "Ole-Johan Dahl" },
  ];
  let invoices = $state([
    { id: 2041, number: "2041", customer_id: 1, amount: 12400 },
    { id: 2042, number: "2042", customer_id: 2, amount: 860 },
    { id: 2043, number: "2043", customer_id: 1, amount: 3150 },
  ]);

  // In an app, the customers' commands: `api.customers_index(...)` and `api.customers_show(id)`.
  const customer = {
    search: async (term) => customers.filter((c) => c.name.toLowerCase().includes(term.toLowerCase())),
    find: async (id) => customers.find((c) => c.id === id),
  };
  async function oneditrow(row, values) {
    invoices = invoices.map((i) => (i.id === row.id ? { ...i, ...values } : i));
  }
</script>

<!-- The customer is a key in the row, shown by name: Enter searches, and a name pasted is found. -->
<Table
  rows={invoices}
  {oneditrow}
  label="Invoices"
  columns={[
    "number",
    { key: "customer_id", label: "Customer", ref: customer, edit: "ref" },
    { key: "amount", align: "end", edit: "number" },
  ]}
/>
```

- **`ref`:** `search(term)` lists records (an index command, a `Page` or
  a list), `find(id)` gets one (a show command), `value` is the key's
  field (`"id"`) and `label` the name's (`"name"`, or `(record) =>
  name`). With `findMany(ids)`, the names on a page are one call.
- **Shown by name:** the table finds each key's name once, at most six at
  a time, and keeps it for every page. Until it's there, and for a key
  that isn't found, the cell shows the key. *Copy*, the CSV, and a plain
  array's search and sort use the name; a `format` or a `cell` still
  wins, and a `cell` gets the name as its third argument.
- **Edited:** `edit: "ref"` (or `create: "ref"` in the
  [new row](#a-new-row)) makes the cell's editor a `Combobox` over
  `search`. A pick writes the key, and the name shows at once;
  emptying it writes `null`, <kbd>Esc</kbd> leaves it.
- **Pasted:** a name is looked up by `search`, and the one record with
  exactly that name is taken (a key, as the table copies it, too). None,
  or more than one, and nothing is written: "Customer: more than one Acme
  Ltd found". Each name is looked up once. *Set* on the selection and the
  new row pick with the same search.
- `rata make:resource` writes `ref` for a parent that has a resource, and
  `edit: "ref"` with `--inline`.

## Rows not yet sent

A write made with `.optimistic()` ([RFC 0039](../proposals/0039-optimistic-writes.md))
shows in the list at once, before the server has it. `pending` marks those
rows with a small dot at the start, "Not sent yet" to a screen reader and as
a tooltip, until the server confirms it, or the change is taken back:

```svelte
<script>
  import { pending } from "@elyra/runtime";
</script>

<Table page={customers} bind:query columns={["name", "email"]} pending={$pending.customers} />
```

`pending` is a list of the rows' keys (`key`, `id` by default); a number
and the same number as a string match.

## Quick Look

`preview` gives each row a route to show in Quick Look
([RFC 0041](../proposals/0041-quick-look.md)): <kbd>Space</kbd> on a row
shows it in a window beside this one, the list keeps the keyboard, and
<kbd>↓</kbd> <kbd>↑</kbd> move it to the next row and the one before.
<kbd>Space</kbd> closes it, as does <kbd>Esc</kbd> wherever the focus is
in the window (the search box, a row's checkbox), but in a dialog or menu
that <kbd>Esc</kbd> is for; and <kbd>Enter</kbd> opens
the row, as `onrowclick` says. With `select`, <kbd>Space</kbd> selects, so
<kbd>⌘Y</kbd> (<kbd>Ctrl+Y</kbd>) shows it.

```svelte
<Table
  page={customers}
  bind:query
  columns={["name", "email"]}
  onrowclick={(c) => navigate(`/customers/${c.id}`)}
  preview={(c) => `/customers/${c.id}`}
/>
```

The window is read-only: only the app's live commands run in it, and
`can` says no to what only writers need, so the detail view's Edit and
Delete buttons hide. See [windows](../windows.md#quick-look).
`make:resource --view` writes `preview` on its lists.

## Totals

A column's `total` is in the table's foot, under it
([RFC 0067](../proposals/0067-totals.md)):

```svelte
<Table
  rows={lines}
  columns={[
    "item",
    { key: "qty", align: "end", total: "sum" },
    { key: "amount", align: "end", format: kr, total: "sum" },
    { key: "note", total: "count" },
  ]}
/>
```

- **`"sum"`, `"avg"`, `"min"`, `"max"`** are over the column's numbers; a
  gap, `null` or text is left out. A sum has its values' decimals, so
  `0.1 + 0.2` is `0.3`. **`"count"`** is how many rows have a value.
  **A function** is given the rows and the column, for anything else (a
  weighted mean, `qty * price` without a column of its own).
- **Shown** by the column's `format` (given the total, and a row that has
  only it), aligned as the column is; a count is a number of rows, in the
  locale's digits. The first column says "Total", or, when it has a total
  of its own, "Total: 15".
- **Over what**: from `rows`, every row as searched, not only the page;
  from a live `page`, the server's when the page has `totals` (`{ amount:
  128400 }`, by key), else the page's own rows, said as "This page".
- **Selected rows** get a line of their own, "Selected (3)", while any are.
- **On paper** the foot is printed once, after the last row (not at the
  foot of every page), without the selection's line; in a
  [`Report`](report.md), a split table's foot goes with its last part.
- **Taken out**: *Copy table*, `copy()`, `csv()` and `save()` end with the
  foot's first line, its numbers plain; a copied row doesn't have it.

## Grouped rows

`group` puts the rows in groups of a column's value, each under a header
with its count and the group's totals
([RFC 0074](../proposals/0074-grouped-rows.md)):

<!-- example: table/groups -->
```svelte
<script>
  import { Table } from "@elyra/ui";

  const INVOICES = [
    { id: 2041, number: "2041", customer: "Ada Lovelace", status: "Open", amount: 12400.5 },
    { id: 2042, number: "2042", customer: "Grace Hopper", status: "Paid", amount: 860 },
    { id: 2043, number: "2043", customer: "Ada Lovelace", status: "Paid", amount: 3150 },
    { id: 2044, number: "2044", customer: "Kristen Nygaard", status: "Open", amount: 22000 },
    { id: 2045, number: "2045", customer: "Grace Hopper", status: "Open", amount: 1200 },
  ];
  const euros = (n) => new Intl.NumberFormat("en", { style: "currency", currency: "EUR" }).format(n);
</script>

<!-- A header folds its group (Alt-click: every group); right-click a header to group by it. -->
<Table
  rows={INVOICES}
  group="customer"
  groupable={["customer", "status"]}
  label="Invoices"
  columns={["number", "customer", "status", { key: "amount", align: "end", format: euros, total: "sum" }]}
/>
```

- **The order**: by the group's value first (ascending, or the sort's
  direction when the sort is the group's column), then the table's sort
  within each group. A row without a value is in "(None)", last.
- **The header** has the group's name (the value as the column's `format`
  shows it), its count ("2 rows"; `labels.groupCount` says "2 invoices"),
  and, under each column with a `total`, the group's. The foot stays every
  row's.
- **Folding**: a click on a header, or <kbd>←</kbd>/<kbd>→</kbd> on it,
  folds and unfolds its group; <kbd>Alt</kbd> with it does every group.
  With `persist`, the folded groups are kept, per column grouped by. On
  paper every group is unfolded.
- **The keys**: <kbd>↑</kbd>/<kbd>↓</kbd> go through the headers and the
  rows; <kbd>←</kbd> on a row goes to its group's header.
- **The user's grouping**: with `groupable` (`true`, or the keys; or a
  column's own `groupable: true`), a header's menu (a right click, or
  <kbd>Shift+F10</kbd> on it) has *Group by Customer*, and the grouped
  column's *Don't group*. It's `query.group`, which wins over `group`, and a
  [saved view](#saved-views) keeps it.
- **Selected**: with `select`, a group's header has a checkbox for its
  rows on the page.
- **Taken out**: the CSV and *Copy table* are the rows, in the grouped
  order, without the groups' lines, so a spreadsheet's sums stay right.

### Over a paged list

`query.group` goes to the list's command with the search and the filters.
The command orders by it first, so a group's rows are together across
pages, and answers each group's whole in the page's `groups`, by the value
as text:

```json
{ "data": [], "total": 340, "groups": { "Ada Lovelace": { "count": 7, "totals": { "amount": 18200.5 } } } }
```

A group cut by the page still says its whole: "Ada Lovelace · 7 rows",
two of them on this page. Without `groups`, a header says the page's own,
"(this page)". `make:resource`'s index commands and the Laravel package's
`elyraList` answer them ([groups in a resource](../resources.md)).

## Taking it out

A table's rows go to a spreadsheet, an email or a file
([RFC 0066](../proposals/0066-taking-a-table-out.md)):

- **The menu**: a right click on the table (or <kbd>Shift+F10</kbd>, the
  Menu key, on a row) has *Copy row* (or *Copy 3 rows*, the selected ones,
  when the row is one of them), *Copy table* and, in the shell, *Save as
  CSV…*. A right click in a field of a cell's own keeps the browser's menu.
- **<kbd>⌘C</kbd> / <kbd>Ctrl+C</kbd>** on a focused row copies it, or the
  selected rows; not while text is selected in the page, which copies the
  text.
- **Copied** is tab-separated text: it pastes into Excel, Numbers and Sheets
  as cells, and into an email as lines. Rows go without the head (so they
  land under the user's own), the table with it.
- **Saved** is CSV in the app's locale (`;` where the decimal sign is a
  comma), the `label` as its first line, named by the label and the date:
  `Invoices 2026-11-28.csv`. The same CSV a chart saves.

<!-- example: table/out -->
```svelte
<script>
  import { Button, Table } from "@elyra/ui";

  const INVOICES = [
    { id: 2041, number: "2041", customer: "Ada Lovelace", due: "2026-11-05", amount: 12400.5 },
    { id: 2042, number: "2042", customer: "Grace Hopper", due: "2026-11-07", amount: 860 },
    { id: 2043, number: "2043", customer: "Kristen Nygaard", due: "2026-11-12", amount: 3150 },
  ];
  const euros = (n) => new Intl.NumberFormat("en", { style: "currency", currency: "EUR" }).format(n);

  let table = $state();
  let selected = $state([]);
</script>

<!-- Right-click a row, or ⌘C on one: the amounts go as 12400.5, not €12,400.50. -->
<Table
  bind:this={table}
  rows={INVOICES}
  bind:selected
  select
  label="Invoices"
  columns={["number", "customer", "due", { key: "amount", align: "end", format: euros }]}
/>
<Button onclick={() => table.save()}>Save as CSV…</Button>
```

What's taken:

- **The rows**: from `rows`, every one, as searched and sorted, not only
  the page; from a live `page`, the page that's loaded, or with `every`,
  every row the query matches ([every row](#every-row-of-a-paged-list)).
  The selected rows from `rows` are taken from every page.
- **The columns**: the table's, in its order, with their labels; not the
  selection's or the actions'.
- **A value** is the row's own, not what a `cell` snippet draws: a number
  plain, in the locale's decimal sign and without grouping (`12400,5` in
  Norwegian), so a spreadsheet sums it; a date (`2026-11-05`) as it is;
  anything else through the column's `format`, or as text.

For an app's own buttons, the table has `csv()` (the CSV as text; `csv({
all: true })` with the columns the user hid),
`copy(rows?)` (the rows given, or the table) and `save()` (the path
written, or `null` if the user cancelled), through `bind:this`.
`exportable={false}` takes the menu and <kbd>⌘C</kbd> away.

### Every row of a paged list

A live `page` is one page of the list; *Copy table* and *Save as CSV…* of
"the overdue invoices for Q3" should be all of them, not 25 of 340.
`every` is how the table asks for the rest
([RFC 0073](../proposals/0073-every-row-out.md)): the list's command,
called with a query, through `api`. `make:resource`'s lists pass it.

```svelte
<script>
  import { api, live } from "./bindings";
  import { Table } from "@elyra/ui";

  let query = $state({ page: 1 });
  const invoices = $derived(live.invoices_index(query));
</script>

<Table
  page={invoices}
  bind:query
  every={(q) => api.invoices_index(q)}
  columns={["number", "customer", "due", "amount"]}
  label="Invoices"
/>
```

- **The user's query**, as it stands: the search, the filters and the
  sort, from page 1, 100 rows a page (the most `make:resource`'s commands
  and the Laravel package's `elyraList` answer; a server that answers
  fewer is followed). The rows come in order; a row already taken (the
  list changed between two pages) is dropped by its `key`.
- **The menu says how many**: *Copy all 340 rows*, *Save 340 rows as
  CSV…*, from the page's `total`. *Copy* of a row or the selected rows is
  what's on the page.
- **Progress and a way out**: while it fetches, the table shows "Fetching
  rows… 100 of 340" with *Cancel*; <kbd>Esc</kbd> in the table stops it
  too. Nothing is copied or saved if it's cancelled, and a page that fails
  is the same toast as any export's.
- **A large list asks first**: above `everyLimit` rows (10,000) the user
  confirms. `Infinity` never asks.
- **Totals**: the foot's line is the page's `totals`, already over every
  match (RFC 0071), so the CSV's last line is the same.

With one page, or without `every`, nothing is fetched. For an app's own
export (an XLSX, a report), `allRows()` gives the rows and `csvAll()` the
CSV, both fetched the same way; they reject with an `AbortError` if the
user cancels. `csv()` stays the page's, as it's synchronous.

Paging by offset over a list that changes while it's fetched can miss a
row. An export that must be exact, to the row, is one the server writes:
a command of the app's.

## Its words

`labels` translates what the table says:

```svelte
<Table
  rows={customers}
  columns={["name"]}
  labels={{
    search: "Søk…",
    failed: "Klarte ikke å hente listen",
    empty: "Ingenting her ennå",
    noMatch: (term) => `Ingen treff for «${term}»`,
    total: (n) => `${n} i alt`,
    previous: "Forrige",
    next: "Neste",
    page: (n) => `Side ${n}`,
    selected: (n) => `${n} valgt`,
    clear: "Fjern valg",
    selectAll: "Velg alle på siden",
    selectRow: (row) => `Velg ${row.name}`,
    resize: (label) => `Endre bredden på ${label}`,
    pending: "Ikke sendt ennå",
    copy: (n) => (n === 1 ? "Kopier raden" : `Kopier ${n} rader`),
    copyTable: "Kopier tabellen",
    saveCsv: "Lagre som CSV…",
    copied: "Kopiert",
    exportFailed: (message) => `Kunne ikke kopiere eller lagre tabellen: ${message}`,
    totalRow: "Sum",
    pageTotal: "Denne siden",
    selectedTotal: (n) => `Valgt (${n})`,
    columns: "Kolonner",
    resetColumns: "Tilbakestill kolonnene",
    moveUp: "Flytt opp",
    moveDown: "Flytt ned",
    moved: (column, at, count) => `${column} flyttet til ${at} av ${count}`,
    sortedBy: (column) => `Sortert etter ${column}`,
    filter: (column) => `Filtrer ${column}`,
    filtered: (column) => `Filtrer ${column} (filtrert)`,
    filters: "Filtre",
    apply: "Bruk",
    clearFilter: "Tøm",
    removeFilter: (filter) => `Fjern ${filter}`,
    clearFilters: "Fjern filtrene",
    from: "Fra",
    to: "Til",
    atLeast: (value) => `${value} eller mer`,
    atMost: (value) => `${value} eller mindre`,
    between: (min, max) => `${min} – ${max}`,
    shown: (count, total) => `${count} av ${total} vist`,
    views: "Visninger",
    allRows: "Alle",
    saveView: "Lagre visning…",
    saveViewAgain: "Lagre",
    saveAsNew: "Lagre som ny visning…",
    renameView: "Gi visningen nytt navn…",
    deleteView: "Slett visningen",
    viewName: "Gi visningen et navn",
    changed: (view) => `${view} (endret)`,
    viewIs: (view) => `Visning: ${view}`,
    copyAll: (n) => `Kopier alle ${n} rader`,
    saveAll: (n) => `Lagre ${n} rader som CSV…`,
    fetching: (taken, total) => `Henter rader… ${taken} av ${total}`,
    fetchingLabel: "Henter alle radene",
    fetched: (n) => `${n} rader hentet`,
    fetchCancelled: "Sluttet å hente radene",
    fetchBusy: "Radene hentes fortsatt",
    fetchMany: (n) => `Hente ${n} rader? Det kan ta litt tid.`,
    fetchOk: "Hent dem",
    allOnPage: (n) => `Alle ${n} på denne siden er valgt.`,
    selectEveryMatch: (n) => `Velg alle ${n} treff`,
    everyMatchSelected: (n) => `Alle ${n} treff er valgt`,
    selecting: (taken, total) => `Velger rader… ${taken} av ${total}`,
    selectingLabel: "Velger alle treff",
    selectFailed: (message) => `Kunne ikke velge alle treff: ${message}`,
    editCell: (column, row) => `${column} for ${row}`,
    saveFailed: (column, message) => `Kunne ikke lagre ${column}: ${message}`,
    notANumber: "Ikke et tall",
    notADate: "Ikke en dato",
    notAnOption: "Ikke et av valgene",
    emptied: (column) => `${column} tømt`,
    rangeSize: (rows, columns) => `${rows * columns} celler valgt (${rows} × ${columns})`,
    pasted: (n) => (n === 1 ? "Limte inn 1 celle." : `Limte inn ${n} celler.`),
    cantChange: (n) => `${n} kan ikke endres.`,
    didntFit: (n) => (n === 1 ? "1 rad fikk ikke plass." : `${n} rader fikk ikke plass.`),
    pasteRefused: (row, column, why) => `Ingenting limt inn. ${row}, ${column}: ${why}.`,
    notYesNo: "Ikke ja eller nei",
    yes: "Ja",
    no: "Nei",
    filled: (n) => (n === 1 ? "Fylte 1 celle." : `Fylte ${n} celler.`),
    emptiedCells: (n) => (n === 1 ? "Tømte 1 celle." : `Tømte ${n} celler.`),
    saving: (done, total) => `Lagrer rader… ${done} av ${total}`,
    savingLabel: "Lagrer endringene",
    savedSome: (failed, total) => `Kunne ikke lagre ${failed} av ${total} rader.`,
    undid: (n) => (n === 1 ? "Angret 1 celle." : `Angret ${n} celler.`),
    redid: (n) => (n === 1 ? "Gjorde om 1 celle." : `Gjorde om ${n} celler.`),
    changedSince: (n) => (n === 1 ? "1 er endret siden, og står som den er." : `${n} er endret siden, og står som de er.`),
    nothingToUndo: "Ingenting å angre",
    nothingToRedo: "Ingenting å gjøre om",
    set: "Sett",
    setColumn: (column) => `Sett ${column}`,
    setFor: (n) => (n === 1 ? "Sett for 1 rad" : `Sett for ${n} rader`),
    setConfirm: (column, value, n, off) => `Sette ${column} til ${value} for ${n} rader? ${off} av dem er ikke på denne siden.`,
    setDone: (column, n) => (n === 1 ? `Satte ${column} for 1 rad.` : `Satte ${column} for ${n} rader.`),
    notLoaded: (n) => (n === 1 ? "1 valgt rad er ikke lastet." : `${n} valgte rader er ikke lastet.`),
    emptyValue: "(tom)",
    newRow: "Ny rad…",
    addedMark: "Lagt til",
    addedRows: (n) => (n === 1 ? "La til 1 rad." : `La til ${n} rader.`),
    addRows: (n) => `Legge til ${n} rader?`,
    add: "Legg til",
    addedSome: (n, failed) => `La til ${n} rader. ${failed} kunne ikke legges til.`,
    adding: (done, total) => `Legger til rader… ${done} av ${total}`,
    addingLabel: "Legger til radene",
    removeAdded: (n) => `Fjerne de ${n} radene som nettopp ble lagt til?`,
    remove: "Fjern",
    removed: (n) => (n === 1 ? "Fjernet 1 rad." : `Fjernet ${n} rader.`),
    notAdded: (message) => `Kunne ikke legge til raden: ${message}`,
    notRemoved: (message) => `Kunne ikke fjerne raden: ${message}`,
    line: (n) => `Linje ${n}`,
    draftDropped: "Den nye raden er tømt",
    refNotFound: (name) => `fant ingen ${name}`,
    refMany: (name) => `fant flere enn én ${name}`,
    addFilterValue: (column) => `Finn ${column}`,
    removeFilterValue: (name) => `Fjern ${name}`,
    chipMore: (first, n) => `${first} og ${n} til`,
    cancel: "Avbryt",
    groupBy: (column) => `Grupper etter ${column}`,
    ungroup: "Ikke grupper",
    groupedBy: (column) => `Gruppert etter ${column}`,
    ungrouped: "Ikke gruppert",
    groupCount: (n) => (n === 1 ? "1 faktura" : `${n} fakturaer`),
    thisPage: "(denne siden)",
    noGroup: "(Ingen)",
    selectGroup: (group) => `Velg ${group}`,
    folded: (group) => `${group} lukket`,
    unfolded: (group) => `${group} åpnet`,
    allFolded: "Alle gruppene lukket",
    allUnfolded: "Alle gruppene åpnet",
    pin: (column) => `Fest ${column}`,
    unpin: (column) => `Løsne ${column}`,
    pinned: (column) => `${column} festet`,
    unpinned: (column) => `${column} løsnet`,
    isPinned: "festet",
    sharedViews: "Delte",
    myViews: "Mine",
    sharedBy: (owner) => `Delt av ${owner}`,
    shareView: "Del med teamet",
    unshareView: "Slutt å dele",
    viewShared: (view) => `${view} delt med teamet`,
    viewUnshared: (view) => `${view} er ikke lenger delt`,
    deleteSharedView: (view) => `Slette ${view}? Teamet mister den også.`,
    viewFailed: (message) => `Kunne ikke lagre visningen: ${message}`,
    viewGone: (view) => `${view} finnes ikke lenger`,
  }}
/>
```

`make:resource --view` writes them in the app's language.

## Pagination

The pager on its own: Previous, Next, the first and the last page, and the
pages around the current one. It shows nothing when there's only one page.

<!-- example: table/pagination -->
```svelte
<script>
  import { Pagination } from "@elyra/ui";

  let page = $state(4);
</script>

<Pagination bind:page lastPage={12} label="Invoices" />
<span>Page {page} of 12</span>
```

## Keyboard

| Key | |
|---|---|
| <kbd>Tab</kbd> | Through the search box, the sortable headers, the rows that open, the actions and the pager. |
| <kbd>↓</kbd> <kbd>↑</kbd> | On a row that opens, or with `select`: the next row, the previous row. |
| <kbd>Enter</kbd>, <kbd>Space</kbd> | On a row: opens it. On a header: sorts by it. With `preview`, <kbd>Space</kbd> shows the row in Quick Look instead, and closes it. |
| <kbd>⌘Y</kbd> / <kbd>Ctrl+Y</kbd> | With `preview` and `select`: Quick Look. |
| <kbd>Space</kbd> | With `select`: selects the row, or unselects it. <kbd>Shift</kbd>+<kbd>Space</kbd> selects from the last one. |
| <kbd>⌘A</kbd> / <kbd>Ctrl+A</kbd> | With `select`, on a row: selects the page; pressed again, every match ([every match](#every-match)). |
| <kbd>⌘C</kbd> / <kbd>Ctrl+C</kbd> | On a row: copies it, or the selected rows ([taking it out](#taking-it-out)). |
| <kbd>Shift+F10</kbd>, Menu | On a row: the menu to copy or save. |
| <kbd>Alt+↑</kbd> <kbd>Alt+↓</kbd> | In the *Columns* menu, on a column: moves it. |
| <kbd>Enter</kbd> | In a filter's panel: applies it. <kbd>Esc</kbd> closes it as it was. |
| <kbd>Esc</kbd> | With Quick Look open: closes it, wherever the focus is in the window. With `select`, on a row: clears the selection. |
| <kbd>←</kbd> <kbd>→</kbd> | With `resizable`, on a grip: the column 16 px narrower or wider (64 with <kbd>Shift</kbd>). |
| <kbd>Home</kbd> | On a grip: the column as narrow as it goes (48 px). |
| <kbd>←</kbd> <kbd>→</kbd> <kbd>↑</kbd> <kbd>↓</kbd>, <kbd>Home</kbd>, <kbd>End</kbd> | In a table that's edited: the next cell, the row's first or last ([editing in the table](#editing-in-the-table)). |
| <kbd>Enter</kbd>, <kbd>F2</kbd>, a character | On an editable cell: edits it. While editing, <kbd>Enter</kbd> saves and goes down, <kbd>Tab</kbd> saves and goes across, <kbd>Esc</kbd> leaves it. |
| <kbd>Delete</kbd>, <kbd>Backspace</kbd> | On an editable cell: empties it. On a range: empties its cells. |
| <kbd>Shift</kbd> + <kbd>←</kbd> <kbd>→</kbd> <kbd>↑</kbd> <kbd>↓</kbd>, <kbd>Home</kbd>, <kbd>End</kbd> | In a table that's edited: marks a range of cells ([many cells at once](#many-cells-at-once)). <kbd>Esc</kbd> ends it. |
| <kbd>⌘C</kbd> / <kbd>Ctrl+C</kbd> | On a range: copies its cells. |
| <kbd>⌘V</kbd> / <kbd>Ctrl+V</kbd> | On a cell or a range: pastes the clipboard's block. |
| <kbd>⌘D</kbd> / <kbd>Ctrl+D</kbd> | Fills down: a range's top row, or the cell above. |
| <kbd>⌘Enter</kbd> / <kbd>Ctrl+Enter</kbd> | In the editor of a selected row: the value for every selected row ([a value for the selected rows](#a-value-for-the-selected-rows)). On a selected row's boolean, its new value for every one. In the [new row](#a-new-row): makes it. |
| <kbd>Esc</kbd> | In the new row, not editing: drops what was typed in it. |
| <kbd>⌘Z</kbd> / <kbd>Ctrl+Z</kbd> | Undoes the table's last change. <kbd>⇧⌘Z</kbd> / <kbd>Ctrl+Y</kbd> does it again. |
| <kbd>Enter</kbd> | On a grip: the column back to its own width. |

## The keys, shown

The table registers the keys that work in it ([RFC 0085](../proposals/0085-the-keys-shown.md)):
<kbd>⌘/</kbd> (or <kbd>?</kbd>) with the focus in it shows them, under
its `label` ("This table" without one), only the ones that apply: the
grid's when it's edited, the selection's with `select`, the new row's
with `oncreate`.

## On paper

Printed ([printing](../printing.md)), a table is the rows it has loaded, at
the page's width: its head again at the top of each page, no row split
across two, and none of what's for the hand: the search, the selection
column and the bulk bar, the actions, the paging and the resize grips. A
row the user selected isn't tinted. To print every row of a long query,
load them first (or print a report page of the app's own).

## Accessibility

- A real `<table>`, named by `label`, with `scope="col"` headers.
- A sorted header has `aria-sort` (`ascending` or `descending`), and a
  sortable one that isn't sorted has `none`. Each sortable header is a
  button.
- While it loads, the table has `aria-busy`. The placeholder rows are
  hidden from screen readers.
- The actions column's header is named "Actions" for screen readers.
- With `select`, each row's checkbox is named by `selectRow(row)` ("Select
  Ada", from the first column), and the header's by `selectAll`. The bar
  is a region named by how many are selected, and the count is
  `aria-live`.
- With `resizable`, each grip is a focusable `separator`, vertical, named
  by `resize(label)` ("Resize Customer"), with the width as its value.
- Edited ([editing in the table](#editing-in-the-table)), the table is a
  `grid` with one cell in the tab order. A cell that isn't editable has
  `aria-readonly`. The editor is named by `editCell(column, row)` ("Amount
  of Ada"); a message is its `aria-errormessage`, `role="alert"`.
- A range's cells have `aria-selected`, and its size is said ("6 cells
  selected (3 × 2)"). A cell whose write failed has `aria-invalid`, and
  the message as its description. A paste, a fill, an undo and how many
  cells were left are said through the table's live region.
- The new row is named by `newLabel` ("New product…"), and its editors
  "Price of New product…". A row just added is marked *Added* in its
  first cell. Making rows, and taking them back, is said through the
  live region.
- *Set*'s panel is a group named by `setColumn(column)` ("Set Status"),
  its editor by the column's label, and a value that doesn't read is its
  `aria-errormessage`, `role="alert"`.
- The pager is a `<nav>` named by `label`. Each page is named by
  `pageLabel(n)`, and the current one has `aria-current="page"`.

## API

### Table

| Prop | Type | Default | Description |
|---|---|---|---|
| `page` | `Readable<{ value, error, loading }> \| Page` | — | A `live.*` store, or a page. |
| `rows` | `object[]` | — | A plain array, searched, sorted and paged in the table. |
| `query` (bindable) | `{ search?, sort?, direction?, page? }` | `{}` | What the user asked for. |
| `columns` | `Array<string \| { key, label?, sortable?, align?, width?, format?, total? }>` | `[]` | |
| `sortable` | `boolean \| string[]` | `false` | Every column, or these keys. |
| `search` | `boolean` | `false` | A search box. |
| `perPage` | `number` | `25` | Rows per page, for `rows`. |
| `key` | `string` | `"id"` | The rows' id field. |
| `label` | `string` | — | The table's name. |
| `onrowclick` | `(row) => void` | — | Makes the rows open: click, or <kbd>Enter</kbd>. |
| `cell` | `Snippet<[row, column, text]>` | — | Draws a cell. `text` is what the table would show: the `format`ted value, or a related record's name. |
| `actions` | `Snippet<[row]>` | — | A last column, per row. |
| `empty` | `Snippet` | — | Instead of the empty list's message. |
| `select` | `boolean \| string` | `false` | Checkboxes on the rows. A name also tells the assistant what's selected. |
| `selected` (bindable) | `Array<string \| number>` | `[]` | The selected rows' keys. |
| `bulk` | `Snippet<[selected, clear]>` | — | Actions for the selected rows, in the bar. |
| `resizable` | `boolean` | `false` | Grips to set the columns' widths. |
| `persist` | `string` | — | With `resizable` or `choosable`, a key to keep the widths and the columns under, in the settings store. |
| `choosable` | `boolean` | `false` | A *Columns* menu to show, hide and order the columns ([choosing columns](#choosing-columns)). |
| `views` | `Array<{ name, filters?, search?, sort?, direction?, columns? }>` | — | The app's views, and with `persist` the user's own: a *Views* menu ([saved views](#saved-views)). |
| `view` (bindable) | `string \| null` | `null` | The view the list is in, by name; `null` is *All*. |
| `pending` | `Array<string \| number>` | — | The keys of rows with a change not yet sent: a dot on each. |
| `preview` | `(row) => string` | — | A row's route for Quick Look: <kbd>Space</kbd> shows it beside the window (<kbd>⌘Y</kbd> with `select`). |
| `exportable` | `boolean` | `true` | The menu and <kbd>⌘C</kbd> that copy or save its rows ([taking it out](#taking-it-out)). |
| `every` | `(query) => Promise<Page>` | — | With a paged `page`, how the table fetches every row for *Copy table* and *Save as CSV…* ([every row](#every-row-of-a-paged-list)). |
| `everyLimit` | `number` | `10000` | Above this many rows, the user confirms the fetch first. |
| `group` | `string` | — | A column's key: the rows in groups of its value, each under a header with its subtotals ([grouped rows](#grouped-rows)). `query.group` (the user's) wins. |
| `pinActions` | `boolean` | `true` | The actions pinned at the end while the table overflows ([pinned columns](#pinned-columns)). |
| `onedit` | `(row, key, value) => Promise` | — | Writes a cell a column's `edit` changed ([editing in the table](#editing-in-the-table)). |
| `oneditrow` | `(row, values) => Promise` | — | Writes a row's changed cells in one call, `values` by column; used instead of `onedit` when given ([many cells at once](#many-cells-at-once)). |
| `onsetmany` | `(ids, values) => Promise<{ failed? }>` | — | Sets one column for many selected rows in a call, 500 keys at a time ([thousands at once](#a-value-for-the-selected-rows)). |
| `ondeletemany` | `(ids) => Promise<{ failed? }>` | — | Deletes the selected rows, 500 keys a call, from the selection bar's *Delete* ([many rows deleted](#many-rows-deleted)). |
| `deletable` | `(row) => boolean` | — | With `ondeletemany`, whether a row may be deleted; the others are counted, not sent. |
| `softDeletes` | `boolean` | `false` | The question says the rows can be restored. |
| `trash` | `boolean` | `false` | The Views menu's *Trash*: the deleted rows, read-only ([the trash](#the-trash)). `onrestoremany` gives it too. |
| `onrestoremany` | `(ids) => Promise<{ failed? }>` | — | Restores the selected rows in the trash, 500 a call; with it, a delete is a step for ⌘Z. |
| `editable` | `(row) => boolean` | — | With `onedit` or `oneditrow`, whether a row's cells may be changed. |
| `oncreate` | `(values) => Promise<row>` | — | Makes a row typed in the table's new row, or a line pasted there ([a new row](#a-new-row)). |
| `ondelete` | `(row) => Promise` | — | Removes a row just made, when the user undoes it. |
| `creatable` | `boolean` | `true` | With `oncreate`, whether the new row is there. |
| `newRow` | `object \| (query) => object` | — | A new row's values to start from, over the filters' and the group's. |
| `newLabel` | `string` | — | The new row's name ("New product…"); `newRow` in its words otherwise. |
| `groupable` | `boolean \| string[]` | `false` | Every column, or these keys: a header's menu has *Group by* and *Don't group*. A column's own `groupable` too. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

### Pagination

| Prop | Type | Default | Description |
|---|---|---|---|
| `page` (bindable) | `number` | `1` | The current page, from 1. |
| `lastPage` | `number` | `1` | |
| `label` | `string` | — | The pager's name. In the app's language by default (`elyra.pagination.*`). |
| `previousLabel` | `string` | — | In the app's language by default (`elyra.pagination.*`). |
| `nextLabel` | `string` | — | In the app's language by default (`elyra.pagination.*`). |
| `pageLabel` | `(n: number) => string` | — | Each page's name. In the app's language by default (`elyra.pagination.*`). |
| `onchange` | `(page: number) => void` | — | Told the new page. |
| `labels` | `object` | `{}` | Its words, for this instance: the app's translations otherwise ([its words](../i18n.md#the-frameworks-own-words)). |
| `class` | `string` | `""` | |
