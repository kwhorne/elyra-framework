<script>
  import { Button, Table } from "@elyra/ui";

  const INVOICES = [
    { id: 2041, number: "2041", customer: "Ada Lovelace", issued: "2026-10-05", due: "2026-11-05", status: "Open", amount: 12400.5, project: "Analytical engine", note: "Second instalment" },
    { id: 2042, number: "2042", customer: "Grace Hopper", issued: "2026-10-07", due: "2026-11-07", status: "Paid", amount: 860, project: "COBOL training", note: "Two days in Arlington" },
    { id: 2043, number: "2043", customer: "Kristen Nygaard", issued: "2026-10-12", due: "2026-11-12", status: "Open", amount: 3150, project: "Simula review", note: "Class and object" },
  ];
</script>

<!-- Scroll sideways: the number stays, and so does Open; the Columns menu pins others. -->
<Table
  rows={INVOICES}
  choosable
  label="Invoices"
  columns={[
    { key: "number", pin: true, width: 90 },
    { key: "customer", width: 180 },
    { key: "issued", width: 120 },
    { key: "due", width: 120 },
    { key: "status", width: 100 },
    { key: "amount", align: "end", width: 120 },
    { key: "project", width: 200 },
    { key: "note", width: 240 },
  ]}
>
  {#snippet actions(row)}
    <Button size="sm">Open</Button>
  {/snippet}
</Table>
