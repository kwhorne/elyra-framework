# Watch

Watching a record ([RFC 0094](../proposals/0094-watching-a-record.md)):
a toggle, *Watch* / *Watching*, and how many watch it. A watcher is told,
in Laravel's notifications ([NotificationBell](notification-bell.md)),
when someone else changes the record, deletes or restores it, or comments
on it.

<!-- example: watch/basic -->
```svelte
<script>
  import { Watch } from "@elyra/ui";

  // In an app, the commands: `api.invoices_watching(id)` and `api.invoices_watch(id, on)`.
  let kept = { watching: false, count: 2 };
  const of = async () => kept;
  const onwatch = async (on) => {
    kept = { watching: on, count: kept.count + (on ? 1 : -1) };
    return kept;
  };
</script>

<Watch {of} {onwatch} />
```

- **The toggle** shows the user's choice at once and takes the server's
  answer (`{ watching, count }`) when it comes; a write that fails puts
  it back and says why in its tooltip.
- **The count** ("3 watching") is everyone who watches it, the user too.
- **Watched without asking:** over Laravel, whoever creates a record,
  comments on it or is mentioned in it watches it from then on
  ([backend](../backend.md#watching-a-record)); the toggle stops it.
- `watch` reads again when it changes: the record's live value, say.

`rata make:resource --backend --watch` puts it in the detail view's
header, beside [`<Presence>`](presence.md).

## Accessibility

- A button with `aria-pressed`: pressed while the user watches.
- Its tooltip says what watching does, or why the last write failed.

## API

### Watch

| Prop | Type | Default | Description |
|---|---|---|---|
| `of` | `() => Promise<{ watching: boolean, count: number }>` | — | Whether the user watches it, and how many do: `{p}_watching(id)`. |
| `onwatch` | `(on: boolean) => Promise<{ watching, count }>` | — | Watches or stops: `{p}_watch(id, on)`. Without it, the toggle is disabled. |
| `watch` | `unknown` | — | Reads again whenever it changes. |
| `size` | `"sm" \| "md"` | `"sm"` | The button's size. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<span>`.
