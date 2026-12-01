# Team and TakeIt

A record given to a team, and taken by one of it
([RFC 0102](../proposals/0102-teams.md)). `<Team>` shows a team field's
team, as [`<Person>`](person.md) shows a person; `<TakeIt>` is the button
that sets the record's person field to the user, when they're in its
team and nobody has it yet. Over Laravel, `Route::elyraTeams()` keeps the
rules ([backend](../backend.md#teams)).

<!-- example: team/basic -->
```svelte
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
```

- **A team field** (`queue_id:team`) is picked from the teams the server
  lets the user see (`{p}_teams(search)`), and filtered by in the list.
- ***Take it*** is shown when `can`; someone who took it meanwhile is
  said, from the server's answer.
- **The inbox's *For my teams*** lists what's given to the user's teams
  and taken by nobody, with *Take it* on each ([Inbox](inbox.md)).
- **A team as an approval step** reads *Waiting for Finance*; any one of
  it decides ([Approval](approval.md#in-steps)).

## Accessibility

- The name is text; the initial is the name's picture, said once.
- *Take it* is a button; a failure is an alert beside it.

## API

### Team

| Prop | Type | Default | Description |
|---|---|---|---|
| `team` | `{ id, name } \| null` | `null` | The team: a team field's value, named. |
| `size` | `"sm" \| "md" \| "lg"` | `"sm"` | The initial's size. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<span>`.

### TakeIt

| Prop | Type | Default | Description |
|---|---|---|---|
| `can` | `boolean` | `true` | Whether it's shown: a team of the user's, and nobody has it. |
| `ontake` | `() => Promise<unknown>` | — | Takes it: `{p}_take(id)`. |
| `ondone` | `(answer) => void` | — | After it's taken, with the server's answer. |
| `size` | `"sm" \| "md"` | `"sm"` | The button's size. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<span>`.
