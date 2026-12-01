<script>
  import { Inbox } from "@elyra/ui";

  const now = Math.floor(Date.now() / 1000);
  let inbox = {
    waiting: [{ model: "invoices", record: "2041", kind: "invoice", title: "2041", url: "/invoices/2041", since: now - 3600 }],
    assigned: [
      { model: "cases", record: "88", kind: "case", title: "Broken delivery", url: "/cases/88", since: now - 86400 },
      { model: "cases", record: "91", kind: "case", title: "Refund", url: "/cases/91", since: now - 2 * 86400 },
    ],
    reminders: [{ model: "customers", record: "7", kind: "customer", title: "Grace Hopper", url: "/customers/7", since: now - 600, reminder: { id: 3, at: now - 600, note: "Call about the renewal" } }],
    counts: { waiting: 1, assigned: 2, reminders: 1 },
  };
  const without = (item) => {
    const reminders = inbox.reminders.filter((r) => r.reminder.id !== item.reminder.id);
    inbox = { ...inbox, reminders, counts: { ...inbox.counts, reminders: reminders.length } };
  };
  const decided = (item) => {
    const waiting = inbox.waiting.filter((w) => w.record !== item.record);
    inbox = { ...inbox, waiting, counts: { ...inbox.counts, waiting: waiting.length } };
  };

  // In an app, the commands: `api.inbox_index()`, `api.inbox_done(id)`, `api.invoices_approve(id)`, …
  const of = async () => inbox;
  const ondone = async (item) => without(item);
  const onsnooze = async (item) => without(item);
  const onapprove = async (item) => decided(item);
  const ondecline = async (item) => decided(item);
</script>

<Inbox {of} {ondone} {onsnooze} {onapprove} {ondecline} />
