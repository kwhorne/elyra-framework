# StageTimes

How long work sits in each stage, and how long it takes from start to
done ([RFC 0110](../proposals/0110-time-in-stage.md)). Over Laravel, with
`ElyraBackend::stages()` keeping each move, `elyraList` with `times=1`
answers it for the list's search and filters and a period
([backend](../backend.md#time-in-stage)).

<!-- example: stage-times/basic -->
```svelte
<script>
  import { StageTimes } from "@elyra/ui";

  const DAY = 86_400;
  const now = Math.floor(Date.now() / 1000);
  const times = {
    stages: [
      { key: "new", label: "New", closed: false, entered: 41, left: 38, median: 5 * 3600, p90: 2 * DAY, now: 3, oldest: now - DAY },
      { key: "open", label: "In progress", closed: false, entered: 38, left: 35, median: DAY, p90: 4 * DAY, now: 12, oldest: now - 6 * DAY },
      { key: "waiting", label: "Waiting", closed: false, entered: 12, left: 9, median: 2 * DAY, p90: 11 * DAY, now: 9, oldest: now - 70 * DAY },
      { key: "solved", label: "Solved", closed: true, entered: 30, left: 2, median: 3 * DAY, p90: 5 * DAY, now: 120, oldest: null },
    ],
    cycle: { count: 30, median: 4 * DAY, p90: 14 * DAY },
  };
</script>

<StageTimes {times} {now} />
```

- **`times`** is the server's answer: `{ stages: [{ key, label, closed,
  entered, left, median, p90, now, oldest }], cycle: { count, median, p90
  }, from, to }`, in seconds, `oldest` in Unix seconds.
- **A row per stage:** a bar for the median, the 90th percentile marked
  on it; every stage's bar on one scale (the longest 90th percentile), so
  the slow stage stands out. Then how many entered it and left it in the
  period, and how many are in it now and since when the oldest.
- **The cycle:** how many reached a closed stage in the period, and the
  median and 90th percentile of the time from their first stage.
- **Durations** read as one unit, *5 hours*, *2 days*, *3 weeks*, *2
  months*, in the app's words. No working days.

## Accessibility

- A table, its rows named by their stage. Each bar is an image named by
  its numbers (*Median 2 days, 90th percentile 11 days*), and the numbers
  are written beside it.

## API

### StageTimes

| Prop | Type | Default | Description |
|---|---|---|---|
| `times` | `object \| null` | `null` | The times: `{ stages, cycle, from, to }`. |
| `now` | `number` | — | The server's clock, Unix seconds, for the oldest; else this one's. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<section>`.
