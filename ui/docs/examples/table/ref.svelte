<script>
  import { Table } from "@elyra/ui";

  const customers = [
    { id: 1, name: "Ada Lovelace" },
    { id: 2, name: "Grace Hopper" },
    { id: 3, name: "Kristen Nygaard" },
    { id: 4, name: "Ole-Johan Dahl" },
  ];
  let invoices = $state([
    { id: 2041, number: "2041", customer_id: 1, amount: 12400 },
    { id: 2042, number: "2042", customer_id: 2, amount: 860 },
    { id: 2043, number: "2043", customer_id: 1, amount: 3150 },
  ]);

  // In an app, the customers' commands: `api.customers_index(...)` and `api.customers_show(id)`.
  const customer = {
    search: async (term) => customers.filter((c) => c.name.toLowerCase().includes(term.toLowerCase())),
    find: async (id) => customers.find((c) => c.id === id),
  };
  async function oneditrow(row, values) {
    invoices = invoices.map((i) => (i.id === row.id ? { ...i, ...values } : i));
  }
</script>

<!-- The customer is a key in the row, shown by name: Enter searches, and a name pasted is found. -->
<Table
  rows={invoices}
  {oneditrow}
  label="Invoices"
  columns={[
    "number",
    { key: "customer_id", label: "Customer", ref: customer, edit: "ref" },
    { key: "amount", align: "end", edit: "number" },
  ]}
/>
