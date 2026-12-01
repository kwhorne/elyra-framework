<script>
  import { ApprovalBadge, ApproveMany, Table } from "@elyra/ui";

  const grace = { asked_of: "9", asked_of_name: "Grace Hopper" };
  let approvals = $state({
    2041: { state: "waiting", ...grace },
    2042: { state: "waiting", ...grace },
    2043: { state: "approved", ...grace },
    2044: { state: "waiting", ...grace },
  });
  const rows = [
    { id: 2041, number: "2041", customer: "Ada Lovelace" },
    { id: 2042, number: "2042", customer: "Kristen Nygaard" },
    { id: 2043, number: "2043", customer: "Ole-Johan Dahl" },
    { id: 2044, number: "2044", customer: "Margaret Hamilton" },
  ];
  let selected = $state([]);

  // In an app, the commands: `api.invoices_approve_many(ids)`, `api.invoices_decline_many(ids, reason)`.
  const decide = (ids, state) => {
    const decided = ids.filter((id) => approvals[id]?.state === "waiting");
    for (const id of decided) approvals[id] = { ...approvals[id], state };
    const skipped = ids.filter((id) => !decided.includes(id)).map((id) => ({ id, why: "not-waiting" }));
    return { decided, skipped };
  };
  const onapprove = async (ids) => decide(ids, "approved");
  const ondecline = async (ids) => decide(ids, "declined");
</script>

<Table {rows} bind:selected select label="Invoices" columns={["number", "customer", { key: "approval", label: "Approval" }]}>
  {#snippet cell(row, col)}
    {#if col.key === "approval"}<ApprovalBadge approval={approvals[row.id] ?? null} />{:else}{row[col.key]}{/if}
  {/snippet}
  {#snippet bulk(ids, clear)}
    <ApproveMany {ids} {onapprove} {ondecline} {clear} />
  {/snippet}
</Table>
