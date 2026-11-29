<script>
  import { Table } from "@elyra/ui";

  let invoices = $state([
    { id: 2041, customer: "Ada Lovelace", status: "open", amount: 12400, due: "2026-12-05", sent: true },
    { id: 2042, customer: "Grace Hopper", status: "paid", amount: 860, due: "2026-12-07", sent: true },
    { id: 2043, customer: "Kristen Nygaard", status: "open", amount: 3150, due: "2026-12-12", sent: false },
    { id: 2044, customer: "Ole-Johan Dahl", status: "open", amount: 22000, due: "2026-12-14", sent: false },
  ]);
  const euros = (n) => new Intl.NumberFormat("en", { style: "currency", currency: "EUR", maximumFractionDigits: 0 }).format(n ?? 0);

  // In an app, the update command: `api.invoices_update(row.id, { ...inputOf(row), [key]: value })`.
  async function onedit(row, key, value) {
    await new Promise((r) => setTimeout(r, 400));
    if (key === "amount" && value < 0) throw Object.assign(new Error("invalid"), { errors: { amount: ["Not below zero."] } });
    invoices = invoices.map((i) => (i.id === row.id ? { ...i, [key]: value } : i));
  }
</script>

<!-- A paid invoice isn't changed. -->
<Table
  rows={invoices}
  {onedit}
  editable={(row) => row.status !== "paid"}
  label="Invoices"
  columns={[
    "customer",
    { key: "status", edit: { options: [["open", "Open"], ["paid", "Paid"]] } },
    { key: "amount", align: "end", edit: "number", format: euros, total: "sum" },
    { key: "due", edit: "date" },
    { key: "sent", edit: "boolean" },
  ]}
/>
