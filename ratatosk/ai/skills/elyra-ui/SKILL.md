---
name: elyra-ui
description: Build Elyra Framework screens with @elyra/ui — Svelte 5 components (Button, Form, Field, Input, Select, Table, Modal, Tabs, AppShell, StatusBar, TreeView, NotificationBell, AccountSwitcher, Microphone, …) on the --elyra-* design tokens, that know the app's live queries, Laravel's validation errors and the user's abilities. Use when writing or changing a Svelte view in an Elyra app.
---

# Elyra screens with @elyra/ui

Build views from `@elyra/ui`; don't hand-write buttons, inputs, dialogs or
tables, and don't add colours: the components read the `--elyra-*` tokens
from `@elyra/ui/tokens.css` (imported in `main.js`), dark and light.

```svelte
<script>
  import { api, live } from "./bindings";
  import { Button, Card, Field, Form, Input, Table } from "@elyra/ui";

  let query = $state({ page: 1 });
  const customers = $derived(live.customers_index(query));
  let draft = $state({ name: "", email: "" });
</script>

<Table page={customers} bind:query columns={["name", "email"]} sortable search label="Customers">
  {#snippet actions(row)}
    <Button size="sm" variant="danger" can="customers.delete" confirm="Delete {row.name}?"
            onclick={() => api.customers_destroy(row.id)}>Delete</Button>
  {/snippet}
</Table>

<Card title="New customer">
  <Form onsubmit={() => api.customers_store(draft)}>
    <Field name="name" label="Name" required><Input bind:value={draft.name} /></Field>
    <Field name="email" label="Email"><Input type="email" bind:value={draft.email} /></Field>
    <Button type="submit" variant="primary">Save</Button>
  </Form>
</Card>
```

## What they already do — don't redo it

