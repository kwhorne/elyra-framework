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
