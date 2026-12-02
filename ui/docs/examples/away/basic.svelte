<script>
  import { Away } from "@elyra/ui";

  const people = [
    { id: "2", name: "Bob Ross" },
    { id: "3", name: "Grace Hopper" },
  ];
  let state = { away: null, standing_in_for: [{ id: "4", name: "Linus", until: null }] };

  // In an app, the commands: `api.away()`, `api.set_away(input)` and `api.back()`.
  const of = async () => state;
  const onset = async (input) => {
    const standIn = people.find((p) => p.id === input.stand_in);
    state = { ...state, away: { from: input.starts_at, until: input.ends_at, stand_in: standIn, note: input.note, now: true } };
    return state;
  };
  const onback = async () => (state = { ...state, away: null });
</script>

<Away {of} {onset} {onback} {people} />
