<!--
  A record's stage, and the ways it moves on (RFC 0107): the stage as a
  badge, and a button for where the user may move it: one way, *Mark as
  Solved*; more, *Move to…* and a menu. `of()` reads it, as
  `{p}_stage(id)` does (`{ stage, label, closed, next }`), or `current`
  is given; `onmove(to)` moves it, as `{p}_move(id, to)` does, and answers
  the stage after; `ondone(current)` hears it. The server's refusal is said
  beside it.
-->
<script>
  import { useWords } from "./internal/words.js";
  import Button from "./Button.svelte";
  import Dropdown from "./Dropdown.svelte";
  import MenuItem from "./MenuItem.svelte";
  import StageBadge from "./StageBadge.svelte";

  let {
    of = undefined,
    current = $bindable(null),
    onmove,
    ondone = undefined,
    stages = [],
    size = "sm",
    labels = {},
    class: className = "",
    ...rest
  } = $props();

  const words = useWords("stage", () => labels);
  let busy = $state(false);
  let failed = $state(null);

  $effect(() => {
    if (!of) return;
    let gone = false;
    Promise.resolve(of())
      .then((answer) => {
        if (!gone) current = answer;
      })
      .catch((error) => {
        if (!gone) failed = error?.message ?? String(error);
      });
    return () => (gone = true);
  });

  const next = $derived(current?.next ?? []);

  async function move(to) {
    if (busy) return;
    busy = true;
    failed = null;
    try {
      const answer = await onmove(to);
      if (answer && typeof answer === "object" && "stage" in answer) current = answer;
      ondone?.(answer);
    } catch (error) {
      failed = error?.message ?? String(error);
    } finally {
      busy = false;
    }
  }
</script>

{#if current}
  <span class="elyra-stage {className}" {...rest}>
    <StageBadge stage={{ key: current.stage, label: current.label, closed: current.closed }} {stages} />
    {#if next.length === 1}
      <Button {size} variant="primary" disabled={busy} onclick={() => move(next[0].key)}>{busy ? words.moving : words.markAs(next[0].label)}</Button>
    {:else if next.length > 1}
      <Dropdown {size} label={busy ? words.moving : words.moveTo} disabled={busy}>
        {#each next as to (to.key)}
          <MenuItem onclick={() => move(to.key)}>{to.label}</MenuItem>
        {/each}
      </Dropdown>
    {/if}
    {#if failed}<span class="failed" role="alert">{failed}</span>{/if}
  </span>
{:else if failed}
  <span class="elyra-stage {className}"><span class="failed" role="alert">{failed}</span></span>
{/if}

<style>
  .elyra-stage { display: inline-flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .elyra-stage .failed { color: var(--elyra-danger); font-size: 0.9em; }
</style>
