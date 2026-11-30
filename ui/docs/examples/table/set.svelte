<script>
  import { Table } from "@elyra/ui";

  let invoices = $state(
    ["Ada Lovelace", "Grace Hopper", "Kristen Nygaard", "Ole-Johan Dahl", "Margaret Hamilton", "Edsger Dijkstra", "Barbara Liskov"].map((customer, i) => ({
      id: 2041 + i,
      customer,
      status: i % 3 === 0 ? "paid" : "overdue",
      reminded: false,
      owner: "",
    })),
  );
  let selected = $state([]);

  // In an app, the update command, once a row: `api.invoices_update(row.id, { ...inputOf(row), ...values })`.
  async function oneditrow(row, values) {
    await new Promise((r) => setTimeout(r, 200));
    invoices = invoices.map((i) => (i.id === row.id ? { ...i, ...values } : i));
  }
</script>

<!-- Select a few, then Set ▾ in the bar: a column, its value, and every selected row has it. -->
<Table
  rows={invoices}
  {oneditrow}
  select
  bind:selected
  perPage={5}
  label="Invoices"
  columns={[
    "customer",
    { key: "status", edit: { options: [["overdue", "Overdue"], ["paid", "Paid"]] } },
    { key: "reminded", edit: "boolean" },
    { key: "owner", edit: "text" },
  ]}
/>
