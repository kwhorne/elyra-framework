<script>
  // A table edited in place (RFC 0078): `onedit` is the test's spy, and a
  // write that succeeds is kept in the rows, as an app's would be. With
  // `oneditrow`, the table writes a row at a time (RFC 0079).
  import Table from "../Table.svelte";

  let { rows: start, onedit = undefined, oneditrow = undefined, keep = true, columns = undefined, table = $bindable(), ...props } = $props();
  let rows = $state(start.map((r) => ({ ...r })));

  async function write(row, key, value) {
    await onedit?.(row, key, value);
    if (keep) rows = rows.map((r) => (r.id === row.id ? { ...r, [key]: value } : r));
  }

  // With `oneditrow` (RFC 0079), a row's changes in one write.
  async function writeRow(row, values) {
    await oneditrow?.(row, values);
    if (keep) rows = rows.map((r) => (r.id === row.id ? { ...r, ...values } : r));
  }
</script>

<Table
  {rows}
  bind:this={table}
  onedit={oneditrow ? undefined : write}
  oneditrow={oneditrow ? writeRow : undefined}
  columns={columns ?? [
    "customer",
    { key: "status", edit: { options: [["open", "Open"], ["paid", "Paid"]] } },
    { key: "amount", align: "end", edit: "number", total: "sum" },
    { key: "due", edit: "date" },
    { key: "sent", edit: "boolean" },
    { key: "note", edit: "text" },
  ]}
  label="Invoices"
  {...props}
/>
<output data-testid="rows">{JSON.stringify(rows)}</output>
