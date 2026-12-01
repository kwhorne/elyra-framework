<!--
  *Take it* (RFC 0102): a record given to a team, taken by one of it. Shown
  when `can` (the record has a team the user is in, and nobody yet);
  `ontake()` writes, as `{p}_take(id)` does, and `ondone(answer)` hears
  it. Someone who took it meanwhile is said, from the server's 409.
-->
<script>
  import { useWords } from "./internal/words.js";
  import Button from "./Button.svelte";

  let { can = true, ontake, ondone = undefined, size = "sm", labels = {}, class: className = "", ...rest } = $props();

  const words = useWords("team", () => labels);
  let busy = $state(false);
  let failed = $state(null);

  async function take() {
    if (busy) return;
    busy = true;
    failed = null;
    try {
      const answer = await ontake();
      ondone?.(answer);
    } catch (error) {
      failed = error?.message ?? String(error);
    } finally {
      busy = false;
    }
  }
</script>

{#if can}
  <span class="elyra-take-it {className}" {...rest}>
    <Button {size} variant="primary" disabled={busy} onclick={take}>{busy ? words.taking : words.takeIt}</Button>
    {#if failed}<span class="failed" role="alert">{failed}</span>{/if}
  </span>
{/if}

<style>
  .elyra-take-it { display: inline-flex; gap: 8px; align-items: center; }
  .elyra-take-it .failed { color: var(--elyra-danger); font-size: 0.9em; }
</style>
