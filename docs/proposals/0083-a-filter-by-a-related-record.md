# RFC 0083 — A filter by a related record: the customers picked by searching

**Status:** implemented (2026-11-30) · **Target:** 0.66.0 · builds on [RFC 0069](0069-filters.md), [RFC 0071](0071-lists-over-laravel.md) and [RFC 0082](0082-a-related-record-in-a-cell.md) · see [Decisions](#decisions)

## Summary

"Invoices for Acme and Globex" is the filter a list of invoices is used
with most. RFC 0069's filters take text, numbers, dates and options; a
`belongs_to` column has none, because 3,000 customers aren't options.
RFC 0082 gave such a column a `ref`, which knows how to search them and
name them. This RFC lets the column filter by it.

```svelte
{
  key: "customer_id",
  label: "Customer",
  ref: { search: (s) => api.customers_index({ search: s, per_page: 20 }), find: (id) => api.customers_show(id) },
  filter: "ref",
}
```

- **The panel:** a search for the records, each pick added to a list of
  the ones chosen, each with a way to take it out. *Apply* filters by
  them.
- **The chip** says them by name: "Customer: Acme Ltd, Globex".
- **`query.filters.customer_id`** is the keys, `[1, 2]`, as an options
  filter's values are: a plain array filters itself, a command and
  Laravel's `elyraList` take it as `options` (`whereIn`), unchanged.
- **Saved views** (RFC 0070) keep the keys; their names come back by
  `find`.
- **`make:resource`** gives a parent with a resource `filter: "ref"`,
  and the command's filters a `Vec` of its keys.

## Motivation

- **The most used filter isn't there.** A list of invoices is filtered by
  customer, tasks by project, orders by supplier. Today that's the
  search box, which also matches the text in every other column.
- **The pieces exist.** The filters' panel, chips, `query.filters` and
  views (RFCs 0069, 0070); options filtered by `whereIn` in the command
  (`filter_options`) and in `elyraList` (`options`); and `ref`'s search
  and names (RFC 0082).

## Current state (0.67)

- A column's `filter` is `"text"`, `"range"`, `"dates"`, `{ options }`
  or `"options"`. Its panel sets `query.filters[key]`; an options
  filter's value is a list of the options' values, and its chip their
  labels.
- A command's `{Model}Filters` has `Option<Vec<T>>` for an options
  filter, applied with `filter_options` (`IN`); `elyraList`'s `options`
  kind is `whereIn`.
- `make:resource` gives a field a filter by its kind; a reference has
  none.
- A `ref` column (RFC 0082) shows names, found once a key, and searches
  its records with `search`.

## Design

### `filter: "ref"`

On a column with a `ref`. Its funnel opens the panel:

- **A search:** a `Combobox` over `ref.search`. A pick adds the record
  to the list below it, and empties the search for the next.
- **The chosen:** each by its name, with a button to take it out
  (`removeFilterValue(name)`, "Remove Acme Ltd").
- ***Apply*** sets `query.filters[key]` to their keys, in the order
  picked; *Clear* takes the filter off, as for every filter.
- **The chip:** "Customer: Acme Ltd, Globex"; past three, "Customer: Acme
  Ltd and 3 more".

### What it filters

- **A plain array** keeps the rows whose key is one of them, as an
  options filter does.
- **A live page's command** gets `filters: { customer_id: [1, 2] }`: the
  same shape as an options filter, so `filter_options` and `elyraList`'s
  `options` apply it as they are.
- **No match** is the list's empty state, as for any filter.

### Names

The panel and the chip use the table's names (RFC 0082). A view or a
query that comes with keys the table hasn't named yet finds them with
`find`, and shows the keys until then.

### `make:resource`

- A reference whose parent has a resource gets `filter: "ref"` with its
  `ref` (RFC 0082), and is one the user may group by, as every filtered
  column is (RFC 0074).
- The command's `{Model}Filters` gets `Option<Vec<{key type}>>` for it,
  applied with `filter_options`; with `--backend`, the controller's
  `elyraList` gets it as `'options'`.

### Words

`addFilterValue`, `removeFilterValue(name)`, `chipMore(first, n)`, in
`words.js` and `en`/`nb`.

## Implementation plan

1. `ui/src/internal/filters.js`: the `ref` kind (its rows, its
   emptiness, its chip from names).
2. `Table.svelte`: the panel's search and chosen list, the chip by
   names, keys from a view named by `find`.
3. Words.
4. `rata make:resource`: `filter: "ref"`, the filters' `Vec`, the
   controller's `'options'`; tests and the smoke.
5. Tests: the panel's pick, take out, apply and clear; the chip by name
   and past three; a plain array filtered; a live page's query; a view's
   keys named; the generated command filtering by keys.
6. Docs: `table.md` (filters), the skill, `resources.md`, CHANGELOG.

## Open questions

1. **More than one record, or one?** *Recommendation:* more than one, as
   an options filter is. "Acme and Globex" is a common ask, and one is
   the same with a list of one.
2. **The panel's list as checkboxes of recent picks?** *Recommendation:*
   no. The chosen are listed with a way to take each out; recent picks
   are what a saved view is for.
3. **"Has none" (`customer_id` empty)?** *Recommendation:* not in this
   RFC. It's a different filter (`IS NULL`) for the command and
   `elyraList`, and few lists need it.

## Decisions

Accepted 2026-11-30, with the open questions' recommendations:

1. **More than one record**, as an options filter has.
2. **No list of recent picks**: the chosen are listed, each with a way
   out; recent picks are a saved view's.
3. **No "has none" filter** in this RFC.

## As built

As designed, with these differences:

- **The panel's search re-opens empty after each pick**, for the next;
  <kbd>Enter</kbd> picking from its list doesn't apply the filter, only
  *Apply* or <kbd>Enter</kbd> with the list closed does.
- **`make:resource`'s filter is for a parent with a resource**: one
  without stays unfiltered, as it has no search. The command's filter is
  `Option<Vec<key>>` with `filter_options`, the controller's hint
  `'options'`, and the column is one the user may group by.
- **The chip's "and 2 more"** is `chipMore(first, n)`, with the first
  three names.

## Not in this RFC

- A filter for rows with no related record.
- Filtering by a related record's own fields ("customers in Oslo").
- Many-to-many (`belongs_to_many`) filters.

## Alternatives considered

- **An options filter with every record.** Fine for five teams, not for
  3,000 customers, and the options would go stale.
- **The search box.** It finds "Acme" in every column, and can't say
  "these two".
