<!--
  Watching a record (RFC 0094): a toggle, *Watch* / *Watching*, and how
  many watch it. `of()` reads `{ watching, count }`, as `{p}_watching(id)`
  answers; `onwatch(on)` watches or stops, as `{p}_watch(id, on)` does,
  and answers the same. `watch` reads again when it changes. A watcher is
  told, in the app's notifications, when someone else changes the record
  or comments on it.
-->
<script>
  import { useWords } from "./internal/words.js";
  import Button from "./Button.svelte";
  import Icon from "./internal/Icon.svelte";

  let { of, onwatch = undefined, watch = undefined, size = "sm", labels = {}, class: className = "", ...rest } = $props();

  const words = useWords("watch", () => labels);

  let state = $state(null);
  let busy = $state(false);
  let failed = $state(null);

  async function read() {
    try {
      state = (await of()) ?? null;
      failed = null;
    } catch (error) {
      failed = error?.message ?? String(error);
    }
  }
  // Read again when the source, or `watch`, is another one.
  let source = null;
  let seen;
  $effect(() => {
    const now = watch;
    if (of === source && now === seen) return;
    source = of;
    seen = now;
    void read();
  });

  async function toggle() {
    if (!onwatch || !state || busy) return;
    const on = !state.watching;
    const was = state;
    // Shown at once; the answer says how many.
    state = { watching: on, count: Math.max(0, (was.count ?? 0) + (on ? 1 : -1)) };
    busy = true;
    try {
      const answer = await onwatch(on);
      if (answer && typeof answer.watching === "boolean") state = answer;
      failed = null;
    } catch (error) {
      state = was;
      failed = error?.message ?? String(error);
    } finally {
      busy = false;
    }
  }
</script>

<span class="elyra-watch {className}" {...rest}>
  <Button
    {size}
    variant={state?.watching ? "default" : "ghost"}
    aria-pressed={state ? state.watching : undefined}
    disabled={!state || !onwatch}
    title={failed ?? (state?.watching ? words.stopHint : words.watchHint)}
    onclick={toggle}
  >
    <Icon name="eye" />
    {state?.watching ? words.watching : words.watch}
  </Button>
  {#if state?.count}<span class="count">{words.watchers(state.count)}</span>{/if}
</span>

<style>
  .elyra-watch { display: inline-flex; align-items: center; gap: 6px; }
  .elyra-watch .count { color: var(--elyra-muted); font-size: 0.9em; white-space: nowrap; }
</style>
