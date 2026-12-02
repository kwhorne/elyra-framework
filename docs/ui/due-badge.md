# DueBadge

When a record's work is due
([RFC 0106](../proposals/0106-due-by.md)): *Due today*, *Due tomorrow*,
*Due Sat, Dec 5*, *Overdue*, *3 days overdue*, the overdue in the danger
colour. Over Laravel, a model's `$dueField` is the date, and the server
filters, sorts and tells by it ([backend](../backend.md#due-by)).

<!-- example: due-badge/basic -->
```svelte
<script>
  import { DueBadge } from "@elyra/ui";

  const day = (n) => {
    const d = new Date();
    d.setDate(d.getDate() + n);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  };
</script>

<p><DueBadge due={day(-3)} /> <DueBadge due={day(0)} /> <DueBadge due={day(1)} /> <DueBadge due={day(4)} /> <DueBadge due={day(30)} /></p>
```

- **A day** (`2026-12-12`) is due by its end; **a moment** (ISO, or Unix
  seconds as the inbox answers it) at that moment: earlier today is
  *Overdue*, later is *Due today*.
- **`now`** is the server's clock when it says (the inbox's `now`), so
  the badge and the server's order agree; without it, this clock.
- **In a list,** `make:resource --generate ... due_on:due` puts it in the
  column and on the record, with the list's *Due* filter and *Overdue*
  ([Resources](../resources.md)); **in the [inbox](inbox.md)**, beside
  each item that has a date.

## Accessibility

- It's text; the danger colour repeats what the words say.

## API

### DueBadge

| Prop | Type | Default | Description |
|---|---|---|---|
| `due` | `string \| number \| null` | `null` | The day (`YYYY-MM-DD`), the moment (ISO), or Unix seconds; nothing without one. |
| `now` | `number` | — | The clock, in Unix seconds: the server's when it says. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<span>`.
