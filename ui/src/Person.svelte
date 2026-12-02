<!--
  A person on a record (RFC 0096): their avatar and name, for a cell, a
  detail view or a chip. `person` is `{ id, name }`, as a person field's
  JSON gives it; without one, *Nobody*. Away (RFC 0105): `away` (`{
  until }`, or the person's own, as `/elyra/people` answers it) shows a
  muted *away*, with until when in its title.
-->
<script>
  import { useAppLocale, useWords } from "./internal/words.js";
  import Avatar from "./Avatar.svelte";

  let { person = null, away = undefined, size = "sm", labels = {}, class: className = "", ...rest } = $props();

  const words = useWords("person", () => labels);
  const appLocale = useAppLocale();
  const gone = $derived(away === undefined ? (person?.away ?? null) : away);
  // `until` is when they're back: the day before it is the last away.
  const awayTitle = $derived(
    gone?.until ? words.awayUntil(new Date((gone.until - 1) * 1000).toLocaleDateString(appLocale(), { dateStyle: "medium" })) : words.awayUntilBack,
  );
</script>

<span class="elyra-person {className}" class:nobody={!person?.name} {...rest}>
  {#if person?.name}
    <Avatar name={person.name} {size} />
    <span class="name">{person.name}</span>
    {#if gone}<span class="away" title={awayTitle}>{words.away}</span>{/if}
  {:else}
    <span class="name">{words.nobody}</span>
  {/if}
</span>

<style>
  .elyra-person { display: inline-flex; align-items: center; gap: 6px; min-width: 0; }
  .elyra-person .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .elyra-person.nobody { color: var(--elyra-muted); }
  .elyra-person .away { color: var(--elyra-muted); font-size: 0.85em; }
</style>
