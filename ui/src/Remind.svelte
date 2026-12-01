<!--
  A reminder on a record (RFC 0095): a button in its header that opens a
  panel with quick times (*Later today*, *Tomorrow morning*, *Next
  Monday*, *In a week*) or a date and time, a note, and the user's open
  reminders on it with *Done* and *Delete*. `of()` reads them, as
  `{p}_reminders(id)` answers; `onremind(at, note)` sets one (unix
  seconds); `ondone(reminder)` and `ondelete(reminder)` change one. The
  times are the user's own clock's.
-->
<script>
  import { useAppLocale, useWords } from "./internal/words.js";
  import { fromLocalInput, inAWeek, laterToday, nextMonday, tomorrowMorning } from "./internal/reminders.js";
  import Button from "./Button.svelte";
  import Icon from "./internal/Icon.svelte";
  import Popover from "./Popover.svelte";

  let {
    of,
    onremind = undefined,
    ondone = undefined,
    ondelete = undefined,
    watch = undefined,
    open = $bindable(false),
    labels = {},
    class: className = "",
    ...rest
  } = $props();

  const words = useWords("reminders", () => labels);
  const appLocale = useAppLocale();

  let list = $state.raw([]);
  let failed = $state(null);
  let at = $state(null);
  let quick = $state(null);
  let picked = $state("");
  let note = $state("");
  let busy = $state(false);

  async function read() {
    try {
      const answer = await of();
      list = Array.isArray(answer) ? answer : (answer?.data ?? []);
    } catch (error) {
      failed = error?.message ?? String(error);
    }
  }
  let source = null;
  let seen;
  $effect(() => {
    const now = watch;
    if (of === source && now === seen) return;
    source = of;
    seen = now;
    void read();
  });

  const QUICK = [
    ["laterToday", laterToday],
    ["tomorrowMorning", tomorrowMorning],
    ["nextMonday", nextMonday],
    ["inAWeek", inAWeek],
  ];
  function choose(name, when) {
    quick = name;
    at = when(new Date());
    picked = "";
  }
  function pick(value) {
    picked = value;
    quick = null;
    at = fromLocalInput(value);
  }

  async function set() {
    if (!onremind || !at || busy) return;
    busy = true;
    failed = null;
    try {
      const made = await onremind(at, note.trim());
      if (made?.id !== undefined) list = [...list, made].sort((a, b) => a.at - b.at);
      else await read();
      at = null;
      quick = null;
      picked = "";
      note = "";
    } catch (error) {
      failed = error?.message ?? String(error);
    } finally {
      busy = false;
    }
  }

  async function change(reminder, write) {
    failed = null;
    try {
      await write(reminder);
      list = list.filter((r) => r.id !== reminder.id);
    } catch (error) {
      failed = error?.message ?? String(error);
    }
  }

  const when = (s) => new Date(s * 1000).toLocaleString(appLocale(), { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
</script>

<span class="elyra-remind {className}" {...rest}>
  <Popover bind:open label={words.remind} variant="ghost">
    {#snippet trigger()}
      <Icon name="clock" />
      {words.remind}
      {#if list.length}<span class="count" aria-label={words.open(list.length)}>{list.length}</span>{/if}
    {/snippet}
    <div class="panel">
      {#if onremind}
        <div class="quick" role="group" aria-label={words.remind}>
          {#each QUICK as [name, fn] (name)}
            <Button size="sm" variant={quick === name ? "default" : "ghost"} aria-pressed={quick === name} onclick={() => choose(name, fn)}>{words[name]}</Button>
          {/each}
        </div>
        <label class="row"><span>{words.pickTime}</span><input type="datetime-local" value={picked} oninput={(e) => pick(e.currentTarget.value)} /></label>
        {#if at}<p class="when">{when(at)}</p>{/if}
        <textarea bind:value={note} aria-label={words.note} placeholder={words.notePlaceholder} rows="2"></textarea>
        <div class="actions"><Button size="sm" disabled={!at || busy} onclick={set}>{words.set}</Button></div>
      {/if}
      {#if failed}<p class="failed" role="alert">{failed}</p>{/if}
      {#if list.length}
        <ul aria-label={words.reminders}>
          {#each list as r (r.id)}
            <li>
              <div>
                <time datetime={new Date(r.at * 1000).toISOString()}>{when(r.at)}</time>
                {#if r.note}<p class="note">{r.note}</p>{/if}
              </div>
              {#if ondone}<Button size="sm" variant="ghost" onclick={() => change(r, ondone)}>{words.done}</Button>{/if}
              {#if ondelete}<Button size="sm" variant="ghost" onclick={() => change(r, ondelete)}>{words.delete}</Button>{/if}
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </Popover>
</span>

<style>
  .elyra-remind { display: inline-flex; }
  .elyra-remind .count { margin-inline-start: 4px; padding: 0 6px; border-radius: 999px; background: var(--elyra-accent); color: var(--elyra-accent-fg, white); font-size: 0.8em; }
  .elyra-remind .panel { display: grid; gap: 8px; min-width: 260px; max-width: 340px; }
  .elyra-remind .quick { display: flex; flex-wrap: wrap; gap: 4px; }
  .elyra-remind .row { display: grid; gap: 4px; color: var(--elyra-muted); font-size: 0.9em; }
  .elyra-remind input, .elyra-remind textarea { font: inherit; padding: 4px 8px; border: 1px solid var(--elyra-border); border-radius: 6px; background: var(--elyra-bg); color: var(--elyra-text); }
  .elyra-remind textarea { resize: vertical; }
  .elyra-remind .when { margin: 0; font-weight: 500; }
  .elyra-remind .actions { display: flex; justify-content: flex-end; }
  .elyra-remind ul { list-style: none; margin: 0; padding: 8px 0 0; border-top: 1px solid var(--elyra-border); display: grid; gap: 6px; }
  .elyra-remind li { display: grid; grid-template-columns: 1fr auto auto; gap: 4px; align-items: center; }
  .elyra-remind time { font-size: 0.9em; }
  .elyra-remind .note { margin: 0; color: var(--elyra-muted); font-size: 0.9em; overflow-wrap: anywhere; }
  .elyra-remind .failed { margin: 0; color: var(--elyra-danger); }
</style>
