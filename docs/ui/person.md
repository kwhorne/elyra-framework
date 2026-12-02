# Person

A person on a record ([RFC 0096](../proposals/0096-assigned-to.md)): the
avatar and name of who it's assigned to, for a cell, a detail view or a
chip. A person field (`handler:user`) gives `{ id, name }` beside its id;
without one, it says *Nobody*.

<!-- example: person/basic -->
```svelte
<script>
  import { Person } from "@elyra/ui";
</script>

<!-- A person field's value, as the record's JSON gives it, and one with nobody. -->
<p><Person person={{ id: "9", name: "Grace Hopper" }} /></p>
<p><Person person={null} /></p>
```

- **Picked** in the form with a `Combobox` over `people(search)`
  (`Route::elyraPeople()`), and in the table as RFC 0082's `ref`.
- **In the history** a person field's change reads by name, "Handler
  from Ada to Grace": the line keeps the names
  ([History](history.md)).
- **Away** ([RFC 0105](../proposals/0105-away.md)): someone away shows a
  muted *away*, until when in its title; `/elyra/people` answers each
  person's `away`, or pass `away` (`{ until }`) yourself ([Away](away.md)).

## Accessibility

- The name is text; the avatar is the name's picture, said once.

## API

### Person

| Prop | Type | Default | Description |
|---|---|---|---|
| `person` | `{ id, name } \| null` | `null` | Who: a person field's value. |
| `away` | `{ until } \| null` | — | Whether they're away (RFC 0105): without it, `person.away`; `null` says they aren't. |
| `size` | `"sm" \| "md" \| "lg"` | `"sm"` | The avatar's size. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<span>`.
