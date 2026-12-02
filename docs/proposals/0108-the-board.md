# RFC 0108 — The board: a list by its stages, a card moved from one to the next

**Status:** implemented (2026-12-02) · **Target:** 0.71.0 · builds on [RFC 0071](0071-lists-over-laravel.md), [RFC 0096](0096-assigned-to.md), [RFC 0106](0106-due-by.md) and [RFC 0107](0107-stages.md) · see [Decisions](#decisions)

## Summary

A support lead opens the cases on Monday and wants to see the week:
eight *New*, twelve *In progress*, three *Waiting for the customer*. The
list (RFC 0071) shows them as rows, and the stage (RFC 0107) as a badge
in one column; moving one means opening it and pressing *Mark as…*.
RFC 0107 left the board out: "the stages, rules and counts first, the
board on them next".

This RFC gives a list with stages a second view, the board:

- **A column per stage,** in the model's order, its count at the top,
  the records as cards: their title, the person assigned, the due badge.
- **Moved by dragging** a card to another column, or by the keyboard; a
  column the card may not go to is shown as closed while it's dragged,
  and the server's rules still decide.
- **The list's filters, search and saved views** narrow the board the
  same way, so *Assigned to me* on the board is the user's own cases.
- **Closed stages folded:** *Solved* shows its count and the latest few,
  not every case ever solved.

## Motivation

- **Work with stages is read by stage.** Cases, orders, leads and hiring
  are looked at as columns more often than as rows; "what's waiting" is
  a column, not a filter.
- **Moving is the common act,** and a drag is one; through the record's
  page it's three.
- **The pieces are there:** the stages and their rules (RFC 0107), the
  list's question and its filters (RFC 0071, 0069), a person and a due
  date on a record (RFC 0096, 0106). The board is their view.

## Current state (0.71)

- A list is a `<Table>` over `elyraList`; it filters by stage, and groups
  by a column (RFC 0074), each group's count beside it.
- `GET /{resource}/{id}/stage` answers where one record may go;
  `POST` moves it; `GET /elyra/stages/{resource}` the stages and the
  counts over all records.

## Design

### Over Laravel

- **The board's question is the list's:** `elyraList` takes `board=1`
  (with `'board' => 'stage'` in its options): each stage's first page
  (`per_stage`, 25 by default) and its count, by the same search and
  filters, in one answer: `{ stages: [{ key, label, closed, count, data:
  [...] }] }`. A closed stage answers its count and its latest few
  (`closed_per_stage`, 5).
- **More of one column:** `board=1&stage=open&page=2`, a column's next
  page.
- **Where a card may go:** each card has `stage_next` on the board's
  answer (the keys this user may move it to), so a drag shows the closed
  columns without asking per card. The move is RFC 0107's `POST
  /{resource}/{id}/stage`.
- **The order in a column:** by the list's sort (due date first when the
  model has one, then newest), not a hand-kept order.

### `@elyra/ui`

- **`<Board stages columns card onmove onmore>`:** a column per stage,
  each a header (label, count) and the cards; a closed stage folded to
  its count and latest few, opened on a click. A card is a snippet the
  app gives (`card`), or the default: title, `<Person>`, `<DueBadge>`.
- **Dragging:** a card dragged over a column it may go to highlights it;
  one it may not is dimmed. Dropped, the card moves at once and
  `onmove(record, to)` is called; a refusal puts it back with the
  server's message.
- **The keyboard:** a card is focusable; Space picks it up, ←/→ choose
  the column, Space drops, Esc puts it back; announced to a screen
  reader (*Case 2041, In progress, moved to Solved*).
- **Live:** the list follows the record's events (RFC 0017): another
  user's move moves the card here.

### rata

- **`make:resource --board`** with a `stage(...)` field over the backend:
  `{p}_board(query)` and the *Board* view (`#/{p}/board`), a toggle
  beside the list's (*List* / *Board*), the same filters and saved
  views; the card's title is the first field, the person and due fields
  when there are. Refused without a stage field.

### Words

`board`, `list`, `moveCard`, `pickedUp(title)`, `droppedIn(title,
stage)`, `cantMoveTo(stage)`, `showClosed(count)`, `moreInColumn(count)`.

## Implementation plan

1. Laravel: `elyraList`'s `board` (each stage's page and count,
   `stage_next` on the cards, a column's next page); the test app's
   customers; `framework/tests/laravel_board.rs`.
2. `@elyra/ui`: `<Board>`, dragging and the keyboard, folded closed
   stages; words, docs, gallery.
3. `ratatosk`: `--board`, the command, the view and the toggle; tests and
   the smoke (a browser check of a drag).
4. Docs: `backend.md`, `resources.md`, `ui/board.md`, the skills,
   CHANGELOG.

## Open questions

1. **One request for the board, or one per column?** *Recommendation:*
   one, by the list's question with `board=1`: the counts and first pages
   agree, and a filter changes the board at once. A column's next page
   is its own.
2. **A hand-kept order inside a column (drag to reorder)?**
   *Recommendation:* no, the list's sort. A rank column per record is a
   second thing to keep, and "what's due first" is the order people use.
3. **Closed stages: shown, folded or left out?** *Recommendation:*
   folded: the count and the latest five, opened on a click. Left out,
   a drag to *Solved* has nowhere to land; all shown, it's the longest
   column.
4. **Drag, or a menu on the card too?** *Recommendation:* both: drag,
   the keyboard, and the card's *Move to…* (RFC 0107's `<Stage>`), so it
   works without a mouse and on a touchpad.
