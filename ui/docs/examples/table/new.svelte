<script>
  import { Table } from "@elyra/ui";

  let products = $state([
    { id: 1, name: "Oak table", price: 12400, stock: 4 },
    { id: 2, name: "Pine chair", price: 860, stock: 26 },
  ]);
  let next = 3;

  // In an app, the commands: `api.products_store(...)`, `api.products_update(...)`, `api.products_destroy(...)`.
  async function oncreate(values) {
    await new Promise((r) => setTimeout(r, 300));
    if (!values.name) throw Object.assign(new Error("invalid"), { errors: { name: ["A product needs a name."] } });
    const row = { id: next++, price: null, stock: 0, ...values };
    products = [...products, row];
    return row;
  }
  async function oneditrow(row, values) {
    products = products.map((p) => (p.id === row.id ? { ...p, ...values } : p));
  }
  async function ondelete(row) {
    products = products.filter((p) => p.id !== row.id);
  }
</script>

<!-- Type in the last row, or paste lines from a spreadsheet there; ⌘Z takes them back. -->
<Table
  rows={products}
  {oncreate}
  {oneditrow}
  {ondelete}
  newLabel="New product…"
  label="Products"
  columns={[
    { key: "name", create: "text" },
    { key: "price", align: "end", edit: "number" },
    { key: "stock", align: "end", edit: "number" },
  ]}
/>
