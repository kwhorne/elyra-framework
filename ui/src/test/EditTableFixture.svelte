<script>
  // A table edited in place (RFC 0078): `onedit` is the test's spy, and a
  // write that succeeds is kept in the rows, as an app's would be. With
  // `oneditrow`, the table writes a row at a time (RFC 0079); with
  // `oncreate`, the rows made are added (RFC 0081).
  import Table from "../Table.svelte";

  let { rows: start, onedit = undefined, oneditrow = undefined, oncreate = undefined, ondelete = undefined, keep = true, columns = undefined, table = $bindable(), ...props } = $props();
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

  // With `oncreate` (RFC 0081), a row made is the app's new row, with an id.
  let next = 100;
  async function create(values) {
    const made = (await oncreate?.(values)) ?? { ...values, id: next++ };
    if (keep) rows = [...rows, made];
    return made;
  }
  async function remove(row) {
    await ondelete?.(row);
    if (keep) rows = rows.filter((r) => r.id !== row.id);
  }
</script>

<Table
  {rows}
  bind:this={table}
  onedit={oneditrow ? undefined : write}
  oneditrow={oneditrow ? writeRow : undefined}
  oncreate={oncreate ? create : undefined}
  ondelete={ondelete ? remove : undefined}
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
