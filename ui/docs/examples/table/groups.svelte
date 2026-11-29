<script>
  import { Table } from "@elyra/ui";

  const INVOICES = [
    { id: 2041, number: "2041", customer: "Ada Lovelace", status: "Open", amount: 12400.5 },
    { id: 2042, number: "2042", customer: "Grace Hopper", status: "Paid", amount: 860 },
    { id: 2043, number: "2043", customer: "Ada Lovelace", status: "Paid", amount: 3150 },
    { id: 2044, number: "2044", customer: "Kristen Nygaard", status: "Open", amount: 22000 },
    { id: 2045, number: "2045", customer: "Grace Hopper", status: "Open", amount: 1200 },
  ];
  const euros = (n) => new Intl.NumberFormat("en", { style: "currency", currency: "EUR" }).format(n);
</script>

<!-- A header folds its group (Alt-click: every group); right-click a header to group by it. -->
<Table
  rows={INVOICES}
  group="customer"
  groupable={["customer", "status"]}
  label="Invoices"
  columns={["number", "customer", "status", { key: "amount", align: "end", format: euros, total: "sum" }]}
/>
