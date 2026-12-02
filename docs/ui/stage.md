# Stage and StageBadge

A record's stage, and the ways it moves on
([RFC 0107](../proposals/0107-stages.md)): *New → In progress → Solved*,
moved by a button, not typed in a field. Over Laravel, the model
declares its stages with `ElyraStages`, and the server keeps the rules:
which stage may follow which, who may move it there, and which needs an
approval ([backend](../backend.md#stages)).

<!-- example: stage/basic -->
```svelte
<script>
  import { Stage, StageBadge } from "@elyra/ui";

  const stages = [
    { key: "new", label: "New", closed: false },
    { key: "open", label: "In progress", closed: false },
    { key: "waiting", label: "Waiting", closed: false },
    { key: "solved", label: "Solved", closed: true },
  ];
  const ways = { new: ["open"], open: ["waiting", "solved"], waiting: ["open", "solved"], solved: ["open"] };
  const stateOf = (key) => {
    const here = stages.find((s) => s.key === key);
    return { stage: key, label: here.label, closed: here.closed, next: ways[key].map((k) => stages.find((s) => s.key === k)) };
  };
  let current = $state(stateOf("new"));
</script>

<p>{#each stages as s (s.key)}<StageBadge stage={s.key} {stages} /> {/each}</p>
<Stage bind:current {stages} onmove={async (to) => stateOf(to)} />
```

- **`<Stage>`** reads the record's stage with `of()` (as `{p}_stage(id)`
  does: `{ stage, label, closed, next }`), or is given it as `current`.
  One way on is a button, *Mark as Solved*; more, *Move to…* and a menu.
  `next` is only where this person may move it, so a stage that needs an
  approval or an ability they don't have isn't offered.
- **`onmove(to)`** moves it (`{p}_move(id, to)`) and answers the stage
  after; the server's refusal (*New can't go to Solved*, *Not approved
  yet*) is said beside it.
- **`<StageBadge>`** is the stage alone, for a list's cell: the first
  stage plain, a closed one done (green), the rest under way. `stages`
  (`GET /elyra/stages/{resource}`) names the keys.
- **In a list,** `make:resource --backend --generate ... stage:stage(new,open,solved)`
  puts the badge in the column, `<Stage>` on the record, and the list's
  *Stage* filter ([Resources](../resources.md)).

## Accessibility

- The badge is text; its colour repeats what the label says.
- The menu is a `<Dropdown>`: ↓/↑, Enter and Esc. A refusal is a
  `role="alert"`.

## API

### Stage

| Prop | Type | Default | Description |
|---|---|---|---|
| `of` | `() => Promise<object>` | — | Reads the record's stage: `{ stage, label, closed, next }`. |
| `current` (bindable) | `object \| null` | `null` | The stage, when it's given. |
| `onmove` | `(to) => Promise<object>` | — | Moves it; answers the stage after. |
| `ondone` | `(current) => void` | — | After a move. |
| `stages` | `array` | `[]` | The model's stages, `{ key, label, closed }`, for the badge. |
| `size` | `string` | `"sm"` | The button's size. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<span>`.

### StageBadge

| Prop | Type | Default | Description |
|---|---|---|---|
| `stage` | `string \| object \| null` | `null` | Its key, or `{ key, label, closed }`; nothing without one. |
| `stages` | `array` | `[]` | The model's stages, to name a key and say if it's closed. |
| `since` | `number \| null` | `null` | When it entered the stage, Unix seconds (RFC 0110): *Waiting · 5 days*. |
| `stale` | `boolean` | `false` | Longer than the stage's `stale`: the warning colour. |
| `now` | `number` | — | The server's clock, Unix seconds; else this one's. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<Badge>`.
