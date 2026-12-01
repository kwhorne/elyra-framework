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
