<script>
  import { History } from "@elyra/ui";

  const now = Math.floor(Date.now() / 1000);
  const lines = [
    { id: 4, at: now - 120, user: { id: "7", name: "Ada" }, action: "updated", changes: { status: ["open", "paid"] }, batch: "b1", batch_size: 340 },
    { id: 3, at: now - 3 * 3600, user: { id: "9", name: "Grace" }, action: "updated", changes: { amount: [12000, 12400], due: [null, "2026-12-05"] }, batch: null, batch_size: null },
    { id: 1, at: now - 3 * 86400, user: null, action: "created", changes: { number: [null, "2041"] }, batch: null, batch_size: null },
  ];

  // In an app, the command: `(before) => api.invoices_history(id, before)`.
  const of = async (before) => (before === null ? lines : []);
</script>

<History {of} fields={{ status: "Status", amount: "Amount", due: "Due" }} />
