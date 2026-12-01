<script>
  import { Activity } from "@elyra/ui";

  const now = Math.floor(Date.now() / 1000);
  const ada = { id: "7", name: "Ada" };
  const grace = { id: "9", name: "Grace" };
  const lines = [
    { id: 9, model: "invoices", record: "2041", title: "2041", at: now - 120, user: ada, action: "updated", changes: { status: ["open", "paid"] }, batch: null, batch_size: null },
    { id: 8, model: "invoices", record: "2040", title: "2040", at: now - 3600, user: grace, action: "updated", changes: { status: ["open", "sent"] }, batch: "b1", batch_size: 3 },
    { id: 4, model: "customers", record: "12", title: "Fjord AS", at: now - 26 * 3600, user: grace, action: "deleted", changes: {}, batch: null, batch_size: null },
    { id: 3, model: "customers", record: "13", title: "Nord Bygg", at: now - 27 * 3600, user: null, action: "created", changes: {}, batch: null, batch_size: null },
  ];
  const rows = [
    { id: 6, model: "invoices", record: "2038", title: "2038" },
    { id: 7, model: "invoices", record: "2039", title: "2039" },
    { id: 8, model: "invoices", record: "2040", title: "2040" },
  ];

  const notes = [
    { id: 5, model: "invoices", record: "2041", title: "2041", at: now - 600, author: grace, body: "@[Ada](7), paid by card, so no reminder.", mentions: [ada], edited_at: null },
  ];

  // In an app, the commands: `api.activity_index`, `api.activity_comments`, `api.activity_batch`, `api.activity_users`.
  const of = async (query) =>
    query.before !== null
      ? []
      : lines.filter(
          (l) => query.models.includes(l.model) && (!query.user || l.user?.id === query.user) && (!query.actions.length || query.actions.includes(l.action)),
        );
  const comments = async (query) =>
    query.before !== null
      ? []
      : notes.filter(
          (c) => query.models.includes(c.model) && (!query.user || c.author?.id === query.user) && (!query.actions.length || query.actions.includes("commented")),
        );
  const batch = async () => rows;
  const users = async () => [ada, grace];
  const models = {
    invoices: { label: "Invoices", one: "invoice", fields: { status: "Status" } },
    customers: { label: "Customers", one: "customer" },
  };
</script>

<Activity {of} {comments} {batch} {users} {models} href={(model, id) => `#/${model}/${id}`} />
