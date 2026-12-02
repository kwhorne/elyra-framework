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
