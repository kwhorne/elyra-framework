<!--
  A table over a `live.*` page, the shape `make:resource` lists have:

    <Table page={live.customers_index(query)} bind:query columns={["name", "email"]} sortable search />

  Search, sort and page are written into `query` (`search`, `sort`,
  `direction`, `page`), so the live query runs again; the command sorts by
  the columns it allows. Loading, an error and an empty list each show as
  such. `rows` (a plain array) works too, searched, sorted and paged here.

  `columns` are keys, or `{ key, label, sortable, align, width, format(value, row) }`;
  `cell(row, column)` and `actions(row)` are snippets; `onrowclick(row)` makes
  the rows a list ↑/↓ and Enter work in. `labels` translates its words:
  `search`, `failed`, `empty`, `noMatch(term)`, `total(n)`, `previous`,
  `next`, `page(n)`, `selected(n)`, `clear`, `selectAll`, `selectRow(row)`,
  `resize(label)`, `pending`.

  `resizable` gives each column's header a grip to drag (or move with the
  arrow keys) to set its width; the last column, or the actions, takes the
  rest. `persist="key"` keeps the widths in the app's settings store.

  `pending` is the keys of rows with a change not yet sent (RFC 0039's
  `$pending.customers`): a dot at the start of each, "Not sent yet".

  `preview(row)` is a row's route for Quick Look (RFC 0041): Space shows
  it in a read-only window beside this one (⌘Y / Ctrl+Y with `select`),
  ↓/↑ move it along, Space or Esc closes it; Enter opens the row.

  `select` gives the rows checkboxes, and `bind:selected` is their keys,
  kept across pages and searches. `select="customers"` also tells the
  assistant what's selected (RFC 0013). `bulk(selected, clear)` is a
  snippet for what to do with them. With the page selected, the bar
  offers every match (RFC 0077): a plain array's, or with `every` a paged
  list's keys, fetched; ⌘A twice, or `selectEvery()`. `selectedRows()`
  is the selected rows the table has had, from every page.

  Editing in the table (RFC 0078): a column's `edit` (`"text"`, `"number"`,
  `"date"`, `"boolean"`, `{ options }`) and `onedit(row, key, value)` make
  the table a grid: the arrows between cells, Enter/F2 or typing to edit,
  Enter/Tab to save and move, Esc to leave it. The value shows at once with
  the pending dot; a `ValidationError` for the field opens the editor again
  with its message. `editable(row)` says per row.

  Many cells at once (RFC 0079): Shift with the arrows (or a Shift-click)
  marks a range, ⌘C copies it, Delete empties it; ⌘V pastes a block from a
  spreadsheet, ⌘D fills down, ⌘Z / ⇧⌘Z undo and redo the table's own
  changes (`undo()`, `redo()`, `canUndo()`, `canRedo()`). `oneditrow(row,
  values)` writes a row's changes in one call; without it, `onedit` a cell
  at a time. Four rows at once, with progress and Cancel past 20.

  A value for the selected rows (RFC 0080): with `select`, the selection
  bar's Set menu takes an editable column and its value for every selected
  row, asked first when some aren't on the page; ⌘Enter in a selected
  row's editor does it from the cell. One step for ⌘Z, off the page too.
  `onsetmany(ids, values)` (RFC 0084) sets them in calls of 500 keys.

  A new row (RFC 0081): `oncreate(values)` gives an edited table an empty
  row at its end (a column's `create` is its editor there only), made
  when the focus leaves it or on ⌘Enter, Esc drops it. It starts from a
  one-value options filter, the group and `newRow`; a row made stays at
  the end, marked, until the page changes. A paste on it is a row a line.
  `ondelete(row)` lets ⌘Z take rows made back; `creatable`, `newLabel`.

  A related record (RFC 0082): a column's `ref` (`{ search, find, value,
  label }`) shows a key by its record's name, found once each; `edit:
  "ref"` picks one in a Combobox over `search`, and a pasted name is
  looked up (the one exact match). `cell(row, column, text)` gets the name.
  Its `filter: "ref"` (RFC 0083) picks records by searching, and filters
  by their keys, as an options filter's values.

  Taking it out (RFC 0066): a context menu (Copy, Copy table, Save as
  CSV…), ⌘C / Ctrl+C on a focused row (it, or the selected rows), and
  `csv()`, `copy(rows?)`, `save()`. Numbers go plain, in the locale's
  decimal sign, so a spreadsheet sums them. `exportable={false}` turns it off.

  Totals (RFC 0067): a column's `total` (`"sum"`, `"avg"`, `"min"`, `"max"`,
  `"count"`, or `(rows, column) => value`) is in the table's foot, over every
  row as searched; a live page's `totals` from the server, else its own
  ("This page"); and a line for the selected rows. Printed once, and the
  last line of the CSV and Copy table.

  Columns the user picks (RFC 0068): `choosable` gives a Columns menu to
  show, hide and order them (Alt+↑/↓ on an item, or a header dragged), and
  `persist` keeps the choice with the widths. A column's `hidden` starts it
  hidden, `required` keeps it shown. The search goes on over every column;
  the export, the totals and print are the shown ones.

  Filters (RFC 0069): a column's `filter` (`"text"`, `{ options }` or
  `"options"`, `"range"`, `"dates"`) gives its header a funnel, a panel to
  set it, and a chip over the table while it's on. They go in
  `query.filters`: a `rows` table filters itself, a live page's command
  gets them.

  Saved views (RFC 0070): `views` (the app's, `{ name, filters, search,
  sort, direction, columns }`) and, with `persist`, the user's own, saved
  from what the list asks now: a Views menu picks one, says when the list
  has changed from it, saves, renames and deletes. `bind:view` is its name.

  Every row out (RFC 0073): `every` (`(query) => Promise<Page>`, the index
  command through `api`) lets a paged table's Copy table, Save as CSV…,
  `allRows()` and `csvAll()` fetch every row the user's query matches, page by
  page, with progress and a Cancel (Esc). Above `everyLimit` rows (10,000)
  it asks first.

  Grouped rows (RFC 0074): `group` (a column's key; `query.group`, the
  user's, wins) puts the rows in runs of that column's value, each under a
  header with its count and the columns' totals for the group: over every
  row of `rows`, a page's `groups` from the server, else the page's own
  ("this page"). A header folds its group (a click, ←/→; Alt folds them
  all). `groupable` (true, or keys; or a column's own) gives a header's
  menu Group by and Don't group.

  Pinned columns (RFC 0075): a column's `pin: true` (or, with `choosable`,
  the user's, from the Columns menu and a header's menu) keeps it at the
  table's start while the rest scroll, the selection with it; the actions
  stay at the end while the table overflows (`pinActions={false}` lets them
  scroll). The pins take at most half the visible width.
-->
<script>
  import { tick, untrack } from "svelte";
  import { assistant, clipboard, confirm, contextMenu, files, paths, prompt, quickLook, registerShortcuts, store, toast, views as savedViews } from "@elyra/runtime";
  import { keptViews, matches, queryOf, viewOf } from "./internal/views.js";
  import Callout from "./Callout.svelte";
  import Checkbox from "./Checkbox.svelte";
  import Button from "./Button.svelte";
  import Empty from "./Empty.svelte";
  import Icon from "./internal/Icon.svelte";
  import Input from "./Input.svelte";
  import Pagination from "./Pagination.svelte";
  import Skeleton from "./Skeleton.svelte";
  import { useAppLocale, useWords } from "./internal/words.js";
  import { csvText, fileNameOf, plainNumber, tsvText } from "./internal/csv.js";
  import { aborted, fetchEvery, fetches } from "./internal/every.js";
  import { groupKey, groupsOf, inGroupOrder, wholesOf } from "./internal/groups.js";
  import Progress from "./Progress.svelte";
  import { hasTotal, totalText, totalsOf } from "./internal/totals.js";
  import { arrange, canHide, keptOf, moved, pinToggled, toggled } from "./internal/columns.js";
  import { blockOf, cellKey, createKind, editKind, editOptions, failureOf, newDefaults, pastedValue, placed, same, textOf, typesOver, valueOf } from "./internal/edit.js";
  import { undoing, withStep } from "./internal/history.js";
  import { findNames, lookUpAll, nameKey, nameOf, refOf } from "./internal/refs.js";
  import Combobox from "./Combobox.svelte";
  import { activeFilters, chipText, filterRows, isEmpty, kindOf, optionsOf } from "./internal/filters.js";
  import { focusables, onOutside } from "./internal/focus.js";
  import { place } from "./internal/place.js";
  import DateRangePicker from "./DateRangePicker.svelte";
  import Dropdown from "./Dropdown.svelte";
  import MenuItem from "./MenuItem.svelte";

  let {
    page = undefined,
    rows = undefined,
    query = $bindable({}),
    columns = [],
    sortable = false,
    search = false,
    perPage = 25,
    key = "id",
    label = undefined,
    onrowclick = undefined,
    cell = undefined,
    actions = undefined,
    empty = undefined,
    select = false,
    selected = $bindable([]),
    bulk = undefined,
    resizable = false,
    persist = undefined,
    pending = undefined,
    preview = undefined,
    exportable = true,
    every = undefined,
    everyLimit = 10000,
    group = undefined,
    pinActions = true,
    onedit = undefined,
    oneditrow = undefined,
    onsetmany = undefined,
    ondeletemany = undefined,
    deletable = undefined,
    softDeletes = false,
    trash = false,
    onrestoremany = undefined,
    editable = undefined,
    oncreate = undefined,
    ondelete = undefined,
    creatable = true,
    newRow = undefined,
    newLabel = undefined,
    groupable = false,
    choosable = false,
    views = undefined,
    view = $bindable(null),
    labels = {},
    class: className = "",
  } = $props();

  const words = useWords("table", () => labels);

  /** A row with a change not yet sent (RFC 0039). */
  const unsent = (row) => writing.has(String(row[key])) || !!pending?.some((k) => String(k) === String(row[key]));

  // --- Editing in the table (RFC 0078) ---

  /** The values written in a cell and not yet in the rows: `cellKey` -> `{ row, col, value, saved, at }`. */
  let overlay = $state.raw(new Map());
  /** The rows with a write in flight, by key, and how many. */
  let writing = $state.raw(new Map());
  /** A row as it's shown: with the values written in its cells. */
  function withEdits(row) {
    if (overlay.size === 0 || !row) return row;
    let out = row;
    for (const e of overlay.values()) {
      if (e.row !== String(row[key])) continue;
      if (out === row) out = { ...row };
      out[e.col] = e.value;
    }
    return out;
  }

  /** `{ value, error, loading }`, from a live store, a `Live`, or a plain `Page`. */
  let live = $state({ value: undefined, error: null, loading: false });
  $effect(() => {
    if (page?.subscribe) return page.subscribe((state) => (live = state));
    live = page && "data" in page ? { value: page, error: null, loading: false } : page ?? { value: undefined, error: null, loading: false };
  });

  /** The app's columns, in its order. */
  const appCols = $derived(
    columns.map((c) => {
      const col = typeof c === "string" ? { key: c } : { ...c };
      col.label ??= col.key.replace(/_/g, " ").replace(/^./, (s) => s.toUpperCase());
      col.sortable ??= sortable === true || (Array.isArray(sortable) && sortable.includes(col.key));
      return col;
    }),
  );

  // Columns the user picks (RFC 0068): the choice, and whether the table is
  // on paper (a report is as the app set it, whatever the user chose).
  let choice = $state.raw(null);
  let root = $state();
  const onPaper = $derived(!!root?.closest?.(".elyra-paper"));
  const arranged = $derived(arrange(appCols, choosable && !onPaper ? choice : null));
  /** The columns shown, in the user's order. */
  // In the trash (RFC 0088), when each row was deleted, after the rest.
  const cols = $derived(
    inTrash && !arranged.shown.some((c) => c.key === "deleted_at")
      ? [...arranged.shown, { key: "deleted_at", label: words.deletedAt, format: deletedText }]
      : arranged.shown,
  );

  // --- Grouped rows (RFC 0074) ---

  /** The column the rows are grouped by: the user's (`query.group`), else the app's `group`; null for none. */
  const grouping = $derived.by(() => {
    const want = query && "group" in query ? query.group : group;
    return want && appCols.some((c) => c.key === want) ? want : null;
  });
  const groupCol = $derived(grouping ? appCols.find((c) => c.key === grouping) : null);
  /** Whether the user may group by a column: the table's `groupable` (true, or keys), or the column's own. */
  const canGroup = (col) => !!col && (groupable === true || (Array.isArray(groupable) && groupable.includes(col.key)) || col.groupable === true);

  // Widths: what the user set (or the store kept), else the column's own
  // `width`. The last column, or the actions, takes the rest, so it has none.
  const MIN_WIDTH = 48;
  const PICK_WIDTH = 36;
  /** The narrowest a column without a width is given room for. */
  const AUTO_WIDTH = 120;
  let widths = $state({});
  const flexKey = $derived(actions ? null : cols[cols.length - 1]?.key);
  const widthOf = (col) => (col.key === flexKey ? undefined : (widths[col.key] ?? col.width));
  const sized = $derived(cols.some((c) => widthOf(c) != null));
  const tableWidth = $derived.by(() => {
    if (!sized) return undefined;
    let sum = selecting ? PICK_WIDTH : 0;
    let auto = actions ? 1 : 0;
    for (const c of cols) {
      const w = widthOf(c);
      if (w == null) auto++;
      else sum += w;
    }
    return `max(100%, ${sum + auto * AUTO_WIDTH}px)`;
  });
  /** The header cells, to measure when a resize starts. */
  const heads = {};
  const widthKey = $derived((resizable || choosable) && persist ? `elyra-ui.table.${persist}` : null);

  // The widths and the columns the user left, from the settings store (not
  // there in a browser): `{ widths, hidden, order }`, or 0.62's widths alone.
  $effect(() => {
    if (!widthKey) return;
    let live = true;
    Promise.resolve()
      .then(() => store.get(widthKey))
      .then((saved) => {
        if (!live) return;
        const kept = keptOf(saved);
        if (resizable) {
          const own = {};
          for (const [k, w] of Object.entries(kept.widths)) own[k] = Math.max(MIN_WIDTH, Math.round(w));
          widths = own;
        }
        if (choosable && kept.choice) choice = kept.choice;
      })
      .catch(() => {});
    return () => (live = false);
  });

  let saving;
  function saveWidths(wait = 0) {
    if (!widthKey) return;
    clearTimeout(saving);
    const at = widthKey;
    const kept = $state.snapshot(widths);
    // With `choosable`, one value for the table's look; without, the widths as 0.62 kept them.
    const value = choosable ? { widths: kept, hidden: choice?.hidden ?? [], order: choice?.order ?? [] } : kept;
    // The user's pins (RFC 0075), once they've chosen; without, the app's.
    if (choosable && Array.isArray(choice?.pinned)) value.pinned = [...choice.pinned];
    saving = setTimeout(() => Promise.resolve().then(() => store.set(at, value)).catch(() => {}), wait);
  }
  $effect(() => () => clearTimeout(saving));

  /** Before the first change, every column but the one that takes the rest keeps the width it has. */
  function freeze() {
    for (const c of cols) {
      if (c.key === flexKey || widthOf(c) != null) continue;
      widths[c.key] = Math.max(MIN_WIDTH, Math.round(heads[c.key]?.getBoundingClientRect().width || 0));
    }
  }
  const setWidth = (col, w) => (widths[col.key] = Math.max(MIN_WIDTH, Math.round(w)));

  let resizing = $state(null);
  function onGripDown(event, col) {
    if (event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture?.(event.pointerId);
    freeze();
    resizing = { key: col.key, from: event.clientX, start: widthOf(col) };
  }
  function onGripMove(event, col) {
    if (resizing?.key !== col.key) return;
    setWidth(col, resizing.start + event.clientX - resizing.from);
  }
  function onGripUp(event) {
    if (!resizing) return;
    resizing = null;
    event.currentTarget.releasePointerCapture?.(event.pointerId);
    saveWidths();
  }
  function onGripKey(event, col) {
    const by = event.shiftKey ? 64 : 16;
    if (event.key === "Enter") return resetWidth(event, col);
    const keys = { ArrowLeft: -by, ArrowRight: by };
    if (!(event.key in keys) && event.key !== "Home") return;
    event.preventDefault();
    freeze();
    setWidth(col, event.key === "Home" ? MIN_WIDTH : widthOf(col) + keys[event.key]);
    saveWidths(300);
  }
  /** Back to the column's own width, or none. */
  function resetWidth(event, col) {
    event.preventDefault();
    delete widths[col.key];
    saveWidths();
  }

  // A plain array: searched, sorted and paged here.
  /** Every row the table has, searched and sorted: what it exports (RFC 0066). */
  const sorted = $derived.by(() => {
    if (!rows) return null;
    const term = (query.search ?? "").trim().toLowerCase();
    // The filters first (RFC 0069), then the search.
    // Rows just deleted leave at once (RFC 0087), before the app's array does.
    let here = gone.size ? rows.filter((r) => !gone.has(String(r?.[key]))) : rows;
    // With a trash (RFC 0088): the deleted in it, the rest out of it.
    if (hasTrash) here = here.filter((r) => !r?.deleted_at === !inTrash);
    const kept = filterRows(overlay.size ? here.map(withEdits) : here, query.filters, appCols);
    let list = term
      ? kept.filter((r) => appCols.some((c) => searchText(r, c).toLowerCase().includes(term)))
      : kept.slice();
    if (query.sort) {
      const dir = query.direction === "desc" ? -1 : 1;
      // A related record sorts by its name (RFC 0082).
      const by = appCols.find((c) => c.key === query.sort);
      const named = by && !by.format && refOf(by);
      const at = (r) => (named ? refText(by, r[query.sort]).toLowerCase() : r[query.sort]);
      list.sort((a, b) => {
        const x = at(a);
        const y = at(b);
        return (x > y ? 1 : x < y ? -1 : 0) * dir;
      });
    }
    // Grouped, a group's rows together, in its sort (RFC 0074).
    return grouping ? inGroupOrder(list, grouping, query) : list;
  });
  const local = $derived.by(() => {
    if (!sorted) return null;
    const list = sorted;
    const last = Math.max(1, Math.ceil(list.length / perPage));
    const current = Math.min(Math.max(1, query.page ?? 1), last);
    return {
      data: list.slice((current - 1) * perPage, current * perPage),
      total: list.length,
      per_page: perPage,
      current_page: current,
      last_page: last,
    };
  });

  const result = $derived(local ?? live.value);
  const data = $derived(
    local ? (result?.data ?? []) : (result?.data ?? []).filter((r) => !gone.has(String(r?.[key]))).map(withEdits),
  );
  const loading = $derived(!local && live.loading && !live.value);

  /** The groups on the page, with their wholes: every row's of a plain array, a page's `groups` from the server. */
  const pageGroups = $derived.by(() => {
    if (!grouping) return null;
    const wholes = sorted ? wholesOf(sorted, grouping, appCols) : result?.groups && typeof result.groups === "object" ? result.groups : null;
    return groupsOf(data, grouping, { cols: appCols, wholes });
  });

  // Selection: the rows' keys, kept across pages and searches.
  /** The most keys the assistant is sent; past it, the count (RFC 0077). */
  const ASSISTANT_IDS = 1000;
  const selecting = $derived(!!select);
  const kind = $derived(typeof select === "string" ? select : null);
  const keyOf = (row) => row[key];
  const chosen = $derived(new Set(selected));
  const pageKeys = $derived(data.map(keyOf));
  const allOnPage = $derived(pageKeys.length > 0 && pageKeys.every((k) => chosen.has(k)));
  const someOnPage = $derived(!allOnPage && pageKeys.some((k) => chosen.has(k)));
  /** The row on this page the last click or Space was on: Shift+click selects from there. */
  let anchor = null;

  function mark(keys, on) {
    const next = new Set(selected);
    for (const k of keys) on ? next.add(k) : next.delete(k);
    selected = [...next];
  }

  function toggle(index, event) {
    const on = !chosen.has(pageKeys[index]);
    if (event?.shiftKey && anchor !== null && anchor < pageKeys.length) {
      const [from, to] = anchor < index ? [anchor, index] : [index, anchor];
      mark(pageKeys.slice(from, to + 1), on);
    } else {
      mark([pageKeys[index]], on);
    }
    anchor = index;
  }

  /** A click on the row selects it, unless it was on something of its own in a cell. */
  function onRowClick(event, index) {
    if (event.target.closest?.("input, button, a, select, textarea, label, [contenteditable]")) return;
    toggle(index, event);
  }

  function clear() {
    selected = [];
    anchor = null;
    keptRows = new Map();
    matched = null;
  }

  // --- Every match selected (RFC 0077) ---

  /** The selected rows the table has had, by key, in the order they came: a page's, and a fetch's. */
  let keptRows = $state.raw(new Map());
  /** The keys "Select all that match" took over a live page, and the query they match. */
  let matched = $state.raw(null);
  /** A query as it matches: its page left out. */
  const matchAt = (q) => {
    const { page: _page, per_page: _perPage, ...rest } = q ?? {};
    return JSON.stringify(rest);
  };

  // A live page's selected rows are kept, so Copy and the Selected total
  // cover a selection made over several pages; an unselected row goes.
  $effect(() => {
    const here = data;
    const keys = chosen;
    untrack(() => {
      if (!selecting || local) return;
      let next = null;
      for (const row of here) {
        const k = keyOf(row);
        // A row on the page is read from the page (`selectedRows`), so a kept one stays.
        if (keys.has(k) && !keptRows.has(k)) (next ??= new Map(keptRows)).set(k, row);
      }
      for (const k of keptRows.keys()) if (!keys.has(k)) (next ??= new Map(keptRows)).delete(k);
      if (next) keptRows = next;
    });
  });

  /**
   * The selected rows the table has: a plain array's (as searched and
   * sorted, then the ones the search leaves out); over a live page, every
   * one kept, this page's as they are now.
   */
  export function selectedRows() {
    if (!selecting || selected.length === 0) return [];
    if (local) {
      const shown = sorted.filter((r) => chosen.has(keyOf(r)));
      const taken = new Set(shown.map(keyOf));
      return [...shown, ...rows.filter((r) => chosen.has(keyOf(r)) && !taken.has(keyOf(r)))];
    }
    const here = new Map(data.map((r) => [keyOf(r), r]));
    const list = [];
    for (const [k, row] of keptRows) if (chosen.has(k)) list.push(here.get(k) ?? row);
    for (const [k, row] of here) if (chosen.has(k) && !keptRows.has(k)) list.push(row);
    return list;
  }

  /** How many rows match the user's query: a plain array's, searched; a live page's `total`. */
  const matchCount = $derived(local ? sorted.length : Number(result?.total) || 0);
  /** Every match is selected: a plain array's, or the last fetch's for this query. */
  const matchesChosen = $derived.by(() => {
    if (!selecting || selected.length === 0) return false;
    if (local) return sorted.length > 0 && sorted.every((r) => chosen.has(keyOf(r)));
    return !!matched && matched.at === matchAt(query) && matched.keys.every((k) => chosen.has(k));
  });
  /** The offer: the page is selected, the list has more, and the table can reach them. */
  const offerEvery = $derived(
    selecting && allOnPage && !matchesChosen && !fetching && matchCount > data.length && (!!local || typeof every === "function"),
  );
  /** What the bar says. */
  const barText = $derived.by(() => {
    const n = selected.length;
    // "All that match" only says something when the list is more than the page.
    if (matchesChosen && matchCount > data.length && n === (local ? sorted.length : matched.keys.length)) return words.everyMatchSelected(n);
    if (offerEvery && n === data.length) return words.allOnPage(n);
    return words.selected(n);
  });

  /**
   * Select every row the user's query matches: a plain array's at once, a
   * live page's fetched with `every` (progress, Cancel, Esc; asked first
   * above `everyLimit`). Joins the selection. The keys, or null if the
   * user cancelled or the table can't reach them.
   */
  export async function selectEvery() {
    if (!selecting) return null;
    if (local) {
      const keys = sorted.map(keyOf);
      mark(keys, true);
      announced = words.everyMatchSelected(keys.length);
      return keys;
    }
    if (typeof every !== "function") return null;
    const at = matchAt(query);
    const list = await quietly(() => fetchMatches("select"));
    if (list === null) return null;
    const keys = list.map(keyOf);
    const next = new Map(keptRows);
    for (const row of list) next.set(keyOf(row), row);
    keptRows = next;
    mark(keys, true);
    matched = { at, keys };
    announced = words.everyMatchSelected(keys.length);
    return keys;
  }

  /** The offer's button and ⌘A: a failure is said, a cancel isn't. */
  function onSelectEvery() {
    selectEvery().catch((error) => toast(words.selectFailed(error?.message ?? String(error)), { variant: "danger" }));
  }

  // A row that's gone is no longer selected: from a plain array, any row not
  // in it; from a live page, a row the same page and query no longer has.
  let seen = { at: null, keys: [] };
  $effect(() => {
    const keys = pageKeys;
    const at = JSON.stringify([query, result?.current_page]);
    const busy = !local && live.loading;
    untrack(() => {
      if (!selecting || selected.length === 0) {
        seen = { at, keys };
        return;
      }
      let gone;
      if (local) {
        const all = new Set(rows.map(keyOf));
        gone = selected.filter((k) => !all.has(k));
      } else if (seen.at === at && !busy) {
        const now = new Set(keys);
        gone = seen.keys.filter((k) => !now.has(k));
      }
      if (gone?.length) {
        const drop = new Set(gone);
        selected = selected.filter((k) => !drop.has(k));
      }
      seen = { at, keys };
    });
  });

  // `select="customers"`: the assistant's note says what's selected. Once
  // something has been, an empty selection is said too, and leaving clears it.
  let told = false;
  // A runtime from before 0.22 has no `assistant.selected`, and an app
  // without an assistant refuses: either way the table goes on.
  const tell = (name, ids) =>
    Promise.resolve()
      // Past ASSISTANT_IDS, the first of them and how many (RFC 0077).
      .then(() => (ids.length > ASSISTANT_IDS ? assistant.selected(name, ids.slice(0, ASSISTANT_IDS), { total: ids.length }) : assistant.selected(name, ids)))
      .catch(() => {});
  $effect(() => {
    const ids = [...selected];
    const name = kind;
    if (!name || (ids.length === 0 && !told)) return;
    const timer = setTimeout(() => {
      told = true;
      tell(name, ids);
    }, 150);
    return () => clearTimeout(timer);
  });
  $effect(() => {
    const name = kind;
    return () => {
      if (name && told) tell(name, []);
      told = false;
    };
  });

  // A value written and confirmed stays shown until the rows change: the
  // live query's re-run, or the app's new array, brings it (or not).
  $effect(() => {
    const raw = local ? rows : live.value?.data;
    untrack(() => {
      let next = null;
      for (const [k, e] of overlay) if (e.saved && e.at !== raw) (next ??= new Map(overlay)).delete(k);
      if (next) overlay = next;
    });
  });

  /** The rows are written: `onedit` or `oneditrow`. */
  const writes = $derived(typeof onedit === "function" || typeof oneditrow === "function");
  /** A new row at the end (RFC 0081): `oncreate`, `creatable`, and a column it fills. */
  const adding = $derived(typeof oncreate === "function" && creatable !== false && !inTrash && appCols.some((c) => createKind(c)));
  /** The table is a grid: a column with `edit` and a write, or a new row to fill. */
  // The trash is read (RFC 0088): no grid there.
  const gridMode = $derived(!inTrash && ((writes && appCols.some((c) => editKind(c))) || adding));
  /** The new row's key in the grid. */
  const NEW = "__elyra-new-row";
  const isNew = (row) => row?.[key] === NEW;
  /** A cell's editor: in the new row, its column's `create` or `edit`; else its `edit`. */
  const kindIn = (row, col) => (isNew(row) ? createKind(col) : editKind(col));
  /** Whether this cell is edited here: its column's `edit`, and the row's `editable`; the new row's while it isn't being made. */
  const canEdit = (row, col) => {
    if (!gridMode) return false;
    if (isNew(row)) return adding && !creatingNew && !!createKind(col);
    return writes && !!editKind(col) && (typeof editable !== "function" || !!editable(row));
  };
  /** The cell the grid's focus is on, `{ row, col }` (the row's key as text). */
  let cursor = $state(null);
  /** The cell being edited: `{ row, col, text, error, typed }`. */
  let editing = $state(null);
  /** The cell that takes Tab into the grid: the cursor while it's on the page, else the first. */
  const cursorAt = $derived.by(() => {
    if (!gridMode) return null;
    const there = (k) => data.some((r) => String(keyOf(r)) === k) || (adding && k === NEW);
    if (cursor && cols.some((c) => c.key === cursor.col) && there(cursor.row)) return cursor;
    if (!cols.length) return null;
    return data.length ? { row: String(keyOf(data[0])), col: cols[0].key } : adding ? { row: NEW, col: cols[0].key } : null;
  });
  const rowName = (row) => (isNew(row) ? (newLabel ?? words.newRow) : (row[cols[0]?.key] ?? keyOf(row)));
  /** This table's own, for its cells' error messages' ids. */
  const uid = `elyra-table-${Math.random().toString(36).slice(2, 8)}`;

  const gridRows = () => (root ? [...root.querySelectorAll("tbody tr[data-key]")] : []);
  function cellOf(rowKey, colKey) {
    const tr = gridRows().find((t) => t.dataset.key === rowKey);
    return tr ? [...tr.querySelectorAll("td[data-col]")].find((td) => td.dataset.col === colKey) ?? null : null;
  }
  async function focusCell(rowKey, colKey) {
    cursor = { row: rowKey, col: colKey };
    await tick();
    cellOf(rowKey, colKey)?.focus();
    // ↑/↓ take Quick Look along, as on a row (RFC 0041).
    if (looking) {
      const row = data.find((r) => String(keyOf(r)) === rowKey);
      if (row) look(row);
    }
  }
  /** The cell `by` away from `td`: in its column (`vertical`), or in its row. */
  function stepCell(td, by, vertical) {
    const tr = td?.closest("tr");
    if (!tr) return null;
    if (vertical) {
      const list = gridRows();
      const next = list[list.indexOf(tr) + by];
      return next ? [next.dataset.key, td.dataset.col] : null;
    }
    const tds = [...tr.querySelectorAll("td[data-col]")];
    const next = tds[tds.indexOf(td) + by];
    return next ? [tr.dataset.key, next.dataset.col] : null;
  }
  /** The editable cell `by` away from this one, row by row. */
  function stepEditable(rowKey, colKey, by) {
    const all = gridRows().flatMap((tr) => [...tr.querySelectorAll("td[data-editable]")].map((td) => [tr.dataset.key, td.dataset.col]));
    const at = all.findIndex(([r, c]) => r === rowKey && c === colKey);
    return at < 0 ? null : all[at + by] ?? null;
  }

  /** Edit a cell: from its value, or (`text`) over it with what was typed. */
  function startEdit(row, col, text) {
    const kind = kindIn(row, col);
    if (!canEdit(row, col) || kind === "boolean") return false;
    const typed = text !== undefined;
    // A related record's editor starts from its key and name (RFC 0082).
    if (kind === "ref") {
      editing = { row: String(keyOf(row)), col: col.key, text: refName(col, row[col.key]) ?? "", value: row[col.key] ?? null, error: null, typed: false };
      cursor = { row: editing.row, col: col.key };
      corner = null;
      return true;
    }
    editing = { row: String(keyOf(row)), col: col.key, text: typed ? text : textOf(kind, row[col.key]), error: null, typed };
    cursor = { row: editing.row, col: col.key };
    corner = null;
    return true;
  }

  /**
   * Save the cell being edited, then go (`"down"`, `"next"`, `"prev"`, or
   * stay with `refocus`). Text that isn't the column's kind stays in the
   * editor, said.
   */
  async function commit(move = null, refocus = true) {
    const e = editing;
    if (!e) return;
    const row = e.row === NEW ? newRowObj : data.find((r) => String(keyOf(r)) === e.row);
    const col = appCols.find((c) => c.key === e.col);
    if (!row || !col) {
      editing = null;
      return;
    }
    const kind = kindIn(row, col);
    const value = kind === "ref" ? (e.value ?? null) : valueOf(kind, e.text, col);
    if (value === undefined) {
      editing = { ...e, error: whyNot(kind) };
      return;
    }
    // In the new row there's no row below: Enter goes on, as Tab does (RFC 0081).
    if (e.row === NEW && move === "down") move = "next";
    const td = cellOf(e.row, e.col);
    const target =
      move === "down" ? stepCell(td, 1, true) : move === "next" ? stepEditable(e.row, e.col, 1) : move === "prev" ? stepEditable(e.row, e.col, -1) : null;
    editing = null;
    if (!same(value, row[col.key])) void write(row, col, value, e.text);
    if (target) await focusCell(...target);
    else if (refocus) await focusCell(e.row, e.col);
  }

  /** Leave the editor, the value as it was. */
  function cancelEdit() {
    const e = editing;
    editing = null;
    if (e) void focusCell(e.row, e.col);
  }

  /**
   * Write a cell: shown at once with the pending dot, and a step to undo
   * (RFC 0079). A failure takes it back, and a `ValidationError` for the
   * column opens the editor again with the message.
   */
  async function write(row, col, value, text = textOf(editKind(col), value)) {
    // The new row's values are its draft, written when it's made (RFC 0081).
    if (isNew(row)) return setDraft(col.key, value);
    const step = await change([{ row, col, value }]);
    const failure = step.failures[0];
    if (!failure) return;
    // One cell's failure is said on its editor or in a toast, not marked.
    const next = new Map(failed);
    next.delete(cellKey(String(keyOf(row)), col.key));
    failed = next;
    const why = failureOf(failure.error, col.key);
    if (why.field) {
      editing = { row: String(keyOf(row)), col: col.key, text, error: why.field, typed: true };
      cursor = { row: editing.row, col: col.key };
    } else {
      toast(words.saveFailed(col.label, why.other), { variant: "danger" });
    }
  }

  // --- Many cells at once (RFC 0079) ---

  /** Rows written at the same time, and how many rows before a write shows its progress. */
  const AT_ONCE = 4;
  const SHOWN_FROM = 20;
  /** The cells whose write failed, by `cellKey`: the message, until they're written again. */
  let failed = $state.raw(new Map());
  /** A write of many rows under way, with progress: `{ done, total, stop }`. */
  let writingMany = $state.raw(null);
  /** The steps to undo, and to redo: `{ cells: [{ row, col, before, after }] }`. */
  let undos = $state.raw([]);
  let redos = $state.raw([]);

  /**
   * One row's changes (`values`, by column) written: in one call with
   * `oneditrow`, else through `onedit` a cell at a time, each given the row
   * with the values written before it. Shown at once with the pending dot;
   * what isn't written is taken back. `{ written, error }`.
   */
  async function writeRow(row, values) {
    const rowKey = String(keyOf(row));
    const keys = Object.keys(values);
    const marks = new Map(keys.map((k) => [cellKey(rowKey, k), { row: rowKey, col: k, value: values[k], saved: false, at: null }]));
    overlay = new Map([...overlay, ...marks]);
    if (keys.some((k) => failed.has(cellKey(rowKey, k)))) {
      const next = new Map(failed);
      for (const k of keys) next.delete(cellKey(rowKey, k));
      failed = next;
    }
    writing = new Map(writing).set(rowKey, (writing.get(rowKey) ?? 0) + 1);
    const written = [];
    const settle = (k, ok) => {
      const at = cellKey(rowKey, k);
      if (overlay.get(at) !== marks.get(at)) return;
      const next = new Map(overlay);
      if (ok) next.set(at, { ...marks.get(at), saved: true, at: local ? rows : live.value?.data });
      else next.delete(at);
      overlay = next;
    };
    try {
      if (typeof oneditrow === "function") {
        await oneditrow(row, { ...values });
        written.push(...keys);
      } else {
        let now = row;
        for (const k of keys) {
          await onedit(now, k, values[k]);
          written.push(k);
          settle(k, true);
          now = { ...now, [k]: values[k] };
        }
      }
      for (const k of keys) settle(k, true);
      return { written, error: null };
    } catch (error) {
      for (const k of keys) if (!written.includes(k)) settle(k, false);
      return { written, error };
    } finally {
      const next = new Map(writing);
      const n = (next.get(rowKey) ?? 1) - 1;
      if (n > 0) next.set(rowKey, n);
      else next.delete(rowKey);
      writing = next;
    }
  }

  /**
   * Changes (`{ row, col, value }`) written: grouped by row, one write a
   * row, four rows at once, with progress and Cancel past 20 rows. An
   * unchanged value isn't written. The step it made: the cells written,
   * each with its value before and after, and the rows that failed.
   */
  async function writeMany(changes) {
    const byRow = new Map();
    for (const { row, col, value } of changes) {
      if (same(value, row[col.key])) continue;
      const k = String(keyOf(row));
      if (!byRow.has(k)) byRow.set(k, { row, values: {} });
      byRow.get(k).values[col.key] = value;
    }
    const list = [...byRow.values()];
    const step = { cells: [], failures: [], total: list.length, cancelled: false, rows: new Map() };
    if (list.length === 0) return step;
    const stop = { stopped: false };
    const shown = list.length > SHOWN_FROM;
    if (shown) {
      writingMany = { done: 0, total: list.length, stop };
      announced = words.saving(0, list.length);
    }
    let next = 0;
    let done = 0;
    const worker = async () => {
      while (next < list.length && !stop.stopped) {
        const { row, values } = list[next++];
        const { written, error } = await writeRow(row, values);
        const rowKey = String(keyOf(row));
        for (const k of written) step.cells.push({ row: rowKey, col: k, before: row[k] ?? null, after: values[k] });
        // The row as written, for an undo that reaches off the page (RFC 0080).
        if (written.length) step.rows.set(rowKey, { ...row, ...Object.fromEntries(written.map((k) => [k, values[k]])) });
        if (error) step.failures.push({ row: rowKey, keys: Object.keys(values).filter((k) => !written.includes(k)), error });
        done++;
        if (shown && writingMany?.stop === stop) writingMany = { ...writingMany, done };
      }
    };
    try {
      await Promise.all(Array.from({ length: Math.min(AT_ONCE, list.length) }, worker));
    } finally {
      step.cancelled = stop.stopped;
      if (writingMany?.stop === stop) writingMany = null;
    }
    return step;
  }

  // --- One write for many rows (RFC 0084) ---

  /** The keys `onsetmany` is sent at a time. */
  const CHUNK = 500;

  /** A set of the selection through `onsetmany`: a step to undo, the failures marked. */
  async function setMany(changes) {
    const step = await writeSet(changes);
    step.reach = true;
    step.many = true;
    keepWritten(step);
    if (step.cells.length) {
      undos = withStep(undos, step);
      redos = [];
    }
    if (step.failures.length) markFailures(step);
    return step;
  }

  /**
   * Changes written through `onsetmany`: grouped by column and value, 500
   * keys a call, one call at a time, with progress and Cancel. A key in the
   * answer's `failed` is taken back with its message; a call that throws
   * fails its chunk, and stops the rest unless it's the column's own message.
   */
  async function writeSet(changes) {
    const groups = new Map();
    for (const c of changes) {
      if (same(c.value, c.row[c.col.key])) continue;
      const at = `${c.col.key}\u0000${JSON.stringify(c.value ?? null)}`;
      if (!groups.has(at)) groups.set(at, { col: c.col, value: c.value, rows: [] });
      groups.get(at).rows.push(c.row);
    }
    const total = [...groups.values()].reduce((n, g) => n + g.rows.length, 0);
    const step = { cells: [], failures: [], total, cancelled: false, rows: new Map() };
    if (total === 0) return step;
    const stop = { stopped: false };
    const shown = total > SHOWN_FROM;
    if (shown) {
      writingMany = { done: 0, total, stop };
      announced = words.saving(0, total);
    }
    let done = 0;
    try {
      outer: for (const { col, value, rows: list } of groups.values()) {
        for (let i = 0; i < list.length; i += CHUNK) {
          if (stop.stopped) break outer;
          const chunk = list.slice(i, i + CHUNK);
          const keys = chunk.map(keyText);
          const marks = new Map(keys.map((k) => [cellKey(k, col.key), { row: k, col: col.key, value, saved: false, at: null }]));
          overlay = new Map([...overlay, ...marks]);
          const busy = new Map(writing);
          for (const k of keys) busy.set(k, (busy.get(k) ?? 0) + 1);
          writing = busy;
          let failedKeys = new Map();
          let halt = false;
          try {
            const answer = await onsetmany(chunk.map(keyOf), { [col.key]: value });
            for (const [k, message] of Object.entries(answer?.failed ?? {})) failedKeys.set(String(k), message);
          } catch (error) {
            const why = failureOf(error, col.key);
            for (const k of keys) failedKeys.set(k, why.field ?? why.other);
            if (!why.field) {
              toast(words.saveFailed(col.label, why.other), { variant: "danger" });
              halt = true;
            }
          } finally {
            const next = new Map(writing);
            for (const k of keys) {
              const n = (next.get(k) ?? 1) - 1;
              if (n > 0) next.set(k, n);
              else next.delete(k);
            }
            writing = next;
          }
          const now = new Map(overlay);
          for (const [i2, row] of chunk.entries()) {
            const k = keys[i2];
            const at = cellKey(k, col.key);
            const mine = now.get(at) === marks.get(at);
            if (failedKeys.has(k)) {
              if (mine) now.delete(at);
              step.failures.push({ row: k, keys: [col.key], error: Object.assign(new Error(failedKeys.get(k)), { errors: { [col.key]: [failedKeys.get(k)] } }) });
            } else {
              if (mine) now.set(at, { ...marks.get(at), saved: true, at: local ? rows : live.value?.data });
              step.cells.push({ row: k, col: col.key, before: row[col.key] ?? null, after: value });
              step.rows.set(k, { ...row, [col.key]: value });
            }
          }
          overlay = now;
          done += chunk.length;
          if (shown && writingMany?.stop === stop) {
            writingMany = { ...writingMany, done };
            announced = words.saving(done, total);
          }
          if (halt) break outer;
        }
      }
    } finally {
      step.cancelled = stop.stopped;
      if (writingMany?.stop === stop) writingMany = null;
    }
    return step;
  }

  /** Stop the write of many under way: the rows not yet sent aren't. */
  function cancelSave() {
    if (writingMany) writingMany.stop.stopped = true;
  }

  /**
   * The user's change, written: a step to undo, and its failures marked on
   * their cells. `reach`: a set of the selection, whose undo reaches the
   * rows off the page (RFC 0080).
   */
  async function change(changes, { reach = false } = {}) {
    const step = await writeMany(changes);
    step.reach = reach;
    keepWritten(step);
    if (step.cells.length) {
      undos = withStep(undos, step);
      redos = [];
    }
    if (step.failures.length) markFailures(step);
    return step;
  }

  /** A failed row's cells marked with the message; the cursor on the first; one toast. */
  function markFailures(step) {
    const next = new Map(failed);
    for (const f of step.failures) {
      for (const k of f.keys) {
        const why = failureOf(f.error, k);
        next.set(cellKey(f.row, k), why.field ?? why.other);
      }
    }
    failed = next;
    if (step.total > 1) {
      const first = step.failures[0];
      void focusCell(first.row, first.keys[0]);
      toast(words.savedSome(step.failures.length, step.total), { variant: "danger" });
    }
  }

  /** A row's key as text, as the grid's cells have it. */
  const keyText = (row) => String(keyOf(row));
  /** The rows as the grid shows them: a folded group's aren't. */
  const shownRows = $derived(
    grouping && pageGroups ? pageGroups.flatMap((g) => (onPaper || printing || !foldedSet.has(g.key) ? g.rows : [])) : data,
  );
  /** A range's fixed corner, where it started; the cursor is the one that moves. */
  let corner = $state(null);
  /** The range, while there is one: its rows and columns, and their indices in the grid (`box`). */
  const range = $derived.by(() => {
    if (!gridMode || !corner || !cursorAt) return null;
    const keys = shownRows.map(keyText);
    const r0 = keys.indexOf(corner.row);
    const r1 = keys.indexOf(cursorAt.row);
    const c0 = cols.findIndex((c) => c.key === corner.col);
    const c1 = cols.findIndex((c) => c.key === cursorAt.col);
    if (r0 < 0 || r1 < 0 || c0 < 0 || c1 < 0 || (r0 === r1 && c0 === c1)) return null;
    const box = { r0: Math.min(r0, r1), r1: Math.max(r0, r1), c0: Math.min(c0, c1), c1: Math.max(c0, c1) };
    return { box, rows: shownRows.slice(box.r0, box.r1 + 1), cols: cols.slice(box.c0, box.c1 + 1) };
  });
  const inRange = $derived(range ? new Set(range.rows.flatMap((r) => range.cols.map((c) => cellKey(String(keyOf(r)), c.key)))) : null);
  // A new page, sort, search or filters ends the range.
  $effect(() => {
    void query;
    untrack(() => {
      corner = null;
      // The rows just added go into their places with the next page (RFC 0081).
      added = [];
    });
  });

  /** The range's size, said once it's moved. */
  async function sayRange() {
    await tick();
    if (range) announced = words.rangeSize(range.rows.length, range.cols.length);
  }

  /** Words joined as one message, the empty ones left out. */
  const sentence = (...parts) => parts.filter(Boolean).join(" ");

  /** ⌘C on a range: its cells, as the table copies rows. */
  function copyRange() {
    const text = tsvText(linesOf(range.rows, false, range.cols));
    void attempt(async () => {
      if (await hasSystem()) await clipboard.writeText(text);
      else await navigator.clipboard.writeText(text);
    }, words.copied);
  }

  /** Delete on a range: its editable cells emptied; a boolean can't be. */
  async function emptyRange() {
    const changes = [];
    let skipped = 0;
    for (const row of range.rows) {
      for (const col of range.cols) {
        if (!canEdit(row, col) || editKind(col) === "boolean") skipped++;
        else changes.push({ row, col, value: null });
      }
    }
    announced = sentence(words.emptiedCells(changes.length), skipped ? words.cantChange(skipped) : "");
    await change(changes);
  }

  /** ⌘D: the range's top row down its other rows; on one cell, the cell above. */
  async function fillDown() {
    if (!cursorAt) return;
    const changes = [];
    let skipped = 0;
    const take = (row, col, value) => {
      if (canEdit(row, col)) changes.push({ row, col, value: value ?? null });
      else skipped++;
    };
    if (range && range.rows.length > 1) {
      const [top, ...below] = range.rows;
      for (const row of below) for (const col of range.cols) take(row, col, top[col.key]);
    } else if (!range) {
      const at = shownRows.map(keyText).indexOf(cursorAt.row);
      const col = cols.find((c) => c.key === cursorAt.col);
      if (at < 1 || !col) return;
      take(shownRows[at], col, shownRows[at - 1][col.key]);
    } else return;
    announced = sentence(words.filled(changes.length), skipped ? words.cantChange(skipped) : "");
    await change(changes);
  }

  /**
   * A block pasted (the clipboard's text): from the cursor, or the range's
   * first cell, right and down. All of it or none: a value that doesn't
   * read writes nothing, and the cursor goes to it.
   */
  async function pasteText(text) {
    // On the new row, a line is a row (RFC 0081).
    if (cursorAt?.row === NEW) return pasteNewRows(text);
    const block = blockOf(text);
    if (block.length === 0 || !cursorAt) return;
    const keys = shownRows.map(keyText);
    const at = range ? { r: range.box.r0, c: range.box.c0 } : { r: keys.indexOf(cursorAt.row), c: cols.findIndex((c) => c.key === cursorAt.col) };
    if (at.r < 0 || at.c < 0) return;
    const { cells, overflow } = placed(block, at, range?.box ?? null, keys.length, cols.length);
    const yesNo = { yes: [words.yes], no: [words.no] };
    const changes = [];
    const lookups = [];
    let skipped = 0;
    for (const { r, c, text: value } of cells) {
      const row = shownRows[r];
      const col = cols[c];
      if (!canEdit(row, col)) {
        skipped++;
        continue;
      }
      const kind = editKind(col);
      // A related record's name is looked up below, before anything is written (RFC 0082).
      if (kind === "ref") {
        lookups.push({ row, col, text: value, at: keys[r] });
        continue;
      }
      const read = pastedValue(kind, value, col, yesNo);
      if (read === undefined) {
        corner = null;
        await focusCell(keys[r], col.key);
        const message = words.pasteRefused(rowName(row), col.label, whyNot(kind));
        announced = message;
        toast(message, { variant: "danger" });
        return;
      }
      changes.push({ row, col, value: read });
    }
    const named = await resolveRefs(lookups, (l) => rowName(l.row), (l) => focusCell(l.at, l.col.key));
    if (!named) return;
    for (const l of named) changes.push({ row: l.row, col: l.col, value: l.value });
    if (cells.length > 1) {
      const first = cells[0];
      const last = cells.at(-1);
      corner = { row: keys[last.r], col: cols[last.c].key };
      await focusCell(keys[first.r], cols[first.c].key);
    }
    const left = sentence(skipped ? words.cantChange(skipped) : "", overflow ? words.didntFit(overflow) : "");
    announced = sentence(words.pasted(changes.length), left);
    if (left) toast(sentence(words.pasted(changes.length), left));
    await change(changes);
  }

  /** ⌘V on a cell waits for the `paste` event; where the webview sends none, the shell's clipboard. */
  let pasteWait = null;
  function expectPaste() {
    clearTimeout(pasteWait);
    pasteWait = setTimeout(async () => {
      pasteWait = null;
      try {
        const text = (await hasSystem()) ? await clipboard.readText() : await navigator.clipboard.readText();
        if (text) await pasteText(text);
      } catch {
        // No clipboard to read: nothing is pasted.
      }
    }, 100);
  }
  function onCellPaste(event) {
    // In the editor, the input's own.
    if (event.target !== event.currentTarget) return;
    clearTimeout(pasteWait);
    pasteWait = null;
    event.preventDefault();
    void pasteText(event.clipboardData?.getData("text/plain") ?? "");
  }

  /** Undo the table's last change (⌘Z): the cells still as it left them. False when there was none. */
  export function undo() {
    return travel(true);
  }
  /** Do the last undone change again (⇧⌘Z, Ctrl+Y). */
  export function redo() {
    return travel(false);
  }
  /** Whether there's a change to undo, or to redo: for an app's own menu items. */
  export function canUndo() {
    return undos.length > 0;
  }
  export function canRedo() {
    return redos.length > 0;
  }

  /**
   * A step taken back (`back`) or done again: its values before written
   * where the table still shows its values after. The step that writes is
   * the other way's. The cursor goes to its first cell, and its cells are
   * the range.
   */
  async function travel(back) {
    const from = back ? undos : redos;
    const step = from.at(-1);
    if (!step) {
      announced = back ? words.nothingToUndo : words.nothingToRedo;
      return false;
    }
    if (back) undos = undos.slice(0, -1);
    else redos = redos.slice(0, -1);
    if (step.kind === "create") return travelCreate(step, back);
    if (step.kind === "delete") return travelDelete(step, back);
    const byKey = new Map(data.map((r) => [keyText(r), r]));
    // A set of the selection (RFC 0080) reaches past the page: a plain
    // array's rows as they are now, else as the set wrote them, with
    // nothing newer to compare with.
    const whole = step.reach && sorted ? new Map(sorted.map((r) => [keyText(r), r])) : null;
    const rowOf = (k) => byKey.get(k) ?? whole?.get(k) ?? (step.reach ? step.rows?.get(k) : undefined) ?? null;
    const shownOf = (rowKey, colKey) => {
      const row = rowOf(rowKey);
      return row ? { value: row[colKey] } : null;
    };
    const { back: cells, left } = undoing(step, shownOf, same);
    const changes = cells.flatMap(({ row: rowKey, col: colKey, value }) => {
      const row = rowOf(rowKey);
      const col = appCols.find((c) => c.key === colKey);
      return row && col ? [{ row, col, value }] : [];
    });
    if (changes.length) await showStep(changes);
    const wrote = step.many && typeof onsetmany === "function" && changes.length > 1 ? await writeSet(changes) : await writeMany(changes);
    wrote.many = step.many;
    wrote.reach = step.reach;
    keepWritten(wrote);
    if (wrote.cells.length) {
      if (back) redos = withStep(redos, wrote);
      else undos = withStep(undos, wrote);
    }
    if (wrote.failures.length) markFailures(wrote);
    const said = sentence((back ? words.undid : words.redid)(wrote.cells.length), left ? words.changedSince(left) : "");
    announced = said;
    if (left) toast(said);
    return true;
  }

  /** The cells of a step undone or redone: the range, the cursor on the first. */
  async function showStep(changes) {
    const keys = shownRows.map(keyText);
    const spots = changes
      .map(({ row, col }) => ({ r: keys.indexOf(String(keyOf(row))), c: cols.findIndex((c) => c.key === col.key) }))
      .filter(({ r, c }) => r >= 0 && c >= 0);
    if (spots.length === 0) return;
    const r0 = Math.min(...spots.map((p) => p.r));
    const r1 = Math.max(...spots.map((p) => p.r));
    const c0 = Math.min(...spots.map((p) => p.c));
    const c1 = Math.max(...spots.map((p) => p.c));
    corner = r0 === r1 && c0 === c1 ? null : { row: keys[r1], col: cols[c1].key };
    await focusCell(keys[r0], cols[c0].key);
  }

  /** Why a value doesn't read, by its column's kind. */
  const whyNot = (kind) => ({ number: words.notANumber, date: words.notADate, boolean: words.notYesNo })[kind] ?? words.notAnOption;

  // --- A value for the selected rows (RFC 0080) ---

  /** The kept rows of the selection follow what was written, so Copy and the foot's Selected line do. */
  function keepWritten(step) {
    if (!step.cells.length || keptRows.size === 0) return;
    const keys = new Map([...keptRows.keys()].map((k) => [String(k), k]));
    let next = null;
    for (const c of step.cells) {
      const k = keys.get(c.row);
      if (k === undefined) continue;
      next ??= new Map(keptRows);
      next.set(k, { ...next.get(k), [c.col]: c.after });
    }
    if (next) keptRows = next;
  }

  /** Whether a row is selected. */
  const isSelected = (row) => selecting && chosen.has(keyOf(row));

  /** The columns the selection may be set in: each with `edit`, shown or not, that a selected row may change. */
  const settable = $derived.by(() => {
    if (!gridMode || !selecting || selected.length === 0) return [];
    const list = selectedRows();
    return appCols.filter((col) => editKind(col) && list.some((row) => canEdit(row, col)));
  });

  /** The *Set* panel, while it's open: `{ col, text, error }`. */
  let setting = $state(null);
  const settingCol = $derived(setting ? (appCols.find((c) => c.key === setting.col) ?? null) : null);
  function openSet(col) {
    setting = { col: col.key, text: editKind(col) === "boolean" ? true : "", error: null };
  }
  // The panel goes with the selection.
  $effect(() => {
    if (selected.length === 0) untrack(() => (setting = null));
  });

  /** A value as the user reads it: an option's label, yes or no, "(empty)". */
  function valueText(col, value) {
    if (value === null || value === undefined || value === "") return words.emptyValue;
    const kind = editKind(col);
    if (kind === "ref") return refText(col, value);
    if (kind === "boolean") return value ? words.yes : words.no;
    if (kind === "options") return String(editOptions(col).find(([v]) => String(v) === String(value))?.[1] ?? value);
    return String(value);
  }

  /** The panel's *Set for n rows*: its value read, then set. */
  async function submitSet() {
    const col = settingCol;
    if (!col) return;
    const kind = editKind(col);
    const value = kind === "ref" ? (setting.value ?? null) : valueOf(kind, setting.text, col);
    if (value === undefined) {
      setting = { ...setting, error: whyNot(kind) };
      return;
    }
    if (await setSelected(col, value)) setting = null;
  }
  function onSetKey(event) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      setting = null;
    } else if (event.key === "Enter" && !event.isComposing && event.target instanceof HTMLInputElement) {
      event.preventDefault();
      void submitSet();
    }
  }

  /**
   * `value` in `col` for every selected row the table has, through the
   * write of many, as one step. Asked first when some aren't on the page.
   * False if the user said no.
   */
  async function setSelected(col, value) {
    const list = selectedRows();
    const missing = Math.max(0, selected.length - list.length);
    const here = new Set(data.map(keyText));
    const off = list.filter((r) => !here.has(keyText(r))).length;
    if (off > 0) {
      const ok = await confirm(words.setConfirm(col.label, valueText(col, value), list.length, off), { confirmLabel: words.set, cancelLabel: words.cancel });
      if (!ok) return false;
    }
    const changes = [];
    let skipped = 0;
    for (const row of list) {
      if (canEdit(row, col)) changes.push({ row, col, value });
      else skipped++;
    }
    // Many rows and a command that sets them at once: in chunks (RFC 0084).
    const step = typeof onsetmany === "function" && changes.length > 1 ? await setMany(changes) : await change(changes, { reach: true });
    const done = changes.length - step.failures.length;
    const left = sentence(skipped ? words.cantChange(skipped) : "", missing ? words.notLoaded(missing) : "");
    announced = sentence(words.setDone(col.label, done), left);
    if (!step.failures.length) toast(announced, { variant: left ? "default" : "success" });
    return true;
  }

  /** ⌘Enter in a cell's editor on a selected row: its value for every selected row. */
  async function commitToSelected() {
    const e = editing;
    const row = data.find((r) => keyText(r) === e.row);
    const col = appCols.find((c) => c.key === e.col);
    if (!row || !col) return;
    const kind = editKind(col);
    const value = valueOf(kind, e.text, col);
    if (value === undefined) {
      editing = { ...e, error: whyNot(kind) };
      return;
    }
    editing = null;
    await focusCell(e.row, e.col);
    await setSelected(col, value);
  }

  // --- A new row (RFC 0081) ---

  /** What's been typed in the new row, by column. */
  let newDraft = $state.raw({});
  /** The new row being made: its cells wait. */
  let creatingNew = $state(false);
  /** The rows made here, kept at the end of the page until it changes: `{ key, row }`. */
  let added = $state.raw([]);
  /** The group the focus was last in, for a new row's default. */
  let lastGroup = $state(undefined);
  /** The new row's defaults: a one-value options filter, the group, the app's `newRow`. */
  const defaults = $derived(adding ? newDefaults(appCols, query, { group: grouping, groupValue: lastGroup, newRow }) : {});
  /** The new row as it's shown: the defaults, what's typed, and its key. */
  const newRowObj = $derived({ ...defaults, ...newDraft, [key]: NEW });
  /** The rows just added that the page doesn't have (a plain array's go where the app puts them). */
  const addedShown = $derived.by(() => {
    if (added.length === 0) return [];
    const there = new Set((local ? (rows ?? []) : data).map(keyText));
    return added.filter((a) => !there.has(a.key));
  });

  /** A body cell takes the focus: the cursor, and its group for a new row. */
  function onCellFocus(row, col) {
    cursor = { row: keyText(row), col: col.key };
    if (grouping) lastGroup = row[grouping];
  }

  /** A value typed in the new row: kept in its draft, its mark gone. */
  function setDraft(colKey, value) {
    newDraft = { ...newDraft, [colKey]: value };
    const at = cellKey(NEW, colKey);
    if (failed.has(at)) {
      const next = new Map(failed);
      next.delete(at);
      failed = next;
    }
  }

  /** The new row's marks gone. */
  function clearNewMarks() {
    if (![...failed.keys()].some((k) => k.startsWith(`${NEW}\u0000`))) return;
    failed = new Map([...failed].filter(([k]) => !k.startsWith(`${NEW}\u0000`)));
  }

  /** Esc in the new row: what was typed is dropped. */
  function dropDraft() {
    newDraft = {};
    clearNewMarks();
    announced = words.draftDropped;
  }

  /** Focus leaving the new row makes it, once the focus has settled elsewhere (not a window switch). */
  function onNewRowOut() {
    setTimeout(() => {
      const tr = root?.querySelector("tr.new-row");
      if (!tr || tr.contains(document.activeElement) || editing?.row === NEW) return;
      void createDraft();
    }, 0);
  }

  /** The new row made through `oncreate`, its draft and the defaults; a failure keeps it, said on its cells. */
  async function createDraft() {
    if (creatingNew || !adding || editing?.row === NEW || Object.keys(newDraft).length === 0) return;
    const values = { ...defaults, ...newDraft };
    creatingNew = true;
    let result;
    try {
      result = await makeRows([values]);
    } finally {
      creatingNew = false;
    }
    if (result.failures.length) {
      failedDraft(result.failures[0]);
      return;
    }
    newDraft = {};
    clearNewMarks();
    announced = words.addedRows(1);
  }

  /**
   * Rows made, one `oncreate` each, in order: with progress and Cancel past
   * 20. The rows made are kept at the end; with `ondelete`, they're a step
   * to undo.
   */
  async function makeRows(list, { history = true } = {}) {
    const made = [];
    const failures = [];
    const stop = { stopped: false };
    const shown = list.length > SHOWN_FROM;
    if (shown) {
      writingMany = { done: 0, total: list.length, stop, adding: true };
      announced = words.adding(0, list.length);
    }
    try {
      for (let i = 0; i < list.length && !stop.stopped; i++) {
        const values = list[i];
        try {
          const row = await oncreate({ ...values });
          const real = row && typeof row === "object" && keyOf(row) !== undefined && keyOf(row) !== null ? row : null;
          made.push({ row: real, values });
          if (real) added = [...added, { key: keyText(real), row: real }];
        } catch (error) {
          failures.push({ values, error });
        }
        if (shown && writingMany?.stop === stop) writingMany = { ...writingMany, done: i + 1 };
      }
    } finally {
      if (writingMany?.stop === stop) writingMany = null;
    }
    if (history && made.length && typeof ondelete === "function" && made.every((m) => m.row)) {
      undos = withStep(undos, { kind: "create", made });
      redos = [];
    }
    return { made, failures };
  }

  /** A row that wasn't made: its values back in the new row, the messages on its cells, the first one edited. */
  function failedDraft({ values, error }) {
    newDraft = { ...values };
    const bag = error && typeof error.errors === "object" && error.errors ? error.errors : null;
    if (!bag) {
      toast(words.notAdded(failureOf(error, "").other), { variant: "danger" });
      return;
    }
    const here = new Set(cols.filter((c) => createKind(c)).map((c) => c.key));
    const next = new Map(failed);
    let first = null;
    let elsewhere = null;
    for (const [k, list] of Object.entries(bag)) {
      const message = Array.isArray(list) ? list[0] : String(list);
      if (here.has(k)) {
        first ??= { k, message };
        next.set(cellKey(NEW, k), message);
      } else elsewhere ??= message;
    }
    failed = next;
    if (first) {
      const col = appCols.find((c) => c.key === first.k);
      const kind = createKind(col);
      if (kind === "boolean") void focusCell(NEW, first.k);
      else {
        cursor = { row: NEW, col: first.k };
        editing = { row: NEW, col: first.k, text: textOf(kind, values[first.k]), error: first.message, typed: true };
      }
    }
    if (elsewhere) toast(words.notAdded(elsewhere), { variant: "danger" });
  }

  /** A paste on the new row: a row a line, read all or none, asked first past 20. */
  async function pasteNewRows(text) {
    const block = blockOf(text);
    if (block.length === 0) return;
    const start = cols.findIndex((c) => c.key === cursorAt.col);
    const yesNo = { yes: [words.yes], no: [words.no] };
    const lines = [];
    const lookups = [];
    for (const [i, line] of block.entries()) {
      const values = {};
      for (const [j, value] of line.entries()) {
        const col = cols[start + j];
        if (!col) break;
        const kind = createKind(col);
        if (!kind) continue;
        if (kind === "ref") {
          lookups.push({ values, col, text: value, line: i + 1 });
          continue;
        }
        const read = pastedValue(kind, value, col, yesNo);
        if (read === undefined) {
          await focusCell(NEW, col.key);
          const message = words.pasteRefused(words.line(i + 1), col.label, whyNot(kind));
          announced = message;
          toast(message, { variant: "danger" });
          return;
        }
        values[col.key] = read;
      }
      lines.push(values);
    }
    const named = await resolveRefs(lookups, (l) => words.line(l.line), (l) => focusCell(NEW, l.col.key));
    if (!named) return;
    for (const l of named) l.values[l.col.key] = l.value;
    for (let i = 0; i < lines.length; i++) lines[i] = { ...defaults, ...lines[i] };
    if (lines.length > SHOWN_FROM && !(await confirm(words.addRows(lines.length), { confirmLabel: words.add, cancelLabel: words.cancel }))) return;
    const { made, failures } = await makeRows(lines);
    announced = words.addedRows(made.length);
    if (failures.length) {
      toast(words.addedSome(made.length, failures.length), { variant: "danger" });
      failedDraft(failures[0]);
    }
  }

  /** Undo of rows made: removed through `ondelete`, asked first past one; redo makes them again. */
  async function travelCreate(step, back) {
    if (!back) {
      const { made } = await makeRows(step.values, { history: false });
      if (made.length && made.every((m) => m.row)) undos = withStep(undos, { kind: "create", made });
      announced = words.addedRows(made.length);
      return true;
    }
    const n = step.made.length;
    if (n > 1 && !(await confirm(words.removeAdded(n), { confirmLabel: words.remove, cancelLabel: words.cancel }))) {
      undos = withStep(undos, step);
      return false;
    }
    let removed = 0;
    for (const m of step.made) {
      try {
        await ondelete(m.row);
        removed++;
      } catch (error) {
        toast(words.notRemoved(failureOf(error, "").other), { variant: "danger" });
      }
    }
    const gone = new Set(step.made.map((m) => keyText(m.row)));
    added = added.filter((a) => !gone.has(a.key));
    redos = withStep(redos, { kind: "create", values: step.made.map((m) => m.values) });
    announced = words.removed(removed);
    return true;
  }

  // --- A related record in a cell (RFC 0082) ---

  /** The columns with a `ref`. */
  const refCols = $derived(appCols.filter((c) => refOf(c)));
  /** The names of the keys the table has shown, by column and key; null for a key not found. */
  let refNames = $state.raw(new Map());
  /** The keys being found now, so each is asked once. */
  const asking = new Set();
  const blankId = (id) => id === null || id === undefined || id === "";
  /** A key's name in a `ref` column, or null while it isn't known. */
  function refName(col, id) {
    return blankId(id) ? null : (refNames.get(nameKey(col.key, id)) ?? null);
  }
  /** A `ref` cell's text: its name, else its key. */
  function refText(col, id) {
    return refName(col, id) ?? (blankId(id) ? "" : String(id));
  }
  /** A name the table learned (a pick, a search), kept for its key. */
  function keepName(col, id, name) {
    if (blankId(id) || name === null || name === undefined) return;
    if (refNames.get(nameKey(col.key, id)) === name) return;
    refNames = new Map(refNames).set(nameKey(col.key, id), name);
  }
  /** A row's text for the search: a related record's key and name. */
  function searchText(row, col) {
    const value = row[col.key];
    return refOf(col) ? `${value ?? ""} ${refName(col, value) ?? ""}` : String(value ?? "");
  }
  // The names of the keys the table shows, found once each.
  $effect(() => {
    if (refCols.length === 0) return;
    const list = local ? (rows ?? []) : [...data, ...addedShown.map((a) => a.row)];
    const known = refNames;
    for (const col of refCols) {
      const ids = [];
      // A filter's keys (a view's, a query's) are named too (RFC 0083).
      const filtered = kindOf(col) === "ref" && Array.isArray(active[col.key]) ? active[col.key].map((id) => ({ [col.key]: id })) : [];
      for (const r of adding ? [...list, newRowObj, ...filtered] : [...list, ...filtered]) {
        const id = r?.[col.key];
        if (blankId(id)) continue;
        const k = nameKey(col.key, id);
        if (known.has(k) || asking.has(k)) continue;
        asking.add(k);
        ids.push(id);
      }
      if (ids.length === 0) continue;
      void findNames(refOf(col), ids).then((found) => {
        const next = new Map(refNames);
        for (const [id, name] of found) {
          next.set(nameKey(col.key, id), name);
          asking.delete(nameKey(col.key, id));
        }
        refNames = next;
      });
    }
  });

  /**
   * Pasted names looked up (`{ col, text, … }`), each name once: the ones
   * found with their `value`, or null (nothing written) when one isn't
   * found, or is more than one record, which is said, there.
   */
  async function resolveRefs(list, whereOf, goTo) {
    if (list.length === 0) return [];
    const byCol = new Map();
    for (const l of list) byCol.set(l.col.key, [...(byCol.get(l.col.key) ?? []), l]);
    const answers = new Map();
    await Promise.all(
      [...byCol.values()].map(async (items) => {
        const col = items[0].col;
        answers.set(col.key, await lookUpAll(refOf(col), items.map((l) => l.text)));
      }),
    );
    const out = [];
    for (const l of list) {
      const found = answers.get(l.col.key).get(l.text);
      if (found.none || found.many) {
        corner = null;
        await goTo(l);
        const why = found.many ? words.refMany(String(l.text).trim()) : words.refNotFound(String(l.text).trim());
        const message = words.pasteRefused(whereOf(l), l.col.label, why);
        announced = message;
        toast(message, { variant: "danger" });
        return null;
      }
      keepName(l.col, found.value, found.name);
      out.push({ ...l, value: found.value });
    }
    return out;
  }

  /** A related record's editor takes the focus in its input. */
  function takeRef(node) {
    node.querySelector("input")?.focus();
  }
  /** Its keys, once the list's own are done: Esc leaves it, Enter and Tab save. */
  function onRefKey(event) {
    if (event.defaultPrevented || event.isComposing) return;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      cancelEdit();
    } else if (event.key === "Tab") {
      event.preventDefault();
      void commit(event.shiftKey ? "prev" : "next");
    } else if (event.key === "Enter") {
      event.preventDefault();
      void commit("down");
    }
  }

  // --- The keys, shown (RFC 0085) ---

  /** The keys that work in this table, by what it does: the sheet (⌘/) lists them while the focus is in it. */
  const tableKeys = $derived.by(() => {
    const out = [];
    const add = (keys, label, when) => out.push(when ? { keys, label, when } : { keys, label });
    if (gridMode) {
      add(["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"], words.keyCells);
      add(["Home", "End"], words.keyRowEnds);
      if (writes || adding) {
        add(["Enter", "F2"], words.keyEdit);
        add("Enter", words.keySaveDown, words.whileEditing);
        add(["Tab", "Shift+Tab"], words.keySaveNext, words.whileEditing);
        add("Esc", words.keyLeave, words.whileEditing);
        add(["Delete", "Backspace"], words.keyEmpty);
        add("Space", words.keyToggle, words.onACheckbox);
        add(["Shift+ArrowUp", "Shift+ArrowDown"], words.keyRange);
        add("Mod+V", words.keyPaste);
        add("Mod+D", words.keyFill);
        add("Mod+Z", words.keyUndo);
        add(apple ? "Mod+Shift+Z" : ["Mod+Shift+Z", "Ctrl+Y"], words.keyRedo);
      }
      if (selecting && writes) add("Mod+Enter", words.keySetSelected, words.whileEditingSelected);
      if (adding) {
        add("Mod+Enter", words.keyAddRow, words.inNewRow);
        add("Esc", words.keyClearRow, words.inNewRow);
      }
    } else if (onrowclick || selecting || preview) {
      add(["ArrowUp", "ArrowDown"], words.keyRows);
      if (onrowclick) add("Enter", words.keyOpen);
    }
    if (selecting) {
      add("Space", words.keySelect);
      add("Mod+A", words.keySelectAll);
      add("Esc", words.keyClearSelection);
    }
    if (preview) add(selecting ? "Mod+Y" : "Space", words.keyQuickLook);
    if (exportable) {
      add("Mod+C", words.keyCopy);
      add("Shift+F10", words.keyMenu);
    }
    return out;
  });
  $effect(() => {
    if (!root || tableKeys.length === 0) return;
    return registerShortcuts(`${uid}-keys`, tableKeys, { title: label ?? words.thisTable, element: root });
  });

  // --- Many rows deleted (RFC 0087) ---

  /** Keys just deleted, out of the view until the rows come without them. */
  let gone = $state.raw(new Set());
  $effect(() => {
    // The app's rows, or a live page's: not `local`, which `gone` changes.
    void rows;
    void live.value?.data;
    untrack(() => {
      if (gone.size) gone = new Set();
    });
  });

  /**
   * The selection's Delete: asked once, with how many and whether they can
   * be restored; then 500 keys a call to `ondeletemany`, with progress and
   * Cancel. The deleted leave the selection and the view; the ones that
   * weren't stay selected, said.
   */
  async function deleteSelected() {
    const list = selectedRows();
    const have = new Set(list.map(keyText));
    const unseen = selected.filter((k) => !have.has(String(k)));
    const may = typeof deletable === "function" ? list.filter((r) => deletable(r)) : list;
    const kept = list.length - may.length;
    const ids = [...may.map(keyOf), ...unseen];
    if (ids.length === 0) {
      toast(words.cantDelete(kept), { variant: "danger" });
      return;
    }
    const ask = sentence((softDeletes ? words.deleteAskSoft : words.deleteAsk)(ids.length), kept ? words.cantDelete(kept) : "");
    if (!(await confirm(ask, { confirmLabel: words.deleteSelected, cancelLabel: words.cancel, danger: true }))) return;
    const { done, failed } = await inChunks(ids, ondeletemany, "deleting");
    leave(new Set(done.keys()));
    // With a restore, the delete is a step for ⌘Z (RFC 0088).
    const undoable = typeof onrestoremany === "function" && done.size > 0;
    if (undoable) {
      undos = withStep(undos, { kind: "delete", ids: [...done.values()] });
      redos = [];
    }
    const left = failed.size ? words.notDeleted(failed.size) : "";
    announced = sentence(words.deletedRows(done.size), left);
    if (failed.size) toast(sentence(announced, [...failed.values()][0] ?? ""), { variant: "danger" });
    else toast(sentence(announced, undoable ? words.undoHint(apple ? "⌘Z" : "Ctrl+Z") : ""), { variant: "success" });
  }

  // --- The trash (RFC 0088) ---

  /** A trash: soft-deleted rows seen, restored, and a delete undone. */
  const hasTrash = $derived(!!trash || typeof onrestoremany === "function");
  const inTrash = $derived(hasTrash && query?.trashed === "only");
  /** When a row was deleted: unix seconds (an Elyra model's), or a date (Laravel's). */
  const deletedText = (value) => {
    if (value === null || value === undefined || value === "") return "";
    const date = typeof value === "number" ? new Date(value * 1000) : new Date(value);
    return Number.isNaN(date.getTime()) ? String(value) : date.toLocaleString(appLocale());
  };
  /** The Views menu's Trash: the deleted rows, the list read-only. */
  function enterTrash() {
    corner = null;
    applied = null;
    view = null;
    query = { ...query, trashed: "only", page: 1 };
  }

  /**
   * `ids` sent to `call` 500 at a time, one call at a time, with progress
   * (`what`: "deleting", "restoring") and Cancel past 20. The keys done and
   * the ones that failed, with why; a call that throws stops the rest.
   */
  async function inChunks(ids, call, what) {
    const stop = { stopped: false };
    const shown = ids.length > SHOWN_FROM;
    if (shown) {
      writingMany = { done: 0, total: ids.length, stop, [what]: true };
      announced = words[what](0, ids.length);
    }
    const done = new Map();
    const failed = new Map();
    let count = 0;
    try {
      for (let i = 0; i < ids.length && !stop.stopped; i += CHUNK) {
        const chunk = ids.slice(i, i + CHUNK);
        try {
          const answer = await call(chunk);
          const refused = answer?.failed ?? {};
          for (const k of chunk) {
            if (String(k) in refused) failed.set(String(k), refused[String(k)]);
            else done.set(String(k), k);
          }
        } catch (error) {
          const why = failureOf(error, "").other;
          for (const k of chunk) failed.set(String(k), why);
          stop.stopped = true;
        }
        count += chunk.length;
        if (shown && writingMany?.stop === stop) {
          writingMany = { ...writingMany, done: count };
          announced = words[what](count, ids.length);
        }
      }
    } finally {
      if (writingMany?.stop === stop) writingMany = null;
    }
    return { done, failed };
  }

  /** The keys out of the view and the selection: deleted, or restored out of the trash. */
  function leave(keys) {
    if (keys.size === 0) return;
    gone = new Set([...gone, ...keys]);
    selected = selected.filter((k) => !keys.has(String(k)));
    if (keptRows.size) keptRows = new Map([...keptRows].filter(([k]) => !keys.has(String(k))));
  }

  /** The trash's Restore: the selected back, 500 at a time, without a question. */
  async function restoreSelected() {
    const ids = [...selected];
    if (ids.length === 0) return;
    const { done, failed } = await inChunks(ids, onrestoremany, "restoring");
    leave(new Set(done.keys()));
    const said = sentence(words.restoredRows(done.size), failed.size ? words.notRestored(failed.size) : "");
    announced = said;
    if (failed.size) toast(sentence(said, [...failed.values()][0] ?? ""), { variant: "danger" });
    else toast(said, { variant: "success" });
  }

  /** A delete undone: its rows restored; done again, deleted again. */
  async function travelDelete(step, back) {
    const call = back ? onrestoremany : ondeletemany;
    const { done } = await inChunks(step.ids, call, back ? "restoring" : "deleting");
    const keys = new Set(done.keys());
    if (back) {
      // Back in the list: out of the hidden ones, so they show as soon as they're there.
      gone = new Set([...gone].filter((k) => !keys.has(k)));
      redos = withStep(redos, { kind: "delete", ids: [...done.values()] });
      announced = words.restoredRows(done.size);
    } else {
      leave(keys);
      undos = withStep(undos, { kind: "delete", ids: [...done.values()] });
      announced = words.deletedRows(done.size);
    }
    return true;
  }

  /** Whether this is an Apple platform, where redo is ⇧⌘Z only. */
  const apple = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent || "");

  /** The keys of many cells (RFC 0079): true if it was one of them. */
  function manyKeys(event) {
    const k = event.key.toLowerCase();
    const mod = (event.metaKey || event.ctrlKey) && !event.altKey;
    if (mod && k === "z") {
      event.preventDefault();
      void (event.shiftKey ? redo() : undo());
      return true;
    }
    // Ctrl+Y redoes on Windows and Linux, where it isn't Quick Look (`preview` with `select`).
    if (event.ctrlKey && !event.metaKey && !event.altKey && !event.shiftKey && k === "y" && !apple && !(preview && selecting)) {
      event.preventDefault();
      void redo();
      return true;
    }
    if (mod && !event.shiftKey && k === "d") {
      event.preventDefault();
      void fillDown();
      return true;
    }
    if (mod && !event.shiftKey && k === "v") {
      // The paste event brings the text; not prevented, so it comes.
      expectPaste();
      return true;
    }
    if (range && mod && k === "c" && exportable && !textSelected()) {
      event.preventDefault();
      copyRange();
      return true;
    }
    if (range && (event.key === "Delete" || event.key === "Backspace")) {
      event.preventDefault();
      void emptyRange();
      return true;
    }
    if (corner && event.key === "Escape") {
      event.preventDefault();
      corner = null;
      return true;
    }
    return false;
  }

  /** The keys of a cell in the grid; the rest are the row's. */
  function onCellKey(event, row, index, col) {
    // Keys in the editor, the checkbox or a button in the cell are theirs.
    if (event.target !== event.currentTarget) return;
    const td = event.currentTarget;
    const k = event.key;
    const kind = kindIn(row, col);
    const here = canEdit(row, col);
    if (manyKeys(event)) return;
    // ⌘Enter in the new row makes it at once (RFC 0081).
    if (isNew(row) && k === "Enter" && (event.metaKey || event.ctrlKey)) {
      event.preventDefault();
      void createDraft();
      return;
    }
    // With Shift, the moves mark a range from where they started (RFC 0079).
    const go = (target) => {
      event.preventDefault();
      if (!target) return;
      if (event.shiftKey) corner ??= { row: String(keyOf(row)), col: col.key };
      else corner = null;
      void focusCell(...target).then(sayRange);
    };
    if (k === "ArrowDown" || k === "ArrowUp") return go(stepCell(td, k === "ArrowDown" ? 1 : -1, true));
    if ((k === "ArrowLeft" || k === "ArrowRight") && !event.altKey) return go(stepCell(td, k === "ArrowRight" ? 1 : -1, false));
    if ((k === "Home" || k === "End") && !event.metaKey && !event.ctrlKey) {
      const tds = [...td.closest("tr").querySelectorAll("td[data-col]")];
      const to = k === "Home" ? tds[0] : tds.at(-1);
      return go(to ? [td.closest("tr").dataset.key, to.dataset.col] : null);
    }
    if (here && kind !== "boolean") {
      if (k === "Enter" || k === "F2") {
        event.preventDefault();
        startEdit(row, col);
        return;
      }
      if ((kind === "text" || kind === "number") && typesOver(event)) {
        event.preventDefault();
        startEdit(row, col, k);
        return;
      }
      if (k === "Delete" || k === "Backspace") {
        event.preventDefault();
        if (!same(null, row[col.key])) void write(row, col, null, "");
        announced = words.emptied(col.label);
        return;
      }
    }
    // On a selected row's boolean, ⌘Enter or ⌘Space: its new value for every selected row (RFC 0080).
    if (here && kind === "boolean" && (k === " " || k === "Enter") && (event.metaKey || event.ctrlKey) && isSelected(row) && selected.length > 1) {
      event.preventDefault();
      void setSelected(col, !row[col.key]);
      return;
    }
    if (here && kind === "boolean" && k === " ") {
      event.preventDefault();
      void write(row, col, !row[col.key]);
      return;
    }
    if (isNew(row)) {
      // Esc drops what was typed in it; the row's other keys aren't the new row's.
      if (k === "Escape" && Object.keys(newDraft).length) {
        event.preventDefault();
        dropDraft();
      }
      return;
    }
    rowKeys(event, row, index);
  }

  /** The editor's keys: Enter saves and goes down, Tab across, Esc leaves it. */
  function onEditorKey(event) {
    if (event.isComposing) return;
    // ⌘Enter on a selected row: the value for every selected row (RFC 0080).
    // ⌘Enter in the new row's editor: saved, and the row made (RFC 0081).
    if (event.key === "Enter" && (event.metaKey || event.ctrlKey) && editing?.row === NEW) {
      event.preventDefault();
      void commit(null).then(() => (editing ? undefined : createDraft()));
      return;
    }
    if (event.key === "Enter" && (event.metaKey || event.ctrlKey) && editing) {
      const row = data.find((r) => keyText(r) === editing.row);
      if (row && isSelected(row) && selected.length > 1) {
        event.preventDefault();
        void commitToSelected();
        return;
      }
    }
    if (event.key === "Enter") {
      event.preventDefault();
      void commit("down");
    } else if (event.key === "Tab") {
      event.preventDefault();
      void commit(event.shiftKey ? "prev" : "next");
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      cancelEdit();
    }
  }

  /** Focus leaving the cell saves it, where the user went. */
  function onEditorOut(event) {
    if (!editing) return;
    const cell = event.currentTarget.closest("td");
    if (event.relatedTarget instanceof Node && cell?.contains(event.relatedTarget)) return;
    void commit(null, false);
  }

  /** The *Set* panel's editor takes the focus (RFC 0080). */
  function grab(node) {
    node.focus();
  }

  /** The editor takes the focus, its text selected unless it was typed over. */
  function takeFocus(node) {
    node.focus();
    try {
      if (!editing?.typed) node.select?.();
      else node.setSelectionRange?.(node.value.length, node.value.length);
    } catch {
      // A date input has no selection.
    }
  }

  /**
   * A click on an editable cell is its own: it doesn't open or select the
   * row. A Shift-click marks a range from the cursor (RFC 0079).
   */
  function onCellClick(event, row, col) {
    const at = { row: String(keyOf(row)), col: col.key };
    if (event.shiftKey) {
      event.stopPropagation();
      corner ??= cursorAt ?? at;
      void focusCell(at.row, at.col).then(sayRange);
      return;
    }
    corner = null;
    if (!canEdit(row, col)) return;
    event.stopPropagation();
    cursor = at;
  }

  function sortBy(col) {
    if (!col.sortable) return;
    const direction = query.sort === col.key && query.direction !== "desc" ? "desc" : "asc";
    query = { ...query, sort: col.key, direction, page: 1 };
  }

  let typing;
  function onSearch(event) {
    const value = event.currentTarget.value;
    clearTimeout(typing);
    typing = setTimeout(() => (query = { ...query, search: value, page: 1 }), rows ? 0 : 250);
  }

  // Quick Look (RFC 0041): this table opened it, and it follows the rows.
  let looking = $state(false);
  $effect(() => quickLook.subscribe((q) => { if (!q.open) looking = false; }));
  $effect(() => () => { if (looking) void quickLook.hide().catch(() => {}); });
  const look = (row) => {
    const route = preview?.(row);
    if (!route) return;
    looking = true;
    void quickLook.show(route).catch(() => { looking = false; });
  };

  // Esc closes it wherever the focus is in the window (the search field, a
  // row's checkbox, the toolbar), not only on a row: its window never takes
  // the focus. Not while a dialog, menu or list that Esc is for is open.
  function onWindowKey(event) {
    // Esc in the table stops a fetch of every row (RFC 0073).
    if (fetching && event.key === "Escape" && !event.defaultPrevented && root?.contains(document.activeElement)) {
      event.preventDefault();
      cancelFetch();
      return;
    }
    // And a write of many (RFC 0079).
    if (writingMany && event.key === "Escape" && !event.defaultPrevented && root?.contains(document.activeElement)) {
      event.preventDefault();
      cancelSave();
      return;
    }
    if (!looking || event.key !== "Escape" || event.defaultPrevented || event.isComposing) return;
    const target = event.target instanceof Element ? event.target : null;
    const owned = '[role="dialog"], dialog, [role="menu"], [role="listbox"], [aria-modal="true"]';
    if (target?.closest(owned) || document.querySelector('dialog[open], [aria-modal="true"]')) return;
    event.preventDefault();
    looking = false;
    void quickLook.hide().catch(() => {});
  }

  function onRowKey(event, row, index) {
    // Keys on what's inside the row (its checkbox, its buttons) are theirs.
    if (event.target !== event.currentTarget) return;
    rowKeys(event, row, index);
  }

  /** A row's keys: on the row, or on a cell of the grid (RFC 0078). */
  function rowKeys(event, row, index) {
    if (exportKeys(event, row)) return;
    // Space previews, or ⌘Y / Ctrl+Y where Space selects.
    const previewKey = preview && (selecting
      ? event.key.toLowerCase() === "y" && (event.metaKey || event.ctrlKey)
      : event.key === " ");
    if (previewKey) {
      event.preventDefault();
      if (looking) {
        looking = false;
        void quickLook.hide().catch(() => {});
      } else {
        look(row);
      }
    } else if (looking && event.key === "Escape") {
      event.preventDefault();
      looking = false;
      void quickLook.hide().catch(() => {});
    } else if (selecting && event.key === " ") {
      event.preventDefault();
      toggle(index, event);
    } else if (selecting && event.key.toLowerCase() === "a" && (event.metaKey || event.ctrlKey)) {
      event.preventDefault();
      // The page; pressed again with it selected, every match (RFC 0077).
      if (offerEvery) onSelectEvery();
      else mark(pageKeys, true);
    } else if (selecting && event.key === "Escape" && selected.length) {
      event.preventDefault();
      clear();
    } else if (event.key === "Enter" || (event.key === " " && !preview)) {
      event.preventDefault();
      onrowclick?.(row);
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      // The next row, or a group's header, across the groups.
      const next = stepFrom(event.currentTarget, event.key === "ArrowDown" ? 1 : -1);
      next?.focus();
      const nextRow = next?.dataset?.row != null ? data[Number(next.dataset.row)] : null;
      if (looking && nextRow) look(nextRow);
    } else if (grouping && event.key === "ArrowLeft") {
      // ← goes to the row's group's header (RFC 0074).
      const head = event.currentTarget.closest("tbody")?.querySelector(".fold");
      if (head) {
        event.preventDefault();
        head.focus();
      }
    }
  }

  /** What ↑/↓ move through: the rows that take focus, and the groups' headers. */
  function navigables() {
    if (!root) return [];
    return [...root.querySelectorAll("tbody tr")].flatMap((tr) =>
      tr.classList.contains("group-head")
        ? [tr.querySelector(".fold")].filter(Boolean)
        : tr.hasAttribute("tabindex")
          ? [tr]
          : gridMode && tr.dataset.key
            ? [tr.querySelector("td[data-col]")].filter(Boolean)
            : [],
    );
  }
  const stepFrom = (at, by) => {
    const list = navigables();
    const i = list.indexOf(at);
    return i < 0 ? null : list[i + by] ?? null;
  };

  /** While the window prints, every group is unfolded: paper can't unfold one. */
  let printing = $state(false);

  /** The groups folded, by their keys, for the column grouped by. */
  let folded = $state([]);
  const foldedSet = $derived(new Set(folded));
  // Kept with `persist`, every grouping's own: `{ [column]: [key, …] }`.
  const foldKey = $derived(persist ? `elyra-ui.table.${persist}.groups` : null);
  let keptFolds = {};
  $effect(() => {
    const now = grouping;
    const at = foldKey;
    folded = [];
    if (!now || !at) return;
    let live = true;
    Promise.resolve()
      .then(() => store.get(at))
      .then((saved) => {
        if (!live || !saved || typeof saved !== "object" || Array.isArray(saved)) return;
        keptFolds = saved;
        if (Array.isArray(saved[now])) folded = saved[now].map(String);
      })
      .catch(() => {});
    return () => (live = false);
  });

  /** Fold or unfold a group; with Alt, every group to the same. */
  function fold(g, event, to = !foldedSet.has(g.key)) {
    const keys = event?.altKey ? (pageGroups ?? []).map((x) => x.key) : [g.key];
    const next = new Set(folded);
    for (const k of keys) to ? next.add(k) : next.delete(k);
    folded = [...next];
    announced = event?.altKey ? (to ? words.allFolded : words.allUnfolded) : to ? words.folded(groupName(g)) : words.unfolded(groupName(g));
    if (foldKey && grouping) {
      keptFolds = { ...keptFolds, [grouping]: folded };
      const at = foldKey;
      const value = $state.snapshot(keptFolds);
      Promise.resolve().then(() => store.set(at, value)).catch(() => {});
    }
  }

  function onFoldKey(event, g) {
    if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
      event.preventDefault();
      fold(g, event, event.key === "ArrowLeft");
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      stepFrom(event.currentTarget, event.key === "ArrowDown" ? 1 : -1)?.focus();
    }
  }

  /** A group's name: its value as the column shows it, or "(None)". */
  function groupName(g) {
    if (g.key === "" || !groupCol) return words.noGroup;
    // A column with its options (RFC 0069) names a value by its label: "Yes", not "true".
    const option = Array.isArray(groupCol.filter?.options) ? groupCol.filter.options.find(([v]) => groupKey(v) === g.key) : null;
    if (option) return String(option[1]);
    const text = groupCol.format ? groupCol.format(g.value, g.rows[0]) : g.value;
    return text === null || text === undefined || text === "" ? words.noGroup : String(text);
  }

  /** Group by a column, or with null not at all: the user's, in `query`. */
  function groupBy(keyName) {
    query = { ...query, group: keyName ?? null, page: 1 };
    const col = appCols.find((c) => c.key === keyName);
    announced = col ? words.groupedBy(col.label) : words.ungrouped;
  }

  // --- Pinned columns (RFC 0075) ---

  /** The header row and the scroll area, measured for the pins' offsets. */
  let headRow = $state();
  let scroller = $state();
  /** Each header cell's width by its column's key (`__pick` the checkboxes'), and the visible width. */
  let headWidths = $state({});
  let viewWidth = $state(0);
  /** Where the table is scrolled: past its start, at its end, wider than its view. */
  let scrolled = $state(false);
  let atEnd = $state(true);
  let overflowing = $state(false);

  function measure() {
    if (!headRow) return;
    const next = {};
    for (const th of headRow.children) {
      const k = th.dataset?.key ?? (th.classList.contains("pick") ? "__pick" : null);
      if (k) next[k] = th.getBoundingClientRect().width;
    }
    headWidths = next;
    onScroll();
  }
  function onScroll() {
    if (!scroller) return;
    viewWidth = scroller.clientWidth;
    const left = Math.abs(scroller.scrollLeft);
    scrolled = left > 0;
    atEnd = left + scroller.clientWidth >= scroller.scrollWidth - 1;
    overflowing = scroller.scrollWidth > scroller.clientWidth + 1;
  }
  $effect(() => {
    // Again when the columns change: their cells are others.
    void cols.map((c) => c.key).join();
    void selecting;
    if (!headRow || onPaper || typeof ResizeObserver === "undefined") return;
    const watch = new ResizeObserver(() => measure());
    for (const th of headRow.children) watch.observe(th);
    if (scroller) watch.observe(scroller);
    measure();
    return () => watch.disconnect();
  });

  /**
   * Each pinned column's offset from the table's start, by key (`__pick`
   * for the checkboxes, pinned with them): the pinned columns that fit in
   * half the visible width; past it, they scroll with the rest.
   */
  const pinAt = $derived.by(() => {
    if (onPaper || printing || !arranged.pinned?.size) return {};
    const keys = cols.filter((c) => arranged.pinned.has(c.key)).map((c) => c.key);
    if (keys.length === 0) return {};
    const limit = viewWidth > 0 ? viewWidth / 2 : Infinity;
    const out = {};
    let at = 0;
    if (selecting) {
      out.__pick = 0;
      at += headWidths.__pick ?? PICK_WIDTH;
    }
    let any = false;
    for (const k of keys) {
      const w = headWidths[k] ?? 0;
      if (at + w > limit) break;
      out[k] = at;
      at += w;
      any = true;
    }
    return any ? out : {};
  });
  /** The last pinned column: its edge has the shadow while the rest are scrolled. */
  const pinEdge = $derived(Object.keys(pinAt).filter((k) => k !== "__pick").at(-1) ?? null);
  /** How wide the pinned columns are: what a focused cell is scrolled clear of. */
  const pinnedWidth = $derived(pinEdge ? pinAt[pinEdge] + (headWidths[pinEdge] ?? 0) : 0);
  const pinOf = (k) => (k in pinAt ? `${pinAt[k]}px` : undefined);
  /** The actions, pinned at the end while the table overflows. */
  const actionsPinned = $derived(!!actions && pinActions && overflowing && !onPaper && !printing);

  /** Pin or unpin a column: the user's, kept with the columns. */
  function pinColumn(col) {
    const was = arranged.pinned?.has(col.key);
    choose(pinToggled(arranged, col.key));
    announced = was ? words.unpinned(col.label) : words.pinned(col.label);
  }

  /** The columns a group's header spans before the first column with a total. */
  const headSpan = $derived(Math.max(1, cols.findIndex(hasTotal) < 0 ? cols.length : cols.findIndex(hasTotal)));

  // --- Taking it out (RFC 0066) ---

  const appLocale = useAppLocale();
  const ISO_DATE = /^\d{4}-\d{2}-\d{2}$/;

  /**
   * A cell as a spreadsheet takes it: a number plain, in the locale's
   * decimal sign; a date as its ISO string; else the column's `format`, or
   * the value as text. Never a cell snippet's drawing.
   */
  function plainOf(row, col, number) {
    const value = row[col.key];
    // A related record goes out by its name (RFC 0082).
    if (!col.format && refOf(col)) return refText(col, value);
    if (typeof value === "number") return Number.isFinite(value) ? number(value) : "";
    if (typeof value === "string" && ISO_DATE.test(value)) return value;
    if (col.format) return String(col.format(value, row) ?? "");
    if (value === null || value === undefined) return "";
    if (typeof value === "object" && !(value instanceof Date)) return JSON.stringify(value);
    return String(value);
  }

  /** The rows as lines of cells, the columns' labels first with `head`, and the foot's first line with it. */
  function linesOf(list, head, cols = arranged.shown) {
    const number = plainNumber(appLocale());
    const lines = list.map((row) => cols.map((col) => plainOf(row, col, number)));
    if (!head) return lines;
    const total = cols.some(hasTotal) ? totalLine() : null;
    const foot = total
      ? cols.map((col, at) => {
          const value = total.values[col.key];
          if (typeof value === "number") return Number.isFinite(value) ? number(value) : "";
          if (value !== null && value !== undefined) return String(value);
          return at === 0 ? total.name : "";
        })
      : null;
    return [cols.map((col) => col.label), ...lines, ...(foot ? [foot] : [])];
  }

  // --- Totals (RFC 0067) ---

  // Every column's total, hidden ones too (for `csv({ all: true })`); a foot while a shown one has one.
  const totalled = $derived(appCols.filter(hasTotal));
  /**
   * The foot's lines: the total (over every row as searched; a live page's
   * `totals`, else its own rows, "This page"), and the selected rows'.
   */
  /** The foot's first line, every column's: null while there are no rows. */
  function totalLine() {
    if (totalled.length === 0 || loading || data.length === 0) return null;
    if (sorted) return { name: words.totalRow, values: totalsOf(sorted, totalled) };
    if (result?.totals && typeof result.totals === "object") return { name: words.totalRow, values: result.totals };
    return { name: words.pageTotal, values: totalsOf(data, totalled) };
  }
  const footLines = $derived.by(() => {
    const first = cols.some(hasTotal) ? totalLine() : null;
    if (!first) return [];
    const lines = [first];
    if (selecting && selected.length) {
      const picked = selectedRows();
      if (picked.length) lines.push({ name: words.selectedTotal(picked.length), values: totalsOf(picked, totalled), selection: true });
    }
    return lines;
  });

  /** What the table has: every row of a plain array, searched and sorted; a live query's page. */
  const everyRow = () => sorted ?? data;

  /** The row's, or the selected rows when it's one of them (or there's no row). */
  function rowsFor(row) {
    if (selecting && selected.length && (!row || chosen.has(keyOf(row)))) return selectedRows();
    return row ? [row] : [];
  }

  /** `list` as CSV, the label its first line, in the app's locale. */
  const csvOf = (list, all) => csvText([...(label ? [[label]] : []), ...linesOf(list, true, all ? appCols : arranged.shown)], appLocale());

  /** The table as CSV, its label the first line, in the app's locale: the shown columns, or with `all`, every one in the app's order. */
  export function csv({ all = false } = {}) {
    return csvOf(everyRow(), all);
  }

  // --- Every row out (RFC 0073) ---

  /** The fetch under way: `{ taken, total, stop }`, or null. */
  let fetching = $state(null);
  /** Whether the export fetches every row: `every`, over a paged list of more than one page. */
  const fetchesAll = $derived(!local && fetches(every, result));
  /** How many rows an export takes: the list's total when it fetches. */
  const outCount = $derived(fetchesAll ? Number(result?.total) || 0 : everyRow().length);

  /**
   * Every row the user's query matches: a plain array's own, a page's with
   * no `every`; else fetched, page by page, asking first above `everyLimit`.
   * Rejects with an `AbortError` if the user cancels.
   */
  export async function allRows() {
    if (!fetchesAll) return everyRow();
    return fetchMatches("export");
  }

  /**
   * Every row the user's query matches, through `every`: for an export, or
   * to select them (`purpose` "select", RFC 0077), which the progress says.
   */
  async function fetchMatches(purpose) {
    if (fetching) throw new Error(words.fetchBusy);
    const count = Number(result?.total) || 0;
    if (count > everyLimit && !(await confirm(words.fetchMany(count), { confirmLabel: words.fetchOk, cancelLabel: words.cancel }))) throw aborted();
    const stop = new AbortController();
    const selecting = purpose === "select";
    fetching = { taken: 0, total: count, stop, selecting };
    announced = selecting ? words.selecting(0, count) : words.fetching(0, count);
    try {
      const list = await fetchEvery(every, query, {
        signal: stop.signal,
        keyOf,
        onprogress: (taken, total) => fetching && (fetching = { ...fetching, taken, total }),
      });
      if (!selecting) announced = words.fetched(list.length);
      return list;
    } catch (error) {
      if (error?.name === "AbortError") announced = words.fetchCancelled;
      throw error;
    } finally {
      fetching = null;
    }
  }

  /** Every row as CSV (see `allRows()`): the shown columns, or with `all`, every one. */
  export async function csvAll({ all = false } = {}) {
    return csvOf(await allRows(), all);
  }

  /** Stop the fetch under way, if there is one. */
  function cancelFetch() {
    fetching?.stop.abort();
  }

  // --- Columns the user picks (RFC 0068) ---

  let announced = $state("");
  let chooser = $state();

  function choose(next) {
    choice = next;
    saveWidths();
  }

  /** Alt+↑/↓ on a column's item: it moves, and says where. */
  function onChoiceKey(event, col) {
    // Alt+← pins, Alt+→ unpins (RFC 0075).
    if (event.altKey && (event.key === "ArrowLeft" || event.key === "ArrowRight")) {
      const on = !!arranged.pinned?.has(col.key);
      if (on !== (event.key === "ArrowLeft")) pinColumn(col);
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    if (!event.altKey || (event.key !== "ArrowUp" && event.key !== "ArrowDown")) return;
    event.preventDefault();
    event.stopPropagation();
    shift(col, event.key === "ArrowUp" ? -1 : 1);
  }

  function shift(col, by) {
    const next = moved(arranged, col.key, { by });
    choose(next);
    announced = words.moved(col.label, next.order.indexOf(col.key) + 1, next.order.length);
  }

  /** A right click on the head opens the Columns menu. */
  function onHeadMenu(event) {
    if (onPaper) return;
    if (event.target instanceof Element && event.target.closest("input, textarea")) return;
    const th = event.target instanceof Element ? event.target.closest("th[data-key]") : null;
    const col = th ? appCols.find((c) => c.key === th.dataset.key) : null;
    // A column the user may group by: its menu (RFC 0074), with the columns' too.
    const items = [];
    if (canGroup(col) && grouping !== col.key) items.push({ label: words.groupBy(col.label), action: () => groupBy(col.key) });
    if (grouping && (canGroup(col) || canGroup(groupCol))) items.push({ label: words.ungroup, action: () => groupBy(null) });
    // With choosable, its pin (RFC 0075).
    if (choosable && col) {
      const on = arranged.pinned?.has(col.key);
      items.push({ label: on ? words.unpin(col.label) : words.pin(col.label), action: () => pinColumn(col) });
    }
    if (items.length) {
      event.stopPropagation();
      if (choosable) items.push({ separator: true }, { label: words.columns, action: () => chooser?.querySelector("button")?.click() });
      contextMenu(event, items);
      return;
    }
    if (!choosable) return;
    event.preventDefault();
    event.stopPropagation();
    chooser?.querySelector("button")?.click();
  }

  /** Shift+F10 and the Menu key on a header: its menu. */
  function onHeadKey(event) {
    if (!((event.key === "F10" && event.shiftKey) || event.key === "ContextMenu")) return;
    const rect = event.currentTarget.getBoundingClientRect();
    const synthetic = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: rect.left + 8, clientY: rect.bottom });
    event.preventDefault();
    event.currentTarget.dispatchEvent(synthetic);
  }

  // A header dragged to its place (the pointer; the keys have the menu).
  let dragging = $state(null);
  let swallowClick = false;
  function onHeadDown(event, col) {
    if (!choosable || onPaper || event.button !== 0) return;
    if (event.target instanceof Element && event.target.closest(".grip")) return;
    dragging = { key: col.key, from: event.clientX, moving: false };
  }
  function onHeadMove(event) {
    if (!dragging) return;
    if (!dragging.moving && Math.abs(event.clientX - dragging.from) < 6) return;
    dragging.moving = true;
    // The shown column under the pointer: the dragged one goes to its place.
    const over = cols.find((c) => {
      const rect = heads[c.key]?.getBoundingClientRect();
      return rect && event.clientX >= rect.left && event.clientX < rect.right;
    });
    if (!over || over.key === dragging.key) return;
    const to = arranged.all.findIndex((c) => c.key === over.key);
    choice = moved(arranged, dragging.key, { to });
  }
  function onHeadUp() {
    if (!dragging) return;
    if (dragging.moving) {
      swallowClick = true;
      setTimeout(() => (swallowClick = false), 0);
      const col = appCols.find((c) => c.key === dragging.key);
      announced = words.moved(col.label, (choice?.order ?? []).indexOf(col.key) + 1, appCols.length);
      saveWidths();
    }
    dragging = null;
  }
  /** The click that ends a drag doesn't sort. */
  function onHeadClick(event) {
    if (!swallowClick) return;
    event.preventDefault();
    event.stopPropagation();
  }

  /** Sorted by a column the user hid: its header isn't there to say so. */
  // --- Filters (RFC 0069) ---

  /** The filters that filter something, by column key. */
  const active = $derived(activeFilters(query.filters, appCols));
  const activeCols = $derived(appCols.filter((c) => c.key in active));
  /** The column whose filter panel is open, the funnel it's under, and what's being set. */
  let filtering = $state(null);
  let funnel = $state();
  let filterPanel = $state();
  let draft = $state(null);

  function emptyDraft(kind) {
    if (kind === "options" || kind === "ref") return [];
    if (kind === "range") return { min: null, max: null };
    if (kind === "dates") return { from: null, to: null };
    return "";
  }

  function openFilter(col, button) {
    if (filtering?.key === col.key) return closeFilter();
    const kind = kindOf(col);
    const now = active[col.key];
    draft = now === undefined ? emptyDraft(kind) : $state.snapshot(now);
    funnel = button;
    filtering = { key: col.key, kind, col };
  }

  function closeFilter(refocus = true) {
    if (!filtering) return;
    filtering = null;
    if (refocus) funnel?.focus();
  }

  $effect(() => {
    if (!filtering) return;
    tick().then(() => (focusables(filterPanel)[0] ?? filterPanel)?.focus());
    return onOutside(() => [filterPanel, funnel], () => closeFilter(false));
  });

  /** Write a column's filter (or none) into the query, from the first page. */
  function setFilter(key, value) {
    const next = activeFilters({ ...(query.filters ?? {}), [key]: value }, appCols);
    query = { ...query, filters: Object.keys(next).length ? next : null, page: 1 };
  }

  function applyFilter() {
    const { key, kind } = filtering;
    const value = kind === "range" ? numbers(draft) : $state.snapshot(draft);
    setFilter(key, isEmpty(kind, value) ? undefined : value);
    closeFilter();
  }

  function clearFilter(key) {
    setFilter(key, undefined);
    if (filtering?.key === key) closeFilter();
  }

  const numbers = (r) => ({ min: toNumber(r.min), max: toNumber(r.max) });
  const toNumber = (v) => (v === null || v === undefined || v === "" || !Number.isFinite(Number(v)) ? null : Number(v));

  function onFilterKey(event) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeFilter();
    } else if (event.key === "Enter" && !event.defaultPrevented && event.target instanceof HTMLInputElement && event.target.type !== "checkbox") {
      event.preventDefault();
      applyFilter();
    }
  }

  /** A related record's filter (RFC 0083): a key chosen, once, or taken out. */
  const sameKey = (a, b) => String(a) === String(b);
  function addChosen(value) {
    if (!draft.some((v) => sameKey(v, value))) draft = [...draft, value];
  }
  function dropChosen(value) {
    draft = draft.filter((v) => !sameKey(v, value));
  }

  function toggleOption(value) {
    const has = draft.some((v) => v === value);
    draft = has ? draft.filter((v) => v !== value) : [...draft, value];
  }

  // What's shown, said as the filters change: "3 of 412 shown".
  let lastShown = null;
  $effect(() => {
    const filtersNow = JSON.stringify(active);
    const shown = sorted ? sorted.length : (result?.total ?? null);
    const total = rows ? rows.length : null;
    untrack(() => {
      if (lastShown !== null && lastShown !== filtersNow && shown !== null) {
        announced = total !== null ? words.shown(shown, total) : words.total(shown);
      }
      lastShown = filtersNow;
    });
  });

  // --- Saved views (RFC 0070) ---

  /** The list's own sort, from its first query: what *All* and a view without a sort go back to. */
  const base = untrack(() => ({ sort: query.sort, direction: query.direction, group: query.group }));
  /**
   * The list the user's views are kept under (RFC 0076): through the
   * runtime's `views`, on the server when the app keeps them there, else
   * in the settings store, as RFC 0070 kept them.
   */
  const viewList = $derived(views !== undefined && persist ? persist : null);
  /** The user's views and the team's: `{ id, name, shared, mine, owner, editable, … }`. */
  let keptList = $state.raw([]);
  let canShare = $state(false);
  let viewsLoaded = $state(false);
  let reading = 0;
  /** Read the list's views again: at the start, as the menu opens, when they changed elsewhere. */
  async function readViews() {
    const list = viewList;
    if (!list) return;
    const n = ++reading;
    try {
      const answer = await savedViews.list(list);
      if (n !== reading || list !== viewList) return;
      keptList = keptViews(answer?.data);
      canShare = !!answer?.can_share;
    } catch {
      // No shell (a browser), or no answer: the views it had.
    }
  }
  $effect(() => {
    if (!viewList) {
      viewsLoaded = true;
      return;
    }
    let live = true;
    viewsLoaded = false;
    untrack(() => readViews()).finally(() => live && (viewsLoaded = true));
    const off = savedViews.onChange?.((list) => list === viewList && readViews());
    return () => {
      live = false;
      off?.();
    };
  });
  const appViews = $derived((views ?? []).filter((v) => v && typeof v.name === "string"));
  const sharedViews = $derived(keptList.filter((v) => v.shared));
  const mineViews = $derived(keptList.filter((v) => !v.shared));
  /** Every view by name: the app's first, then the user's own, then the team's. */
  const allViews = $derived([
    ...appViews.map((v) => ({ ...v, own: false })),
    ...mineViews.map((v) => ({ ...v, own: v.editable !== false })),
    ...sharedViews.map((v) => ({ ...v, own: !!v.editable })),
  ]);
  const current = $derived(view ? (allViews.find((v) => v.name === view) ?? null) : null);
  const changed = $derived(!!current && !matches(current, query, choosable ? choice : null, base));
  /** The view last put on the list: `bind:view` set to anything else puts that one on. */
  let applied = null;

  function applyView(v) {
    const next = queryOf(v, query, base);
    // A view isn't the trash (RFC 0088).
    delete next.trashed;
    query = next;
    if (v?.columns && choosable) {
      choice = { hidden: [...(v.columns.hidden ?? [])], order: [...(v.columns.order ?? [])] };
      // A view made before pins (RFC 0075) has none: the app's.
      if (Array.isArray(v.columns.pinned)) choice.pinned = [...v.columns.pinned];
      saveWidths();
    }
    applied = v?.name ?? null;
    view = applied;
  }

  // `bind:view` from outside (a route, a link): once the user's views are read.
  $effect(() => {
    const wanted = view;
    if (!viewsLoaded || views === undefined) return;
    untrack(() => {
      if (wanted === applied) return;
      const found = wanted ? allViews.find((v) => v.name === wanted) : null;
      // A view that's gone (deleted elsewhere): the list as it asks, under All.
      if (wanted && !found) announced = words.viewGone(wanted);
      applyView(found ?? null);
    });
  });

  /** One of the views' writes, then the list read again; a refusal (a name taken) is said. */
  async function viewWrite(run) {
    try {
      const answer = await run();
      await readViews();
      return answer ?? true;
    } catch (error) {
      const detail = error?.errors?.name?.[0] ?? error?.message ?? String(error);
      toast(words.viewFailed(detail), { variant: "danger" });
      return null;
    }
  }

  /** A name the app's views don't have: the user's own can't hide one of them. */
  function freeName(name) {
    let free = name;
    for (let n = 2; appViews.some((v) => v.name === free); n++) free = `${name} ${n}`;
    return free;
  }

  async function saveNewView() {
    const name = (await prompt(words.viewName, { title: words.saveView, defaultValue: current?.name ?? "" }))?.trim();
    if (!name) return;
    const saved = viewOf(freeName(name), query, choosable ? choice : null);
    if (!(await viewWrite(() => savedViews.save(viewList, saved)))) return;
    applied = saved.name;
    view = saved.name;
  }

  function saveViewAgain() {
    if (!current?.own || !current.id) return;
    const saved = viewOf(current.name, query, choosable ? choice : null);
    return viewWrite(() => savedViews.update(viewList, current.id, { view: saved }));
  }

  async function renameView() {
    if (!current?.own || !current.id) return;
    const name = (await prompt(words.viewName, { title: words.renameView, defaultValue: current.name }))?.trim();
    if (!name || name === current.name) return;
    const free = freeName(name);
    if (!(await viewWrite(() => savedViews.update(viewList, current.id, { name: free })))) return;
    applied = free;
    view = free;
  }

  /** Share the view with the team, or stop (RFC 0076): for a user who may. */
  function shareView(on) {
    if (!current?.own || !current.id || !canShare) return;
    return viewWrite(() => savedViews.update(viewList, current.id, { shared: on })).then((done) => {
      if (done) announced = on ? words.viewShared(current.name) : words.viewUnshared(current.name);
    });
  }

  async function deleteView() {
    if (!current?.own || !current.id) return;
    // A shared view is the team's too: asked first.
    if (current.shared && !(await confirm(words.deleteSharedView(current.name), { confirmLabel: words.deleteView, danger: true }))) return;
    if (!(await viewWrite(() => savedViews.remove(viewList, current.id)))) return;
    applied = null;
    view = null;
  }

  const viewLabel = $derived(inTrash ? words.trash : current ? (changed ? words.changed(current.name) : current.name) : words.allRows);

  const sortedHidden = $derived(
    query.sort && !cols.some((c) => c.key === query.sort) ? appCols.find((c) => c.key === query.sort) : null,
  );

  /**
   * `rows` on the clipboard, tab-separated; without them, the table with its
   * head (every row, with `every`). Null if the user cancelled the fetch.
   */
  export async function copy(list) {
    let text;
    if (list) text = tsvText(linesOf(list, false));
    else {
      const all = await quietly(allRows);
      if (all === null) return null;
      text = tsvText(linesOf(all, true));
    }
    if (await hasSystem()) await clipboard.writeText(text);
    else await navigator.clipboard.writeText(text);
  }

  /** `run()`, or null if it was cancelled. */
  async function quietly(run) {
    try {
      return await run();
    } catch (error) {
      if (error?.name === "AbortError") return null;
      throw error;
    }
  }

  /** Save the table as CSV (every row, with `every`), where the user chooses. The path written, or null if they cancelled. */
  export async function save() {
    const all = await quietly(allRows);
    if (all === null) return null;
    return files.save(csvOf(all), {
      defaultName: fileNameOf({ label, extension: "csv", fallback: "table" }),
      filters: [{ name: "CSV", extensions: ["csv"] }],
    });
  }

  /** Whether the shell can save files and hold text: asked once, by the page. */
  let system = null;
  const hasSystem = () =>
    (system ??= paths().then(
      () => true,
      () => false,
    ));

  async function attempt(run, done) {
    try {
      const result = await run();
      if (done && result !== null) toast(done, { variant: "success" });
    } catch (error) {
      toast(words.exportFailed(error?.message ?? String(error)), { variant: "danger" });
    }
  }

  const textSelected = () => (typeof window !== "undefined" && window.getSelection?.()?.toString()) || "";
  const ownMenu = "input, textarea, select, [contenteditable]";

  /** The menu: Copy (the row, or the selected rows), Copy table, Save as CSV… in the shell. */
  async function openMenu(event, row) {
    if (!exportable || loading || everyRow().length === 0) return;
    if (event.target instanceof Element && event.target.closest(ownMenu)) return;
    // The browser's own menu isn't shown, whatever the shell answers.
    event.preventDefault();
    const target = rowsFor(row);
    const full = await hasSystem();
    const items = [];
    if (target.length) items.push({ label: words.copy(target.length), action: () => attempt(() => copy(target), words.copied) });
    // Over a paged list with `every`, they say how many rows they take, and wait while a fetch runs.
    const busy = !!fetching;
    items.push({ label: fetchesAll ? words.copyAll(outCount) : words.copyTable, disabled: busy, action: () => attempt(() => copy(), words.copied) });
    if (full) items.push({ separator: true }, { label: fetchesAll ? words.saveAll(outCount) : words.saveCsv, disabled: busy, action: () => attempt(save) });
    contextMenu(event, items);
  }

  function onTableMenu(event) {
    const at = event.target instanceof Element ? event.target.closest("tr[data-row]") : null;
    void openMenu(event, at ? data[Number(at.dataset.row)] : undefined);
  }

  /** ⌘C, Shift+F10 and the Menu key on a row: true if it was one of them. */
  function exportKeys(event, row) {
    if (!exportable) return false;
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "c" && !event.altKey && !textSelected()) {
      event.preventDefault();
      void attempt(() => copy(rowsFor(row)), words.copied);
      return true;
    }
    if ((event.key === "F10" && event.shiftKey) || event.key === "ContextMenu") {
      const rect = event.currentTarget.getBoundingClientRect();
      void openMenu(new MouseEvent("contextmenu", { clientX: rect.left + 16, clientY: rect.top + rect.height / 2, cancelable: true }), row);
      event.preventDefault();
      return true;
    }
    return false;
  }

  const sortState = (col) =>
    query.sort === col.key ? (query.direction === "desc" ? "descending" : "ascending") : col.sortable ? "none" : undefined;
  const display = (row, col) => (col.format ? col.format(row[col.key], row) : refOf(col) ? refText(col, row[col.key]) : (row[col.key] ?? ""));
</script>

{#snippet editor(row, col, kind)}
  <!-- A cell's editor (RFC 0078): the filter panel's kinds, in the cell. -->
  {@const errorId = `${uid}-${String(keyOf(row))}-${col.key}-error`}
  {#if kind === "ref"}
    <!-- A related record (RFC 0082): picked by searching, its key written. -->
    {@const ref = refOf(col)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="cell-ref" use:takeRef onkeydown={onRefKey} onfocusout={onEditorOut}>
      <Combobox
        value={editing.value ?? null}
        label={editing.text}
        options={ref.search}
        optionValue={ref.value}
        optionLabel={ref.label}
        aria-label={words.editCell(col.label, rowName(row))}
        aria-invalid={editing.error ? "true" : undefined}
        aria-errormessage={editing.error ? errorId : undefined}
        onchange={(value, option) => {
          const name = option ? nameOf(ref, option) : null;
          if (option) keepName(col, value, name);
          editing = { ...editing, value, text: name ?? "", error: null };
          void commit();
        }}
      />
    </div>
  {:else if kind === "options"}
    <select
      class="cell-editor"
      use:takeFocus
      value={editing.text}
      aria-label={words.editCell(col.label, rowName(row))}
      aria-invalid={editing.error ? "true" : undefined}
      aria-errormessage={editing.error ? errorId : undefined}
      onchange={(event) => {
        editing = { ...editing, text: event.currentTarget.value, error: null };
        void commit();
      }}
      onkeydown={onEditorKey}
      onfocusout={onEditorOut}
    >
      {#if editing.text === ""}<option value=""></option>{/if}
      {#each editOptions(col) as [value, text] (String(value))}<option value={String(value)}>{text}</option>{/each}
    </select>
  {:else}
    <input
      class="cell-editor"
      class:end={col.align === "end"}
      type={kind === "date" ? "date" : "text"}
      inputmode={kind === "number" ? "decimal" : undefined}
      use:takeFocus
      value={editing.text}
      aria-label={words.editCell(col.label, rowName(row))}
      aria-invalid={editing.error ? "true" : undefined}
      aria-errormessage={editing.error ? errorId : undefined}
      oninput={(event) => (editing = { ...editing, text: event.currentTarget.value, error: null })}
      onkeydown={onEditorKey}
      onfocusout={onEditorOut}
    />
  {/if}
  {#if editing.error}<span class="cell-error" id={errorId} role="alert">{editing.error}</span>{/if}
{/snippet}

{#snippet newRowLine()}
  {@const row = newRowObj}
  <!-- The new row (RFC 0081): its cells take the grid's keys; leaving it makes it. -->
  <tr class="new-row" data-key={NEW} aria-label={newLabel ?? words.newRow} onfocusout={onNewRowOut}>
    {#if selecting}<td class="pick"></td>{/if}
    {#each cols as col, at (col.key)}
      {@const kind = createKind(col)}
      {@const here = canEdit(row, col)}
      {@const now = editing && editing.row === NEW && editing.col === col.key}
      {@const mark = failed.get(cellKey(NEW, col.key))}
      {@const blank = row[col.key] === null || row[col.key] === undefined || row[col.key] === ""}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
      <td
        class:end={col.align === "end"}
        class:pin={col.key in pinAt}
        class:pin-edge={col.key === pinEdge}
        class:editable={here}
        class:editing={now}
        class:failed={!!mark}
        style:inset-inline-start={pinOf(col.key)}
        data-col={col.key}
        data-editable={here || undefined}
        aria-readonly={here ? undefined : "true"}
        aria-invalid={mark ? "true" : undefined}
        aria-description={mark}
        title={mark}
        tabindex={cursorAt?.row === NEW && cursorAt?.col === col.key ? 0 : -1}
        onkeydown={(event) => onCellKey(event, row, -1, col)}
        onclick={(event) => onCellClick(event, row, col)}
        ondblclick={here ? () => startEdit(row, col) : undefined}
        onfocus={() => (cursor = { row: NEW, col: col.key })}
        onpaste={onCellPaste}
      >
        {#if at === 0 && creatingNew}<span class="pending" role="img" aria-label={words.pending} title={words.pending}></span>{/if}
        {#if now}
          {@render editor(row, col, kind)}
        {:else if kind === "boolean"}
          <Checkbox
            checked={!!row[col.key]}
            disabled={!here}
            tabindex="-1"
            aria-label={words.editCell(col.label, rowName(row))}
            onclick={(event) => {
              event.stopPropagation();
              if (here) setDraft(col.key, !row[col.key]);
              event.currentTarget.checked = !!row[col.key];
            }}
          />
        {:else if at === 0 && blank}
          <span class="new-hint">{newLabel ?? words.newRow}</span>
        {:else if !blank}
          {display(row, col)}
        {/if}
      </td>
    {/each}
    {#if actions}<td class="actions" class:pin-end={actionsPinned}></td>{/if}
  </tr>
{/snippet}

{#snippet bodyRow(row, index)}
    {@const on = selecting && chosen.has(keyOf(row))}
    <!-- In the grid (RFC 0078) the cells take the focus, not the row. -->
    <tr
      data-row={index}
      data-key={String(keyOf(row))}
      class:clickable={!!onrowclick || selecting}
      class:selected={on}
      tabindex={!gridMode && (onrowclick || selecting || preview) ? 0 : undefined}
      onclick={onrowclick ? () => onrowclick(row) : selecting ? (event) => onRowClick(event, index) : undefined}
      onkeydown={!gridMode && (onrowclick || selecting || preview) ? (event) => onRowKey(event, row, index) : undefined}
    >
      {#if selecting}
        <!-- The checkbox is the row's own: a click on it doesn't open the row. -->
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
        <td class="pick" class:pin={"__pick" in pinAt} style:inset-inline-start={pinOf("__pick")} onclick={(event) => event.stopPropagation()}>
          <Checkbox
            checked={on}
            aria-label={words.selectRow(row, row[cols[0]?.key] ?? row[key])}
            onclick={(event) => {
              toggle(index, event);
              event.currentTarget.checked = chosen.has(keyOf(row));
            }}
          />
        </td>
      {/if}
      {#each cols as col, at (col.key)}
        {@const kind = gridMode ? editKind(col) : null}
        {@const here = kind ? canEdit(row, col) : false}
        {@const now = editing && editing.row === String(keyOf(row)) && editing.col === col.key}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
        <td
          class:end={col.align === "end"}
          class:pin={col.key in pinAt}
          class:pin-edge={col.key === pinEdge}
          class:editable={here}
          class:editing={now}
          class:in-range={inRange?.has(cellKey(String(keyOf(row)), col.key))}
          class:failed={failed.has(cellKey(String(keyOf(row)), col.key))}
          style:inset-inline-start={pinOf(col.key)}
          data-col={gridMode ? col.key : undefined}
          data-editable={here || undefined}
          aria-readonly={gridMode && !here ? "true" : undefined}
          aria-selected={inRange?.has(cellKey(String(keyOf(row)), col.key)) ? "true" : undefined}
          aria-invalid={failed.has(cellKey(String(keyOf(row)), col.key)) ? "true" : undefined}
          aria-description={failed.get(cellKey(String(keyOf(row)), col.key))}
          title={failed.get(cellKey(String(keyOf(row)), col.key))}
          tabindex={gridMode ? (cursorAt?.row === String(keyOf(row)) && cursorAt?.col === col.key ? 0 : -1) : undefined}
          onkeydown={gridMode ? (event) => onCellKey(event, row, index, col) : undefined}
          onclick={gridMode ? (event) => onCellClick(event, row, col) : undefined}
          ondblclick={here ? () => startEdit(row, col) : undefined}
          onfocus={gridMode ? () => onCellFocus(row, col) : undefined}
          onpaste={gridMode ? onCellPaste : undefined}
          onmousedown={gridMode ? (event) => event.shiftKey && event.preventDefault() : undefined}
        >
          {#if at === 0 && unsent(row)}<span class="pending" role="img" aria-label={words.pending} title={words.pending}></span>{/if}
          {#if now}
            {@render editor(row, col, kind)}
          {:else if kind === "boolean"}
            <Checkbox
              checked={!!row[col.key]}
              disabled={!here}
              tabindex="-1"
              aria-label={words.editCell(col.label, rowName(row))}
              onclick={(event) => {
                event.stopPropagation();
                if (here) void write(row, col, !row[col.key]);
                event.currentTarget.checked = !!row[col.key];
              }}
            />
          {:else if cell}{@render cell(row, col, display(row, col))}{:else}{display(row, col)}{/if}
        </td>
      {/each}
      {#if actions}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
        <td class="actions" class:pin-end={actionsPinned} onclick={(event) => event.stopPropagation()}>{@render actions(row)}</td>
      {/if}
    </tr>
{/snippet}

<svelte:window onbeforeprint={() => (printing = true)} onafterprint={() => (printing = false)} onkeydown={onWindowKey} onpointermove={onHeadMove} onpointerup={onHeadUp} onpointercancel={onHeadUp} />

<div class="elyra-table {className}" class:resizing={!!resizing} class:moving={dragging?.moving} bind:this={root}>
  {#if search || (choosable && !onPaper) || ((views !== undefined || hasTrash) && !onPaper)}
    <div class="tools">
      {#if (views !== undefined || hasTrash) && !onPaper}
        <div class="views">
          <Dropdown label={viewLabel} size="sm" variant="ghost" onopen={readViews}>
            <MenuItem role="menuitemradio" aria-checked={view === null} onclick={() => applyView(null)}>{words.allRows}</MenuItem>
            {#each appViews as v, i (i)}
              <MenuItem role="menuitemradio" aria-checked={view === v.name} onclick={() => applyView(v)}>{v.name}</MenuItem>
            {/each}
            {#if hasTrash}
              <!-- The deleted rows (RFC 0088), to restore. -->
              <MenuItem role="menuitemradio" aria-checked={inTrash} onclick={enterTrash}>{words.trash}</MenuItem>
            {/if}
            <!-- The team's (RFC 0076), then the user's own, each under its heading. -->
            {#if sharedViews.length}
              <div role="group" aria-label={words.sharedViews}>
                <div class="views-heading" aria-hidden="true">{words.sharedViews}</div>
                {#each sharedViews as v (v.id)}
                  <MenuItem role="menuitemradio" aria-checked={view === v.name} title={v.mine ? undefined : words.sharedBy(v.owner ?? "")} onclick={() => applyView(v)}>
                    {v.name}{#if !v.mine && v.owner}<span class="hidden">, {words.sharedBy(v.owner)}</span>{/if}
                  </MenuItem>
                {/each}
              </div>
            {/if}
            {#if mineViews.length}
              <div role="group" aria-label={words.myViews}>
                {#if sharedViews.length}<div class="views-heading" aria-hidden="true">{words.myViews}</div>{/if}
                {#each mineViews as v (v.id)}
                  <MenuItem role="menuitemradio" aria-checked={view === v.name} onclick={() => applyView(v)}>{v.name}</MenuItem>
                {/each}
              </div>
            {/if}
            {#if viewList}
              {#if current?.own && changed}<MenuItem onclick={saveViewAgain}>{words.saveViewAgain}</MenuItem>{/if}
              <MenuItem onclick={saveNewView}>{current && changed ? words.saveAsNew : words.saveView}</MenuItem>
              {#if current?.own}
                <MenuItem onclick={renameView}>{words.renameView}</MenuItem>
                {#if canShare && current.mine}
                  <MenuItem onclick={() => shareView(!current.shared)}>{current.shared ? words.unshareView : words.shareView}</MenuItem>
                {/if}
                <MenuItem danger onclick={deleteView}>{words.deleteView}</MenuItem>
              {/if}
            {/if}
          </Dropdown>
        </div>
      {/if}
      {#if search}
        <div class="search">
          <Input type="search" value={query.search ?? ""} placeholder={words.search} aria-label={words.searchLabel} oninput={onSearch} />
        </div>
      {/if}
      {#if choosable && !onPaper}
        <div class="chooser" bind:this={chooser}>
          <Dropdown label={words.columns} size="sm" variant="ghost" align="end">
            {#each arranged.all as col, i (col.key)}
              {@const shown = cols.some((c) => c.key === col.key)}
              <div class="choice">
                <button
                  type="button"
                  role="menuitemcheckbox"
                  tabindex="-1"
                  aria-checked={shown}
                  disabled={shown && !canHide(arranged, col.key)}
                  aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown Alt+ArrowLeft Alt+ArrowRight"
                  onclick={() => choose(toggled(arranged, col.key))}
                  onkeydown={(event) => onChoiceKey(event, col)}
                >
                  <span class="check" aria-hidden="true">{#if shown}<Icon name="check" size={12} />{/if}</span>
                  {col.label}{#if arranged.pinned?.has(col.key)}<span class="hidden">, {words.isPinned}</span>{/if}
                </button>
                <!-- For the pointer: the keys move a column with Alt+↑/↓ on its item. -->
                <span class="order" aria-hidden="true">
                  <!-- Its pin (RFC 0075); the keys pin with Alt+← and unpin with Alt+→ on the item. -->
                  <button
                    type="button"
                    tabindex="-1"
                    class:pinned={arranged.pinned?.has(col.key)}
                    title={arranged.pinned?.has(col.key) ? words.unpin(col.label) : words.pin(col.label)}
                    onclick={() => pinColumn(col)}
                  ><Icon name="pin" size={12} /></button>
                  <button type="button" tabindex="-1" title={words.moveUp} disabled={i === 0} onclick={() => shift(col, -1)}>↑</button>
                  <button type="button" tabindex="-1" title={words.moveDown} disabled={i === arranged.all.length - 1} onclick={() => shift(col, 1)}>↓</button>
                </span>
              </div>
            {/each}
            <MenuItem onclick={() => { choice = null; widths = {}; saveWidths(); }}>{words.resetColumns}</MenuItem>
          </Dropdown>
        </div>
      {/if}
    </div>
  {/if}
  {#if activeCols.length}
    <!-- The filters that are on, each with its way off (RFC 0069). -->
    <div class="chips">
      <ul aria-label={words.filters}>
        {#each activeCols as col (col.key)}
          {@const text = chipText(col, active[col.key], { words, locale: appLocale(), rows: rows ?? data, names: (v) => refName(col, v) })}
          <li class="chip">
            <span>{text}</span>
            <button type="button" aria-label={words.removeFilter(text)} title={words.removeFilter(text)} onclick={() => clearFilter(col.key)}>
              <Icon name="close" size={10} />
            </button>
          </li>
        {/each}
      </ul>
      {#if activeCols.length > 1}
        <Button size="sm" variant="ghost" onclick={() => (query = { ...query, filters: null, page: 1 })}>{words.clearFilters}</Button>
      {/if}
    </div>
  {/if}

  {#if fetching}
    <!-- Every row, being fetched (RFC 0073): how far, and a way out. -->
    <div class="fetching" role="group" aria-label={fetching.selecting ? words.selectingLabel : words.fetchingLabel}>
      <Progress
        value={fetching.taken}
        max={Math.max(fetching.total, 1)}
        label={fetching.selecting ? words.selectingLabel : words.fetchingLabel}
        size="sm"
      />
      <span class="fetch-count">{(fetching.selecting ? words.selecting : words.fetching)(fetching.taken, fetching.total)}</span>
      <Button size="sm" variant="ghost" onclick={cancelFetch}>{words.cancel}</Button>
    </div>
  {/if}

  {#if writingMany}
    <!-- A write of many rows (RFC 0079): how far, and a way out. -->
    {@const what = writingMany.deleting ? "deleting" : writingMany.adding ? "adding" : "saving"}
    <div class="fetching" role="group" aria-label={words[`${what}Label`]}>
      <Progress value={writingMany.done} max={Math.max(writingMany.total, 1)} label={words[`${what}Label`]} size="sm" />
      <span class="fetch-count">{words[what](writingMany.done, writingMany.total)}</span>
      <Button size="sm" variant="ghost" onclick={cancelSave}>{words.cancel}</Button>
    </div>
  {/if}

  {#if filtering}
    <div
      bind:this={filterPanel}
      class="filter-panel"
      role="dialog"
      aria-label={words.filter(filtering.col.label)}
      tabindex="-1"
      use:place={{ anchor: funnel, align: "start", gap: 6 }}
      onkeydown={onFilterKey}
    >
      {#if filtering.kind === "text"}
        <Input type="search" bind:value={draft} aria-label={filtering.col.label} />
      {:else if filtering.kind === "options"}
        <div class="options" role="group" aria-label={filtering.col.label}>
          {#each optionsOf(filtering.col, rows ?? data) as [value, text], i (i)}
            <Checkbox checked={draft.some((v) => v === value)} onchange={() => toggleOption(value)}>{text}</Checkbox>
          {/each}
        </div>
      {:else if filtering.kind === "ref"}
        <!-- A related record (RFC 0083): found by searching, the chosen listed, each with a way out. -->
        {@const fcol = filtering.col}
        {@const ref = refOf(fcol)}
        {#key draft.length}
          <div class="cell-ref" use:takeRef>
            <Combobox
              value={null}
              options={ref.search}
              optionValue={ref.value}
              optionLabel={ref.label}
              aria-label={words.addFilterValue(fcol.label)}
              onchange={(value, option) => {
                if (value === null || value === undefined) return;
                if (option) keepName(fcol, value, nameOf(ref, option));
                addChosen(value);
              }}
            />
          </div>
        {/key}
        {#if draft.length}
          <ul class="ref-chosen" aria-label={fcol.label}>
            {#each draft as value (String(value))}
              {@const name = refText(fcol, value)}
              <li class="chip">
                <span>{name}</span>
                <button type="button" aria-label={words.removeFilterValue(name)} title={words.removeFilterValue(name)} onclick={() => dropChosen(value)}>
                  <Icon name="close" size={10} />
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      {:else if filtering.kind === "range"}
        <div class="range">
          <Input type="number" bind:value={draft.min} aria-label={words.from} placeholder={words.from} />
          <span aria-hidden="true">–</span>
          <Input type="number" bind:value={draft.max} aria-label={words.to} placeholder={words.to} />
        </div>
      {:else if filtering.kind === "dates"}
        <DateRangePicker bind:start={draft.from} bind:end={draft.to} presets={[]} />
      {/if}
      <div class="filter-actions">
        <Button size="sm" variant="ghost" onclick={() => clearFilter(filtering.key)}>{words.clearFilter}</Button>
        <Button size="sm" variant="primary" onclick={applyFilter}>{words.apply}</Button>
      </div>
    </div>
  {/if}

  <div class="said hidden" role="status" aria-live="polite">{announced}</div>

  {#if selecting && selected.length}
    <div class="bulk" role="region" aria-label={words.selected(selected.length)}>
      <span class="count" aria-live="polite">{barText}</span>
      {#if offerEvery}
        <!-- The page is selected; the rest of the list's matches (RFC 0077). -->
        <Button size="sm" variant="ghost" onclick={onSelectEvery}>{words.selectEveryMatch(matchCount)}</Button>
      {/if}
      <div class="bulk-actions">
        {#if settable.length}
          <!-- A value for the selected rows (RFC 0080): a column, then its value. -->
          <Dropdown label={words.set} size="sm" variant="ghost">
            {#each settable as col (col.key)}
              <MenuItem onclick={() => openSet(col)}>{col.label}</MenuItem>
            {/each}
          </Dropdown>
        {/if}
        {@render bulk?.(selected, clear)}
        {#if inTrash && typeof onrestoremany === "function"}
          <!-- The trash's own (RFC 0088): the selected back. -->
          <Button size="sm" variant="primary" onclick={restoreSelected}>{words.restoreSelected}</Button>
        {:else if !inTrash && typeof ondeletemany === "function"}
          <!-- Many rows deleted (RFC 0087): asked once, sent in chunks. -->
          <Button size="sm" variant="danger" onclick={deleteSelected}>{words.deleteSelected}</Button>
        {/if}
        <Button size="sm" variant="ghost" onclick={clear}>{words.clear}</Button>
      </div>
    </div>
    {#if setting && settingCol}
      {@const kind = editKind(settingCol)}
      {@const errorId = `${uid}-set-error`}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <div class="set-panel" role="group" aria-label={words.setColumn(settingCol.label)} onkeydown={onSetKey}>
        {#if kind === "ref"}
          {@const ref = refOf(settingCol)}
          <div class="cell-ref" use:takeRef>
            <Combobox
              value={setting.value ?? null}
              label={setting.text}
              options={ref.search}
              optionValue={ref.value}
              optionLabel={ref.label}
              aria-label={settingCol.label}
              onchange={(value, option) => {
                const name = option ? nameOf(ref, option) : null;
                if (option) keepName(settingCol, value, name);
                setting = { ...setting, value, text: name ?? "", error: null };
              }}
            />
          </div>
        {:else if kind === "boolean"}
          <Checkbox checked={setting.text === true} onclick={(event) => (setting = { ...setting, text: event.currentTarget.checked })}>{settingCol.label}</Checkbox>
        {:else if kind === "options"}
          <select
            class="cell-editor"
            use:grab
            value={setting.text}
            aria-label={settingCol.label}
            aria-invalid={setting.error ? "true" : undefined}
            aria-errormessage={setting.error ? errorId : undefined}
            onchange={(event) => (setting = { ...setting, text: event.currentTarget.value, error: null })}
          >
            <option value=""></option>
            {#each editOptions(settingCol) as [value, text] (String(value))}<option value={String(value)}>{text}</option>{/each}
          </select>
        {:else}
          <input
            class="cell-editor"
            class:end={settingCol.align === "end"}
            type={kind === "date" ? "date" : "text"}
            inputmode={kind === "number" ? "decimal" : undefined}
            use:grab
            value={setting.text}
            aria-label={settingCol.label}
            aria-invalid={setting.error ? "true" : undefined}
            aria-errormessage={setting.error ? errorId : undefined}
            oninput={(event) => (setting = { ...setting, text: event.currentTarget.value, error: null })}
          />
        {/if}
        <Button size="sm" variant="primary" onclick={submitSet}>{words.setFor(selected.length)}</Button>
        <Button size="sm" variant="ghost" onclick={() => (setting = null)}>{words.cancel}</Button>
        {#if setting.error}<span class="set-error" id={errorId} role="alert">{setting.error}</span>{/if}
      </div>
    {/if}
  {/if}

  {#if inTrash}
    <Callout variant="info" title={words.trash}>{words.trashCallout}</Callout>
  {/if}

  {#if !local && live.error}
    <Callout variant="danger" title={words.failed}>{live.error.message ?? String(live.error)}</Callout>
  {/if}

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="scroll"
    class:scrolled
    class:at-end={atEnd}
    bind:this={scroller}
    onscroll={onScroll}
    oncontextmenu={onTableMenu}
    style:scroll-padding-inline-start={pinnedWidth ? `${pinnedWidth}px` : undefined}
  >
    <table
      role={gridMode ? "grid" : undefined}
      aria-label={label}
      aria-description={[current ? words.viewIs(current.name) : null, sortedHidden ? words.sortedBy(sortedHidden.label) : null].filter(Boolean).join(". ") || undefined}
      aria-busy={loading || (live.loading && !local) || undefined}
      class:fixed={sized}
      style:--elyra-table-width={tableWidth}
    >
      {#if sized}
        <colgroup>
          {#if selecting}<col style:width="{PICK_WIDTH}px" />{/if}
          {#each cols as col (col.key)}<col style:width={widthOf(col) == null ? undefined : `${widthOf(col)}px`} />{/each}
          {#if actions}<col />{/if}
        </colgroup>
      {/if}
      <thead oncontextmenu={onHeadMenu}>
        <tr bind:this={headRow}>
          {#if selecting}
            <th scope="col" class="pick" class:pin={"__pick" in pinAt} style:inset-inline-start={pinOf("__pick")}>
              <Checkbox
                checked={allOnPage}
                indeterminate={someOnPage}
                disabled={pageKeys.length === 0}
                aria-label={words.selectAll}
                onclick={(event) => {
                  mark(pageKeys, !allOnPage);
                  event.currentTarget.checked = allOnPage;
                }}
              />
            </th>
          {/if}
          {#each cols as col (col.key)}
            <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
            <th
              scope="col"
              aria-sort={sortState(col)}
              class:end={col.align === "end"}
              class:dragged={dragging?.moving && dragging.key === col.key}
              class:pin={col.key in pinAt}
              class:pin-edge={col.key === pinEdge}
              style:inset-inline-start={pinOf(col.key)}
              bind:this={heads[col.key]}
              data-key={col.key}
              onkeydown={onHeadKey}
              onpointerdown={(event) => onHeadDown(event, col)}
              onclickcapture={onHeadClick}
            >
              {#if col.sortable}
                <button type="button" class="sort" onclick={() => sortBy(col)}>
                  {col.label}
                  <span class="arrow" class:on={query.sort === col.key} class:desc={query.sort === col.key && query.direction === "desc"}>
                    <Icon name="chevron-down" size={12} />
                  </span>
                </button>
              {:else}
                {col.label}
              {/if}
              {#if kindOf(col) && !onPaper}
                <button
                  type="button"
                  class="funnel"
                  class:on={col.key in active}
                  aria-label={col.key in active ? words.filtered(col.label) : words.filter(col.label)}
                  aria-haspopup="dialog"
                  aria-expanded={filtering?.key === col.key}
                  onclick={(event) => openFilter(col, event.currentTarget)}
                >
                  <Icon name="filter" size={12} />
                </button>
              {/if}
              {#if resizable && col.key !== flexKey}
                <!-- A focusable separator is a control (a column splitter): it takes the keys. -->
                <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
                <span
                  class="grip"
                  class:active={resizing?.key === col.key}
                  role="separator"
                  tabindex="0"
                  aria-orientation="vertical"
                  aria-label={words.resize(col.label)}
                  aria-valuenow={widthOf(col)}
                  aria-valuemin={MIN_WIDTH}
                  onpointerdown={(event) => onGripDown(event, col)}
                  onpointermove={(event) => onGripMove(event, col)}
                  onpointerup={onGripUp}
                  onpointercancel={onGripUp}
                  onkeydown={(event) => onGripKey(event, col)}
                  ondblclick={(event) => resetWidth(event, col)}
                ></span>
              {/if}
            </th>
          {/each}
          {#if actions}<th scope="col" class="actions" class:pin-end={actionsPinned}><span class="hidden">{words.actions}</span></th>{/if}
        </tr>
      </thead>
      {#if loading || !pageGroups}
        <tbody>
          {#if loading}
            {#each { length: 3 } as _}
              <tr class="placeholder">
                {#if selecting}<td class="pick" class:pin={"__pick" in pinAt} style:inset-inline-start={pinOf("__pick")}></td>{/if}
                {#each cols as col (col.key)}<td class:pin={col.key in pinAt} class:pin-edge={col.key === pinEdge} style:inset-inline-start={pinOf(col.key)}><Skeleton /></td>{/each}
                {#if actions}<td class="actions" class:pin-end={actionsPinned}></td>{/if}
              </tr>
            {/each}
          {:else}
            {#each data as row, index (row[key] ?? row)}
              {@render bodyRow(row, index)}
            {/each}
          {/if}
        </tbody>
      {:else}
        <!-- Grouped (RFC 0074): a row group each, its header first, with the group's count and totals. -->
        {#each pageGroups as g (g.key)}
          {@const open = onPaper || printing || !foldedSet.has(g.key)}
          {@const keys = g.rows.map(keyOf)}
          {@const all = keys.length > 0 && keys.every((k) => chosen.has(k))}
          <tbody class="group">
            <tr class="group-head">
              {#if selecting}
                <td class="pick" class:pin={"__pick" in pinAt} style:inset-inline-start={pinOf("__pick")}>
                  <Checkbox
                    checked={all}
                    indeterminate={!all && keys.some((k) => chosen.has(k))}
                    aria-label={words.selectGroup(groupName(g))}
                    onclick={(event) => {
                      mark(keys, !all);
                      event.currentTarget.checked = keys.every((k) => chosen.has(k));
                    }}
                  />
                </td>
              {/if}
              <th scope="rowgroup" colspan={headSpan} class:pin={pinEdge !== null} style:inset-inline-start={pinEdge !== null ? `${pinAt.__pick === 0 ? (headWidths.__pick ?? 0) : 0}px` : undefined}>
                <button type="button" class="fold" aria-expanded={open} onclick={(event) => fold(g, event)} onkeydown={(event) => onFoldKey(event, g)}>
                  <span class="chevron" class:shut={!open} aria-hidden="true"><Icon name="chevron-down" size={12} /></span>
                  <span class="group-name">{groupName(g)}</span>
                </button>
                <span class="group-count">{words.groupCount(g.count)}{#if g.partial}&nbsp;{words.thisPage}{/if}</span>
              </th>
              {#each cols.slice(headSpan) as col (col.key)}
                <td class:end={col.align === "end"} class:pin={col.key in pinAt} class:pin-edge={col.key === pinEdge} style:inset-inline-start={pinOf(col.key)}>{hasTotal(col) ? totalText(g.totals?.[col.key], col, appLocale()) : ""}</td>
              {/each}
              {#if actions}<td class="actions" class:pin-end={actionsPinned}></td>{/if}
            </tr>
            {#if open}
              {#each g.rows as row, i (row[key] ?? row)}
                {@render bodyRow(row, g.start + i)}
              {/each}
            {/if}
          </tbody>
        {/each}
      {/if}
      {#if adding && !loading && !onPaper}
        <!-- A new row (RFC 0081): the rows just added, then the one typed into. -->
        <tbody class="new-rows">
          {#each addedShown as a (a.key)}
            <tr class="added">
              {#if selecting}<td class="pick"></td>{/if}
              {#each cols as col, at (col.key)}
                <td class:end={col.align === "end"} class:pin={col.key in pinAt} style:inset-inline-start={pinOf(col.key)}>
                  {#if at === 0}<span class="added-mark">{words.addedMark}</span>{/if}
                  {#if cell}{@render cell(a.row, col, display(a.row, col))}{:else}{display(a.row, col)}{/if}
                </td>
              {/each}
              {#if actions}<td class="actions" class:pin-end={actionsPinned}>{@render actions(a.row)}</td>{/if}
            </tr>
          {/each}
          {@render newRowLine()}
        </tbody>
      {/if}
      {#if footLines.length}
        <tfoot>
          {#each footLines as line (line.name)}
            <tr class:selection={line.selection}>
              {#if selecting}<td class="pick" class:pin={"__pick" in pinAt} style:inset-inline-start={pinOf("__pick")}></td>{/if}
              {#each cols as col, at (col.key)}
                {@const text = totalText(line.values[col.key], col, appLocale())}
                {#if at === 0}
                  <th scope="row" class:end={col.align === "end" && hasTotal(col)} class:pin={col.key in pinAt} class:pin-edge={col.key === pinEdge} style:inset-inline-start={pinOf(col.key)}>{hasTotal(col) ? `${line.name}: ${text}` : line.name}</th>
                {:else}
                  <td class:end={col.align === "end"} class:pin={col.key in pinAt} class:pin-edge={col.key === pinEdge} style:inset-inline-start={pinOf(col.key)}>{text}</td>
                {/if}
              {/each}
              {#if actions}<td class="actions" class:pin-end={actionsPinned}></td>{/if}
            </tr>
          {/each}
        </tfoot>
      {/if}
    </table>
  </div>

  {#if !loading && data.length === 0 && !(live.error && !local) && !adding}
    {#if empty}{@render empty()}{:else}<Empty title={query.search ? words.noMatch(query.search) : words.empty} />{/if}
  {/if}

  {#if result && result.last_page > 1}
    <div class="foot">
      <span class="total">{words.total(result.total)}</span>
      <Pagination
        page={result.current_page}
        lastPage={result.last_page}
        previousLabel={words.previous}
        nextLabel={words.next}
        pageLabel={words.page}
        onchange={(p) => (query = { ...query, page: p })}
      />
    </div>
  {/if}
</div>

<style>
  .elyra-table { display: grid; gap: 10px; font: 13px/1.45 var(--elyra-font); color: var(--elyra-text); min-width: 0; }
  .search { max-width: 280px; flex: 1; }
  .tools { display: flex; align-items: center; gap: 8px; }
  .chooser { margin-left: auto; }
  .choice { display: flex; align-items: center; }
  .choice [role="menuitemcheckbox"] {
    flex: 1; display: flex; align-items: center; gap: 8px; min-height: 28px; padding: 0 10px; border: 0;
    border-radius: calc(var(--elyra-radius) - 2px); background: none; color: var(--elyra-text);
    font: 13px var(--elyra-font); text-align: left; cursor: pointer;
  }
  .choice [role="menuitemcheckbox"]:focus-visible, .choice [role="menuitemcheckbox"]:hover:not(:disabled) { background: var(--elyra-raised); outline: none; }
  .choice [role="menuitemcheckbox"]:disabled { color: var(--elyra-muted); cursor: default; }
  .check { width: 12px; display: inline-flex; color: var(--elyra-accent); }
  .order { display: inline-flex; }
  .order button {
    width: 22px; height: 22px; border: 0; background: none; color: var(--elyra-muted); cursor: pointer; border-radius: 4px;
  }
  .order button:hover:not(:disabled) { color: var(--elyra-text); background: var(--elyra-raised); }
  .order button:disabled { opacity: .35; cursor: default; }
  .moving { user-select: none; }
  .moving th { cursor: grabbing; }
  th.dragged { color: var(--elyra-accent); }
  /* Filters (RFC 0069). */
  .funnel {
    display: inline-flex; align-items: center; justify-content: center; width: 20px; height: 20px; margin-left: 2px;
    vertical-align: middle; border: 0; border-radius: 4px; background: none; color: var(--elyra-muted); opacity: .55; cursor: pointer;
  }
  th:hover .funnel, .funnel:focus-visible, .funnel[aria-expanded="true"] { opacity: 1; }
  .funnel.on { opacity: 1; color: var(--elyra-accent); }
  .funnel:hover { background: var(--elyra-raised); }
  .funnel:focus-visible { outline: 2px solid var(--elyra-focus); outline-offset: 1px; }
  .chips { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .fetching { display: flex; align-items: center; gap: 10px; }
  .views-heading { padding: 6px 10px 2px; color: var(--elyra-muted); font-size: 11px; font-weight: 600; text-transform: uppercase; letter-spacing: 0.04em; }
  .group-head th, .group-head td { background: var(--elyra-surface); font-weight: 600; border-top: 1px solid var(--elyra-border); }
  .group-head th { position: static; z-index: auto; height: auto; padding: 8px 12px; color: var(--elyra-text); font-size: 13px; border-bottom: 1px solid var(--elyra-border); }
  .group-head { break-after: avoid; break-inside: avoid; }
  /* Pinned columns (RFC 0075): sticky at the start, the actions at the end, on the table's background. */
  .pin, .pin-end { position: sticky; z-index: 1; background: var(--elyra-table-bg, var(--elyra-bg)); }
  .pin-end { inset-inline-end: 0; }
  .group-head th.pin { position: sticky; }
  thead th.pin, thead th.pin-end { z-index: 3; background: var(--elyra-surface); }
  tfoot .pin, tfoot .pin-end, .group-head .pin, .group-head .pin-end { background: var(--elyra-surface); }
  tr.clickable:hover td.pin, tr.clickable:hover td.pin-end { background: var(--elyra-inset); }
  tr.selected td.pin, tr.selected td.pin-end { background: var(--elyra-accent-soft); }
  .scrolled .pin-edge { box-shadow: 6px 0 6px -6px var(--elyra-shadow-color, rgb(0 0 0 / 0.35)); }
  .scroll:not(.at-end) .pin-end { box-shadow: -6px 0 6px -6px var(--elyra-shadow-color, rgb(0 0 0 / 0.35)); }
  .order .pinned { color: var(--elyra-accent); }
  .fold {
    display: inline-flex; align-items: center; gap: 6px; padding: 0; border: 0; background: none;
    color: inherit; font: inherit; cursor: pointer; border-radius: 4px;
  }
  .fold:focus-visible { outline: 2px solid var(--elyra-focus); outline-offset: 2px; }
  .chevron { display: inline-flex; transition: transform var(--elyra-duration-fast) var(--elyra-ease); }
  .chevron.shut { transform: rotate(-90deg); }
  .group-count { margin-inline-start: 8px; color: var(--elyra-muted); font-weight: 400; }
  .fetching :global(.elyra-progress) { flex: 1; max-width: 240px; }
  .fetch-count { color: var(--elyra-muted); font-size: 12px; font-variant-numeric: tabular-nums; }
  .chips ul { display: flex; gap: 6px; flex-wrap: wrap; margin: 0; padding: 0; list-style: none; }
  .chip {
    display: inline-flex; align-items: center; gap: 4px; height: 24px; padding: 0 4px 0 10px; border-radius: 12px;
    background: var(--elyra-accent-soft); color: var(--elyra-text); font-size: 12px;
  }
  .chip button {
    display: inline-flex; align-items: center; justify-content: center; width: 18px; height: 18px; border: 0;
    border-radius: 9px; background: none; color: var(--elyra-muted); cursor: pointer;
  }
  .chip button:hover { color: var(--elyra-text); background: var(--elyra-raised); }
  .chip button:focus-visible { outline: 2px solid var(--elyra-focus); }
  .filter-panel {
    position: absolute; z-index: 60; display: grid; gap: 10px; min-width: 220px; padding: 12px;
    border: 1px solid var(--elyra-border); border-radius: var(--elyra-radius-lg); background: var(--elyra-raised);
    color: var(--elyra-text); box-shadow: var(--elyra-shadow); outline: none;
  }
  .filter-panel .options { display: grid; gap: 6px; max-height: 240px; overflow: auto; }
  .filter-panel .range { display: flex; align-items: center; gap: 6px; }
  .filter-panel .range :global(.elyra-input) { width: 100px; }
  .filter-actions { display: flex; justify-content: flex-end; gap: 6px; }
  .scroll { overflow-x: auto; border: 1px solid var(--elyra-border); border-radius: var(--elyra-radius); }
  table { width: 100%; border-collapse: collapse; font-variant-numeric: tabular-nums; }
  th {
    position: sticky; top: 0; z-index: 2; padding: 0 12px; height: 34px; text-align: left; white-space: nowrap;
    background: var(--elyra-surface); color: var(--elyra-muted); font-size: 12px; font-weight: 600;
    border-bottom: 1px solid var(--elyra-border);
  }
  td { padding: 8px 12px; border-bottom: 1px solid var(--elyra-border); vertical-align: middle; }
  tbody tr:last-child td { border-bottom: 0; }
  .end { text-align: right; }
  .sort {
    display: inline-flex; align-items: center; gap: 4px; padding: 0; border: 0; background: none;
    color: inherit; font: inherit; cursor: pointer;
  }
  .sort:hover { color: var(--elyra-text); }
  .sort:focus-visible { outline: 2px solid var(--elyra-focus); outline-offset: 2px; border-radius: 3px; }
  .arrow { display: inline-flex; opacity: 0; transform: rotate(180deg); transition: opacity var(--elyra-duration-fast), transform var(--elyra-duration-fast); }
  .sort:hover .arrow { opacity: .5; }
  .arrow.on { opacity: 1; }
  .arrow.desc { transform: none; }
  tr.clickable { cursor: pointer; }
  tr.clickable:hover td { background: var(--elyra-inset); }
  tr.clickable:focus-visible { outline: 2px solid var(--elyra-focus); outline-offset: -2px; }
  tr.selected td { background: var(--elyra-accent-soft); }
  /* Editing in the table (RFC 0078): the grid's focus on a cell, its editor and its message. */
  td[tabindex]:focus-visible { outline: 2px solid var(--elyra-focus); outline-offset: -2px; }
  td.editing { position: relative; padding-block: 0; }
  td.editable { cursor: cell; }
  .cell-editor {
    width: 100%;
    box-sizing: border-box;
    font: inherit;
    color: inherit;
    background: var(--elyra-inset);
    border: 1px solid var(--elyra-focus);
    border-radius: var(--elyra-radius);
    padding: 3px 6px;
    margin: 0;
  }
  .cell-editor.end { text-align: end; }
  .cell-editor[aria-invalid="true"] { border-color: var(--elyra-danger); }
  .cell-error {
    position: absolute;
    inset-inline-start: 0;
    top: 100%;
    z-index: 3;
    padding: 4px 8px;
    border-radius: 4px;
    background: var(--elyra-danger);
    color: var(--elyra-on-danger, #fff);
    font-size: 0.85em;
    white-space: nowrap;
  }
  /* Many cells at once (RFC 0079): a range's cells, and a cell whose write failed. */
  td.in-range, tr td.in-range.pin { background: var(--elyra-accent-soft); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--elyra-accent) 35%, transparent); }
  td.failed { box-shadow: inset 0 0 0 2px var(--elyra-danger); }
  /* A related record (RFC 0082): its editor fills the cell. */
  .cell-ref :global(.elyra-combobox) { width: 100%; min-width: 12em; }
  /* A filter by a related record (RFC 0083): the chosen, under its search. */
  .ref-chosen { list-style: none; margin: 8px 0 0; padding: 0; display: flex; flex-wrap: wrap; gap: 4px; }
  /* A new row (RFC 0081): the one typed into, and the rows just added. */
  tr.new-row td { border-top: 1px dashed var(--elyra-border); }
  .new-hint { color: var(--elyra-muted); }
  tr.added td { background: color-mix(in srgb, var(--elyra-accent-soft) 50%, transparent); }
  .added-mark {
    margin-inline-end: 6px;
    padding: 0 5px;
    border-radius: 4px;
    background: var(--elyra-accent-soft);
    color: var(--elyra-accent);
    font-size: 0.8em;
  }
  /* A value for the selected rows (RFC 0080): the panel under the bar. */
  .set-panel {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--elyra-border);
    background: var(--elyra-surface);
  }
  .set-panel .cell-editor { width: auto; min-width: 12em; }
  .set-error { flex-basis: 100%; color: var(--elyra-danger); font-size: 0.85em; }
  .pick { width: 1%; padding-right: 0; }
  .pending {
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-inline-end: 6px;
    border-radius: 50%;
    background: var(--elyra-accent);
    vertical-align: middle;
  }
  table.fixed { table-layout: fixed; width: var(--elyra-table-width); }
  table.fixed th, table.fixed td:not(.actions):not(.pick) { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .grip {
    position: absolute; top: 0; right: 0; width: 7px; height: 100%; cursor: col-resize;
    touch-action: none; outline: none;
  }
  .grip::after { content: ""; position: absolute; top: 9px; bottom: 9px; right: 0; width: 1px; background: var(--elyra-border); }
  .grip:hover::after, .grip.active::after, .grip:focus-visible::after { width: 2px; background: var(--elyra-accent); }
  .resizing { user-select: none; cursor: col-resize; }
  .bulk {
    display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap;
    padding: 6px 6px 6px 12px; border-radius: var(--elyra-radius);
    background: var(--elyra-accent-soft); border: 1px solid color-mix(in srgb, var(--elyra-accent) 35%, transparent);
  }
  .count { font-weight: 500; font-variant-numeric: tabular-nums; }
  .bulk-actions { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .actions { text-align: right; white-space: nowrap; }
  .actions :global(.elyra-button + .elyra-button) { margin-left: 6px; }
  .hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); }
  .foot { display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap; }
  .total { color: var(--elyra-muted); font-variant-numeric: tabular-nums; }
  /*
   * On paper (RFC 0062): every loaded row, the head again on each page, no
   * row split; what's for the hand (search, selection, actions, paging,
   * resizing) stays behind.
   */
  /* Totals (RFC 0067): under the columns, a line above them. */
  tfoot th, tfoot td {
    padding: 0 12px; height: 36px; text-align: left; white-space: nowrap; font-weight: 600;
    background: var(--elyra-surface); color: var(--elyra-text); border-top: 1px solid var(--elyra-border);
  }
  tfoot th { position: static; font-size: 13px; }
  tfoot .end { text-align: right; }
  tfoot tr.selection th, tfoot tr.selection td { color: var(--elyra-muted); border-top-style: dashed; }
  @media print {
    .tools, .bulk, .foot, .grip, .pick, .actions, .funnel, .chips button, tfoot tr.selection { display: none; }
    /* Once, after the last row: not at the foot of every page. */
    tfoot { display: table-row-group; }
    tfoot th, tfoot td { background: none; }
    .scroll { overflow: visible; border-radius: 0; }
    table.fixed { table-layout: auto; width: 100%; }
    table.fixed th, table.fixed td:not(.actions):not(.pick) { white-space: normal; overflow: visible; }
    thead { display: table-header-group; }
    th { position: static; background: none; }
    tr { break-inside: avoid; }
    tr.selected td, tr.clickable:hover td { background: none; }
    .group-head th, .group-head td { background: none; }
    .chevron { display: none; }
    .pin, .pin-end { position: static; box-shadow: none; background: none; }
  }
  /* In a report (RFC 0064), on screen too: the print form. */
  :global(.elyra-paper) .tools, :global(.elyra-paper) .bulk, :global(.elyra-paper) .foot,
  :global(.elyra-paper) .grip, :global(.elyra-paper) .pick, :global(.elyra-paper) .actions,
  :global(.elyra-paper) tfoot tr.selection, :global(.elyra-paper) .chips button { display: none; }
  :global(.elyra-paper) tfoot th, :global(.elyra-paper) tfoot td { background: none; }
  :global(.elyra-paper) .scroll { overflow: visible; border-radius: 0; }
  :global(.elyra-paper) th { position: static; background: none; }
  :global(.elyra-paper) .group-head td { background: none; }
  :global(.elyra-paper) .chevron { display: none; }
</style>
