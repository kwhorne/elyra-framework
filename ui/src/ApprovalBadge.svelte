<!--
  A row's approval, small enough for a cell (RFC 0098): *Waiting for
  Grace*, *Approved*, *Declined*; nothing for a row never asked. In steps
  (RFC 0101): *Waiting for Linus (2/2)*.
  `approval` is `{ state, asked_of, asked_of_name }`, as a list's page
  gives each row's in `approvals`, or `<Approval>`'s current one.
-->
<script>
  import { useWords } from "./internal/words.js";
  import Badge from "./Badge.svelte";

  let { approval = null, labels = {}, class: className = "", ...rest } = $props();

  const words = useWords("approval", () => labels);
  const VARIANTS = { waiting: "warning", approved: "success", declined: "danger" };
  const variant = $derived(VARIANTS[approval?.state] ?? null);
  // `<Approval>`'s shape names the person `asked_of.name`; a page's row, `asked_of_name`.
  const name = $derived(approval?.asked_of_name ?? approval?.asked_of?.name ?? null);
</script>

{#if variant}
  <Badge {variant} class="elyra-approval-badge {className}" {...rest}>
    {#if approval.state === "waiting" && name && approval.steps > 1}{words.waitingForStep(name, approval.step, approval.steps)}
    {:else if approval.state === "waiting"}{name ? words.waitingFor(name) : words.waiting}
    {:else if approval.state === "approved"}{words.approved}
    {:else}{words.declined}{/if}
  </Badge>
{/if}
