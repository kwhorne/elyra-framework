# Away

A user's period away, and who decides their approvals meanwhile
([RFC 0105](../proposals/0105-away.md)). The approval stays asked of the
person away; their stand-in may approve or decline it in their place, by
the same rules, and the row keeps who did and for whom. Over Laravel,
`Route::elyraAway()` keeps the periods ([backend](../backend.md#away)).

<!-- example: away/basic -->
```svelte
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
```

- **The form:** from (today: it starts now), until (the last day away;
  empty, until they're back), who decides, a note. Setting it again
  replaces the period.
- **`banner`** is the short form for the layout: *You're away until 14
  Dec 2026; Bob decides for you.* with *I'm back*, and *You decide for
  Linus while they're away.*; nothing when neither holds.
- **Elsewhere:** [`<Person>`](person.md) shows *away* on someone who is
  (the people picker's answer says so); [`<Approval>`](approval.md)
  says *Waiting for Linus (away until 14 Dec 2026; Bob decides)* and
  *Approved by Bob for Linus*; the [inbox](inbox.md) marks what the user
  decides for someone else *for Linus*.

## Accessibility

- The state is text; the banner is a `status`, read when it appears.
- The dates are [`<DatePicker>`](date-picker.md)s, the stand-in a
  [`<Combobox>`](combobox.md); a failure is an alert.

## API

### Away

| Prop | Type | Default | Description |
|---|---|---|---|
| `of` | `() => Promise<{ away, standing_in_for }>` | — | Reads it: `away()`. |
| `onset` | `({ stand_in, starts_at, ends_at, note }) => Promise` | — | Sets the period: `set_away(input)`; answers as `of`. Without it, no form. |
| `onback` | `() => Promise` | — | Ends it: `back()`. |
| `people` | `list \| (search) => Promise<list>` | — | The stand-in's picker: `{ id, name }`. |
| `banner` | `boolean` | `false` | The short form for the layout. |
| `watch` | `unknown` | — | Reads again when it changes. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

`away` is `{ from, until, stand_in: { id, name }, note, now }` or `null`;
`until` is when they're back (Unix seconds, the midnight after the last
day), or `null` until they say so. `standing_in_for` is `[{ id, name,
until }]`.

Other attributes go to the `<section>` (the banner's `<div>`).
