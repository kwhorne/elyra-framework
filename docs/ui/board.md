# Board

A list by its stages ([RFC 0108](../proposals/0108-the-board.md)): a
column per stage ([RFC 0107](../proposals/0107-stages.md)), its count at
the top, the records as cards, moved from one column to the next. Over
Laravel, `elyraList` with `board=1` answers it in one request, by the
list's search and filters ([backend](../backend.md#the-board)).

<!-- example: board/basic -->
```svelte
<script>
  import { Board } from "@elyra/ui";

  const ways = { new: ["open"], open: ["waiting", "solved"], waiting: ["open", "solved"], solved: ["open"] };
  const card = (id, name, stage, due = null) => ({ id, name, due_on: due, stage_next: ways[stage] });
  const board = {
    stages: [
      { key: "new", label: "New", closed: false, count: 2, data: [card(1, "Acme", "new"), card(2, "Globex", "new")] },
      { key: "open", label: "In progress", closed: false, count: 2, data: [card(3, "Initech", "open", "2026-12-01"), card(4, "Hooli", "open")] },
      { key: "waiting", label: "Waiting", closed: false, count: 1, data: [card(5, "Umbrella", "waiting")] },
      { key: "solved", label: "Solved", closed: true, count: 12, data: [card(6, "Stark", "solved")] },
    ],
  };
</script>

<Board {board} due={(r) => r.due_on} onmove={async (record, to) => ({ stage: to, next: ways[to].map((key) => ({ key })) })} />
```

- **`board`** is the server's answer: `{ stages: [{ key, label, closed,
  count, data }] }`, each card with `stage_next`, the stages this user
  may move it to.
- **Moving:** drag a card to a column; one it may not go to is dimmed
  while it's dragged. Or the card's *Move to…*. It moves at once, and
  `onmove(record, to)` writes (`{p}_move(id, to)`); a refusal puts it
  back and says why.
- **A closed stage** is folded to its count; opened, its latest few.
- **More of a column:** `onmore(key, page)` answers its next page (the
  rows, or the board's answer for that stage).
- **A card** is the app's `card` snippet, or the default: its title (the
  record's `title`, `name`, or `title(record)`), `person(record)` and
  the `<DueBadge>` of `due(record)`; `onopen(record)` makes the title
  a link.
- **Time in its stage** ([RFC 0110](../proposals/0110-time-in-stage.md)):
  when the server keeps the moves, each card's `stage_since` reads *5
  days in this stage*, by the answer's `now`; a `stale` one has a warning
  border and *Stale*. See [StageTimes](stage-times.md) for the times of
  the whole list.

## Accessibility

- A card is focusable. **Space** picks it up, **←/→** choose among the
  stages it may go to, **Space** drops it, **Esc** puts it back; each
  step is said in a polite live region. **Enter** opens it, with
  `onopen`.
- Each column is a `<section>` named by its stage; a refusal is a
  `role="alert"`.

## API

### Board

| Prop | Type | Default | Description |
|---|---|---|---|
| `board` | `{ stages } \| null` | `null` | The board: each stage's `{ key, label, closed, count, data }`. |
| `onmove` | `(record, to) => Promise<object>` | — | Moves a card; answers its stage after (`{ next }`). |
| `onmore` | `(key, page) => Promise<array \| object>` | — | A column's next page. |
| `onopen` | `(record) => void` | — | Opens a card: its title is a link. |
| `card` | `Snippet<[record]>` | — | A card's content, instead of the default. |
| `title` | `(record) => string` | — | A card's title; else `title`, `name` or `#id`. |
| `person` | `Snippet<[record]>` | — | Who has it, on the default card. |
| `due` | `(record) => string \| number` | — | Its due date, as a `<DueBadge>`, on the default card. |
| `keyOf` | `(record) => key` | — | A card's key; else its `id`. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<div>`.
