<script>
  import { ApprovalBadge } from "@elyra/ui";

  // Each row's approval, as a list's page gives them in `approvals`.
  const approvals = {
    2041: { state: "waiting", asked_of: "9", asked_of_name: "Grace Hopper" },
    2042: { state: "approved", asked_of: "9", asked_of_name: "Grace Hopper" },
    2043: { state: "declined", asked_of: "7", asked_of_name: "Ada" },
  };
</script>

{#each [2041, 2042, 2043, 2044] as id (id)}
  <p>Invoice {id}: <ApprovalBadge approval={approvals[id] ?? null} /></p>
{/each}
