<!--
  A team on a record (RFC 0102): its initial and name, for a cell, a
  detail view or a chip. `team` is `{ id, name }`; without one, *No team*.
-->
<script>
  import { useWords } from "./internal/words.js";
  import Avatar from "./Avatar.svelte";

  let { team = null, size = "sm", labels = {}, class: className = "", ...rest } = $props();

  const words = useWords("team", () => labels);
</script>

<span class="elyra-team {className}" class:none={!team?.name} {...rest}>
  {#if team?.name}
    <Avatar name={team.name} {size} />
    <span class="name">{team.name}</span>
  {:else}
    <span class="name">{words.noTeam}</span>
  {/if}
</span>

<style>
  .elyra-team { display: inline-flex; align-items: center; gap: 6px; min-width: 0; }
  .elyra-team .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .elyra-team.none { color: var(--elyra-muted); }
</style>
