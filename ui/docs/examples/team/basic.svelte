<script>
  import { Person, TakeIt, Team } from "@elyra/ui";

  const support = { id: "1", name: "Support" };
  let handler = $state(null);

  // In an app, the command: `api.cases_take(id)`, which sets the handler to the user.
  const ontake = async () => {
    handler = { id: "9", name: "Grace Hopper" };
    return { handler_id: "9" };
  };
</script>

<p>Queue: <Team team={support} /></p>
<p>Handler: <Person person={handler} /></p>
<TakeIt can={handler === null} {ontake} />