- `<Form onsubmit>`: a thrown validation failure (Laravel's `422`, or a
  command's `ValidationErrors`) lands under the `<Field name>` it names;
  anything else shows at the form's top; the first field with a message
  takes focus; the submit button is busy while it runs. Let `onsubmit`
  throw; don't catch and re-show errors yourself.
- `<Form bind:dirty>` says whether the user changed something since it was
  shown or saved. Pair it with `<Modal beforeclose={() => !dirty ||
  confirm(..)}>` (`confirm` from `@elyra/runtime`) to ask before unsaved
  changes are lost, and `<Presence editing={dirty}>`; don't track changes
  by hand.
- Popups (Dropdown, Popover, Select, Combobox, DatePicker, Tooltip,
  NotificationBell) place themselves: above when there's no room below,
  inside the window, not clipped by `overflow`. Don't position them, or
  move a Table's last row's menu, yourself.
- `<Table page={live.x(query)} bind:query>` writes search, sort and page
  into `query`, so the live query runs again; it shows loading, failure and
  empty states. `rows={[..]}` for a plain array. `select` adds checkboxes
  (`bind:selected` is the keys, across pages), `bulk(selected, clear)` is
  the snippet for bulk actions, and `select="customers"` also tells the
  in-app assistant what's selected, so "these" means something. With the
  page selected, the bar offers *Select all 340 that match* (a paged list
  needs `every`, which fetches the keys); `bulk` gets them all, so a bulk
  action takes ids and never pages through the command itself.
  `resizable persist="customers"` lets the user set the columns' widths
  (a column's `width` to start from) and keeps them in the settings store;
  `choosable` lets them show, hide and order the columns too (a column's
  `hidden` starts it hidden, `required` keeps it shown). A column's
  `total: "sum"` (or `"avg"`, `"count"`, …) is in the table's foot, and
  its `filter` (`"text"`, `"range"`, `"dates"`, `{ options: [[v, label]] }`)
  a funnel on its header that writes `query.filters` (a resource's index
  command takes them as `{Model}Filters`). `views={[...]}` with `persist`
  and `bind:view` gives it a *Views* menu of named filters, sort and
  columns, the app's and the user's own.
  `every={(q) => api.x_index(q)}` lets a paged table's *Copy table* and
  *Save as CSV…* take every row the query matches, fetched page by page
  with progress and a Cancel; don't page through the command yourself.
  A column's `edit` (`"text"`, `"number"`, `"date"`, `"boolean"`,
  `{ options }`) with `oneditrow={(row, values) => api.x_update(row.id,
  { ...inputOf(row), ...values })}` edits a cell where it is, with a
  spreadsheet's keys; `editable(row)` per row. Throw the command's
  `ValidationError` as it is: a field's message shows on its cell. The
  user can then paste a block from a spreadsheet, fill down (⌘D) and
  undo (⌘Z): the table does it, one `oneditrow` call per row; don't
  write your own paste or undo for a table. With `select` too, the
  selection bar's *Set* gives every selected row a column's value (every
  match included); don't write a `bulk` action that sets one field. Give
  it `onsetmany={(ids, values) => api.x_update_many(ids, values)}` and a
  set of thousands is a call for 500 at a time. A `Table` lists its own
  keys in the ⌘/ sheet; register the app's with `registerShortcuts("app",
  [{ keys: "Mod+N", label: "New invoice" }])` (or a command's `keys`)
  rather than writing a help page of keys. `ondeletemany={(ids) =>
  api.x_destroy_many(ids)}` gives the selection a *Delete* (asked once,
  sent in chunks); don't write a `bulk` delete. For soft deletes, add
  `onrestoremany={(ids) => api.x_restore_many(ids)}`: the Views menu gets
  *Trash*, and a delete is undone with ⌘Z. `<History onputback
  onputbackbatch>` puts a change back from the history (RFC 0091); don't
  write a "restore old value" form. `<Comments of onpost onedit ondelete
  people me channel>` is a record's conversation with `@mentions`
  (RFC 0092); `<History comments>` puts them in the timeline,
  `<Activity comments>` in the app's activity, and `<Comments queued>`
  shows the ones waiting in the outbox (RFC 0093). `<Watch of onwatch>`
  is a record watched, its watchers told (RFC 0094). `<Remind>` sets a
  reminder on a record and `<Reminders>` lists the user's (RFC 0095). `<Person
  person>` is a person on a record, avatar and name (RFC 0096).
  `<Approval>` is a record's approval, the server's buttons (RFC 0097).
  `oncreate={(values) => api.x_store({ ...blankInput(), ...values })}`
  (with `ondelete` for undo, and a column's `create` for the name) gives
  the table a new row at its end, and a paste there makes many; don't
  write a CSV import for what a paste does. A column holding another
  record's key gets `ref: { search: (search) => api.parents_index({ search,
  per_page: 20 }), find: (id) => api.parents_show(id), label: "name" }`:
  the table shows the name and, with `edit: "ref"`, picks it by searching;
  don't write a name lookup in a `format`. With `filter: "ref"` the list
  filters by such records too, sent as their keys (an options filter's
  shape: `Option<Vec<i64>>` with `filter_options`).
  `group="customer"` (or the user's, from a `groupable` column's header
  menu, in `query.group`) shows the rows in groups, each header with its
  count and the columns' totals for it; a paged command answers each
  group's whole in the page's `groups` (`paginate_grouped`, or
  `elyraList`'s `groups`). A column's `pin: true` keeps it at the start
  while a wide table scrolls (the user pins with `choosable`); the actions
  stay at the end. Over a backend with `.views()` and the package's
  `Route::elyraViews()`, the user's views are on the server (every
  machine) and can be shared with the team; nothing in the page changes.
- `can="ability"` on `Button`, `MenuItem`, `NavItem` and a tab hides what
  the signed-in user may not do (`canMode="disable"` shows it disabled).
- `confirm="…"` on a `Button` asks in the runtime's dialog first.
- `<StatusBar>` shows offline, the outbox, transfers and the assistant. Its
  outbox counts open `<OutboxDrawer>`: refused writes with Keep mine / Take
  theirs (a conflict) or Send again / Discard. Use it rather than building
  an outbox screen; pass `describe` to name the writes.
- Keyboard and ARIA are built in: menus, selects, tabs, dialogs (focus
  trapped and given back).
- Motion and contrast: transitions read `--elyra-duration-fast`,
  `--elyra-duration`, `--elyra-duration-slow`, `--elyra-ease` and
  `--elyra-ease-spring`, which are `0ms` under `prefers-reduced-motion`;
  use them in the app's own styles too. `prefers-contrast: more` (or
  `data-contrast="more"` on `<html>`) strengthens the muted text, borders
  and focus ring.

## Which component

| Need | Use |
|---|---|
| An action | `Button` (`variant` primary / ghost / danger, `size="sm"`, `href="/path"`) |
| More actions | `Dropdown` + `MenuItem` |
| A form | `Form`, `Field` around `Input`, `Textarea`, `Select`, `Combobox`, `Checkbox`, `Switch`, `RadioGroup`, `FileField` (a `ChosenFile` for a command's file argument, `current` for the record's) |
| A date | `DatePicker bind:value` (an ISO `"2026-11-30"` or `null`; typed in the locale's order, or picked in a calendar; `min`, `max`). Never `<Input type="date">`, which looks different in WebKit and WebView2 |
| Pick one of many, or a record on the server | `Combobox` (`options` a list, or `(search) => api.customers_index({ search })` with `optionValue="id"` `optionLabel="name"`, and `label` for the current record's text) |
| A list of records | `Table` (+ `Pagination` on its own) |
| A dialog, a side panel | `Modal`, `Drawer` (`bind:open`, `footer` snippet) |
| A hint, a small panel | `Tooltip`, `Popover` |
| The window | `AppShell` (toolbar, `nav`, status bar), `Sidebar`, `NavItem`, `Toolbar` |
| A list beside its record, an editor above its preview | `SplitPane` (`first` / `second` snippets, `bind:size`, `min` / `max`, `persist="key"` keeps the size in the settings store) |
| Views of one record | `Tabs`, `Card` |
| A message | `Callout` (`danger` / `warning` are alerts), `Badge`, `Empty` |
| A person, or a few | `Avatar name src` (initials on the name's colour without a picture), `AvatarGroup people={[{ name, src }]} max={4}` |
| Who else has this record open | `Presence channel={`customers.${id}`}` (needs `Backend::presence(["customers.*"])` and Laravel's channel rule; the user is left out, `self` shows them); on an edit form `editing={dirty}` (a `<Form bind:dirty>`) says it's being edited and shows "Ada is editing" |
| A key or shortcut | `Kbd keys="CmdOrCtrl+K"` (⌘K on macOS, Ctrl+K elsewhere); `MenuItem shortcut="CmdOrCtrl+E"` |
| A hierarchy (folders, a chart of accounts) | `TreeView nodes={[{ id, label, children }]} bind:selected` (`load(node)` reads a `hasChildren` node's children the first time it opens, `persist="key"` keeps what's open, `can` on a node) |
| Laravel's notifications, in the toolbar | `NotificationBell href="/notifications"` (needs `Backend::notifications()`; unread count, mark read, opens a notification's page) |
| The servers the user is signed in to | `AccountSwitcher onadd={openSignIn}` (with `Backend::multiple_servers()`; switches, signs out, shows each server's waiting and refused writes) |
| Speak instead of type | `Microphone ontext={(text) => ..} language="no"` (needs `App::microphone(why)` and `Backend::transcription()`; a click starts and stops, Space held is push-to-talk, Esc cancels; `onrecorded(file)` for the `ChosenFile`, `transcribe={false}` to stop there: in a `<Field>` it's then the field's control; `can`/`canMode` like Button) |
| Waiting | `Spinner`, `Skeleton` |
| Offline writes the server refused | `OutboxDrawer` (the `StatusBar` opens it) |

Strings in components: pass translated words from `$t` in an app with
`lang/`: `labels` on `Table`, `TreeView`, `NotificationBell`,
`AccountSwitcher` and `Microphone`, and the `label` props.

## Each component's page

Every prop, snippet, key and ARIA attribute, with examples:
`https://github.com/kwhorne/elyra-framework/blob/main/docs/ui/<page>.md`.
The pages are `button` (with ButtonGroup), `dropdown` (MenuItem), `form`
(Field), `input` (Textarea), `select`, `combobox`, `date-picker`,
`checkbox`, `switch`, `radio-group`, `file-field`, `modal` (Drawer),
`popover`, `tooltip`, `table` (Pagination), `tree-view`, `badge`, `avatar`,
`presence`, `kbd`, `app-shell` (Sidebar, NavItem, Toolbar), `split-pane`,
`status-bar`, `notification-bell`, `account-switcher`, `tabs`, `card`,
`separator`, `callout`, `outbox-drawer`, `empty`, `spinner` (Skeleton),
`microphone` and `tokens`.

## Changing a component

- Styling: override a token in `app.css` (`:root { --elyra-accent: … }`),
  or pass `class`.
- More than that: `rata make:ui <Component>` copies it into
  `app/src/lib/ui/`; import the copy where it should be used. The copy is
  the app's; rata never overwrites it.

## Generated screens

`rata make:resource <Model> --view` writes the list, form and detail view on
these components. Change them freely; they're the app's.
