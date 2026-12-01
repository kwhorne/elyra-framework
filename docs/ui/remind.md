# Remind and Reminders

A reminder on a record ([RFC 0095](../proposals/0095-a-reminder-on-a-record.md)):
"remind me about this on Friday". `<Remind>` sets one from the record's
header; `<Reminders>` lists the user's own, for a *Reminders* page. A
reminder is its user's: a record, a time and a note. When it's due, the
user is told: by the OS in a local app (`RemindersProvider`), in
Laravel's notifications over a backend (`php artisan elyra:reminders`).

<!-- example: remind/basic -->
```svelte
<script>
  import { Remind, Reminders } from "@elyra/ui";

  const now = Math.floor(Date.now() / 1000);
  let kept = [
    { id: 1, model: "invoices", record: "2041", title: "2041", at: now - 3600, note: "Call if not paid", done_at: null, told_at: now },
    { id: 2, model: "invoices", record: "2040", title: "2040", at: now + 3 * 86400, note: "", done_at: null, told_at: null },
  ];
  let changed = $state(0);
  const write = (next) => {
    kept = next;
    changed++;
  };

  // In an app, the commands: `api.invoices_reminders(id)`, `api.invoices_remind(id, at, note)`, `api.reminders_index(done)`, …
  const of = async () => kept.filter((r) => r.record === "2041" && !r.done_at);
  const onremind = async (at, note) => {
    const made = { id: kept.length + 1, model: "invoices", record: "2041", title: "2041", at, note, done_at: null, told_at: null };
    write([...kept, made]);
    return made;
  };
  const mine = async (done) => kept.filter((r) => done || !r.done_at);
  const ondone = async (r) => write(kept.map((x) => (x.id === r.id ? { ...x, done_at: now } : x)));
  const onsnooze = async (r, at) => {
    const moved = { ...r, at, told_at: null };
    write(kept.map((x) => (x.id === r.id ? moved : x)));
    return moved;
  };
  const ondelete = async (r) => write(kept.filter((x) => x.id !== r.id));
</script>

<Remind {of} {onremind} {ondone} {ondelete} watch={changed} />
<Reminders of={mine} {ondone} {onsnooze} {ondelete} watch={changed} models={{ invoices: { one: "invoice" } }} href={(m, id) => `#/${m}/${id}`} />
```

- **Quick times** are the user's own clock's: *Later today* (three hours
  on, at the hour), *Tomorrow morning* (09:00), *Next Monday* (09:00,
  never today) and *In a week* (09:00); or a date and time. They're sent
  as unix seconds.
- **The note** is plain text, shown with the reminder and in the
  notification.
- **The button** shows how many open reminders the user has on the
  record; its panel lists them with *Done* and *Delete*.
- **`<Reminders>`** groups them *Overdue*, *Today* and *Upcoming*, with
  *Show done* the done ones too; each links to its record (`href`) and
  has *Done*, *Snooze* (in an hour, tomorrow morning, next Monday) and
  *Delete*.
- `watch` reads again when it changes: a live query's value, or a
  counter the page bumps.
- **In the OS's notice,** a due reminder has *Done* and *Snooze* (an
  hour on), locally from `RemindersProvider` and over Laravel with
  `NotificationActions::reminders(path)`
  ([RFC 0104](../proposals/0104-done-and-snooze-in-the-notice.md)).

`rata make:resource --remind` puts `<Remind>` in the detail view's
header; `rata make:reminders` writes the `#/reminders` page
([Resources](../resources.md#a-reminder-on-a-record)).

## Accessibility

- `<Remind>` is a button opening a non-modal panel (`role="dialog"`);
  the quick times are a group of buttons, the chosen one `aria-pressed`;
  the date and time and the note are labelled.
- `<Reminders>` is a `<section>` named "Reminders", a heading and a list
  per group; each time a `<time>` with its `datetime`.

## API

### Remind

| Prop | Type | Default | Description |
|---|---|---|---|
| `of` | `() => Promise<Reminder[]>` | — | The user's open reminders on the record: `{p}_reminders(id)`. |
| `onremind` | `(at: number, note: string) => Promise<Reminder>` | — | Sets one: `{p}_remind(id, at, note)`. Without it, only the list. |
| `ondone` | `(reminder: Reminder) => Promise<unknown>` | — | Marks one done: `reminders_done(reminder.id)`. |
| `ondelete` | `(reminder: Reminder) => Promise<unknown>` | — | Deletes one: `reminders_delete(reminder.id)`. |
| `watch` | `unknown` | — | Reads again whenever it changes. |
| `open` (bindable) | `boolean` | `false` | Whether its panel is open. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<span>`.

### Reminders

| Prop | Type | Default | Description |
|---|---|---|---|
| `of` | `(done: boolean) => Promise<Reminder[]>` | — | The user's reminders, the done ones too with `done`: `reminders_index(done)`. |
| `ondone` | `(reminder: Reminder) => Promise<unknown>` | — | Marks one done. |
| `onsnooze` | `(reminder: Reminder, at: number) => Promise<Reminder>` | — | Moves one to a later time: `reminders_snooze(reminder.id, at)`. |
| `ondelete` | `(reminder: Reminder) => Promise<unknown>` | — | Deletes one. |
| `href` | `(model: string, record: string) => string` | — | A reminder's record's link. |
| `models` | `Record<string, { one }>` | `{}` | What each model calls a record ("invoice"). |
| `watch` | `unknown` | — | Reads again whenever it changes. |
| `labels` | `object` | `{}` | Its words, translated. |
| `class` | `string` | `""` | |

Other attributes go to the `<section>`.
