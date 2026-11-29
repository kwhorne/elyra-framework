<script>
  // A paged Table whose page and search the test changes, the selection
  // bound here, so it outlives them (RFC 0077).
  import Table from "../Table.svelte";

  let { pageOf, every = undefined, select = true } = $props();
  let query = $state({});
  let selected = $state([]);
  let at = $state(1);
  let table;

  export const go = (n) => (at = n);
  export const search = (term) => (query = { ...query, search: term });
  export const selectedRows = () => table.selectedRows();
  export const selectEvery = () => table.selectEvery();
</script>

<Table
  bind:this={table}
  page={pageOf(at)}
  bind:query
  bind:selected
  {every}
  {select}
  columns={["name", { key: "credit", align: "end", total: "sum" }]}
  label="Customers"
/>
