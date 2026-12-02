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
