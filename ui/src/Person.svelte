<!--
  A person on a record (RFC 0096): their avatar and name, for a cell, a
  detail view or a chip. `person` is `{ id, name }`, as a person field's
  JSON gives it; without one, *Nobody*.
-->
<script>
  import { useWords } from "./internal/words.js";
  import Avatar from "./Avatar.svelte";

  let { person = null, size = "sm", labels = {}, class: className = "", ...rest } = $props();

  const words = useWords("person", () => labels);
</script>

<span class="elyra-person {className}" class:nobody={!person?.name} {...rest}>
  {#if person?.name}
    <Avatar name={person.name} {size} />
    <span class="name">{person.name}</span>
  {:else}
    <span class="name">{words.nobody}</span>
  {/if}
</span>

<style>
  .elyra-person { display: inline-flex; align-items: center; gap: 6px; min-width: 0; }
  .elyra-person .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .elyra-person.nobody { color: var(--elyra-muted); }
</style>
