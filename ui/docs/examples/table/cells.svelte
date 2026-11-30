<script>
  import { Table } from "@elyra/ui";

  let products = $state([
    { id: 1, name: "Oak table", group: "furniture", price: 12400, stock: 4, sold: true },
    { id: 2, name: "Pine chair", group: "furniture", price: 860, stock: 26, sold: true },
    { id: 3, name: "Wool rug", group: "textiles", price: 3150, stock: 9, sold: false },
    { id: 4, name: "Linen cushion", group: "textiles", price: 420, stock: 40, sold: true },
    { id: 5, name: "Brass lamp", group: "lighting", price: 2200, stock: 0, sold: false },
  ]);
  const euros = (n) => new Intl.NumberFormat("en", { style: "currency", currency: "EUR", maximumFractionDigits: 0 }).format(n ?? 0);

  // In an app, the update command, once a row: `api.products_update(row.id, { ...inputOf(row), ...values })`.
  async function oneditrow(row, values) {
    await new Promise((r) => setTimeout(r, 300));
    products = products.map((p) => (p.id === row.id ? { ...p, ...values } : p));
  }
</script>

<!-- Shift+↓ marks a range, ⌘V pastes a column of prices, ⌘D fills down, ⌘Z takes it back. -->
<Table
  rows={products}
  {oneditrow}
  label="Products"
  columns={[
    "name",
    { key: "group", edit: { options: [["furniture", "Furniture"], ["textiles", "Textiles"], ["lighting", "Lighting"]] } },
    { key: "price", align: "end", edit: "number", format: euros, total: "sum" },
    { key: "stock", align: "end", edit: "number" },
    { key: "sold", label: "On sale", edit: "boolean" },
  ]}
/>
