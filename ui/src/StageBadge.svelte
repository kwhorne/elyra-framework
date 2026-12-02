<!--
  A record's stage, small enough for a cell (RFC 0107): *New*, *In
  progress*, *Solved*. `stage` is its key, or `{ key, label, closed }`;
  `stages` (the model's, `GET /elyra/stages/{resource}`) names a key and
  says whether it's closed. The first stage is plain, a closed one done
  (green), the rest under way (accent). Nothing without a stage.
-->
<script>
  import Badge from "./Badge.svelte";

  let { stage = null, stages = [], class: className = "", ...rest } = $props();

  const key = $derived(stage && typeof stage === "object" ? stage.key : stage);
  const known = $derived((stages ?? []).find((s) => s.key === key) ?? null);
  const label = $derived((stage && typeof stage === "object" ? stage.label : null) ?? known?.label ?? humanize(key));
  const closed = $derived((stage && typeof stage === "object" ? stage.closed : null) ?? known?.closed ?? false);
  const first = $derived(stages?.length > 0 && stages[0].key === key);
  const variant = $derived(closed ? "success" : first ? "neutral" : "accent");

  function humanize(k) {
    if (k === null || k === undefined || k === "") return "";
    const text = String(k).replace(/[_-]+/g, " ");
    return text.charAt(0).toUpperCase() + text.slice(1);
  }
</script>

{#if key !== null && key !== undefined && key !== ""}
  <Badge {variant} class="elyra-stage-badge {className}" data-stage={key} {...rest}>{label}</Badge>
{/if}