5. **Is the board a separate route, or the list in another mode?**
   *Recommendation:* the list's mode (`#/{p}/board`), sharing its filters
   and saved views, so *Assigned to me* is the same on both.
6. **Swimlanes (rows by person or team)?** *Recommendation:* not in
   this RFC; a later one, on the list's groups (RFC 0074).

## Decisions

Accepted 2026-12-02, with the open questions' recommendations:

1. **One request for the board,** the list's question with `board=1`; a
   column's next page is its own.
2. **No hand-kept order:** a column is in the list's sort.
3. **Closed stages folded:** the count and the latest five, opened on a
   click.
4. **Drag, the keyboard and the card's *Move to…*.**
5. **The list's mode,** `#/{p}/board`, with its filters and saved views.
6. **No swimlanes** in this RFC.

## As built

As designed, with these differences:

- **The options:** `'board' => 'stage'` turns it on (the stage field is
  the model's); `per_stage` (25, at most `max_per_page`) and
  `closed_per_stage` (5) in the options, `per_stage` in the question.
  Each column answers its `page` too.
- **The order in a column** is the list's sort when the question names
  an allowed one other than the key (a list's default sort, which the
  generated list always sends). Else: due first, soonest first, the
  undated after, then newest; a closed stage by when its records
  changed, latest first.
- **The list's mode, not its Table:** `/{plural}/board` is the same
  `Index.svelte` with the same `query`, so its search (a search field
  above the board) and the head's *Assigned to me*, *Overdue* and
  *Waiting for me* narrow both. The saved views are picked in the list,
  whose filters the board then shows.
- **A card** by default is its title (`title(record)`, else `title`,
  `name`, `#id`), the `<DueBadge>` of `due(record)`, and its *Move to…*;
  `person` is a snippet the app gives (the generated board leaves it
  out), `card` replaces the whole.
- **Dragging** is the browser's drag and drop, so a mouse or a touchpad;
  the keyboard and *Move to…* are the rest. A refusal puts the card back
  and says why in a `role="alert"`.
- **Live:** `{plural}_board` is a live command, and a move dispatches
  `{Model}Updated`, so the board is read again after a move here or in
  any other window, and shows the server's order.
- **Tested** against the test app the Laravel CI job builds:
  `framework/tests/laravel_board.rs` is a step of its own (the stages in
  order with their counts, a column's order by due date, a closed stage's
  latest five, each card's `stage_next` for Ada and for Bob, the list's
  filter narrowing the board, a column's next page, a move shown); the
  component's tests (columns, folding, the menu, a refusal, dragging only
  where it may go, the keyboard, the next page); and a ticket's
  `--board` in the smoke. A drag in the smoke's browser is left to the
  component's tests.

## Not in this RFC

- Swimlanes by person, team or another field.
- A hand-kept order of cards, and work-in-progress limits per column.
- A board of a local (SQLite) resource, or of a field that isn't a
  stage.
- Editing a card's fields in place.

## Alternatives considered

- **The list grouped by stage (RFC 0074):** groups are there, but rows
  under headers don't read as columns, and moving still means opening
  the record.
- **A board per column request:** simpler on the server, but the counts
  and the pages can disagree while records move, and a filter is N
  requests.
- **A generic board over any options field:** a field without RFC 0107's
  rules has no ways to keep; the board's drag would be a free edit,
  which is what stages replaced.
