<!--
  The user's reminders (RFC 0095), for a *Reminders* page: *Overdue*,
  *Today*, *Upcoming*, and with *Done* the done ones too. `of(done)`
  reads them, as `reminders_index(done)` answers; each links to its record
  (`href(model, record)`) and has *Done*, *Snooze* (an hour, tomorrow
  morning, next Monday) and *Delete*: `ondone(reminder)`,
  `onsnooze(reminder, at)`, `ondelete(reminder)`. `models` names a model's
  record ("invoice"); `watch` reads again when it changes.
-->
<script>
  import { useAppLocale, useWords } from "./internal/words.js";
  import { anHour, groupOf, nextMonday, tomorrowMorning } from "./internal/reminders.js";
  import Button from "./Button.svelte";
  import Dropdown from "./Dropdown.svelte";
  import MenuItem from "./MenuItem.svelte";
  import Spinner from "./Spinner.svelte";

  let {
    of,
    ondone = undefined,
    onsnooze = undefined,
    ondelete = undefined,
    href = undefined,
    models = {},
    watch = undefined,
    labels = {},
    class: className = "",
    ...rest
  } = $props();

  const words = useWords("reminders", () => labels);
  const appLocale = useAppLocale();

  let list = $state.raw([]);
  let loading = $state(false);
  let failed = $state(null);
  let showDone = $state(false);

  async function read() {
    loading = true;
    try {
      const answer = await of(showDone);
      list = Array.isArray(answer) ? answer : (answer?.data ?? []);
      failed = null;
    } catch (error) {
      failed = error?.message ?? String(error);
    } finally {
      loading = false;
    }
  }
  let source = null;
  let seen;
  let asked = null;
  $effect(() => {
    const now = watch;
    const done = showDone;
    if (of === source && now === seen && done === asked) return;
    source = of;
    seen = now;
    asked = done;
    void read();
  });

  const GROUPS = ["overdue", "today", "upcoming", "done"];
  const groups = $derived.by(() => {
    const now = new Date();
    const out = Object.fromEntries(GROUPS.map((g) => [g, []]));
    for (const r of list) out[groupOf(r, now)].push(r);
    return GROUPS.filter((g) => out[g].length).map((g) => ({ name: g, list: out[g] }));
  });

  async function change(reminder, write, keep = false) {
    failed = null;
    try {
      const changed = await write();
      if (keep && changed?.id !== undefined) list = list.map((r) => (r.id === changed.id ? changed : r)).sort((a, b) => a.at - b.at);
      else await read();
    } catch (error) {
      failed = error?.message ?? String(error);
    }
  }
  const SNOOZE = [
    ["anHour", anHour],
    ["tomorrowMorning", tomorrowMorning],
    ["nextMonday", nextMonday],
  ];

  const nameOf = (r) => models[r.model]?.one ?? r.model;
  const titleOf = (r) => r.title ?? `#${r.record}`;
  const when = (s) => new Date(s * 1000).toLocaleString(appLocale(), { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  const heading = (g) => (g === "done" ? words.finished : words[g]);
</script>

<section class="elyra-reminders {className}" aria-label={words.reminders} {...rest}>
  <div class="bar">
    <Button size="sm" variant={showDone ? "default" : "ghost"} aria-pressed={showDone} onclick={() => (showDone = !showDone)}>{words.showDone}</Button>
  </div>
  {#if failed}<p class="failed" role="alert">{failed}</p>{/if}
  {#if loading && list.length === 0}
    <Spinner size="sm" label={words.loading} />
  {:else if list.length === 0}
    <p class="none">{words.noReminders}</p>
  {/if}
  {#each groups as group (group.name)}
    <h3 class:overdue={group.name === "overdue"}>{heading(group.name)}</h3>
    <ul>
      {#each group.list as r (r.id)}
        {@const link = href?.(r.model, r.record)}
        <li>
          <div class="what">
            <p class="title">
              <span class="model">{nameOf(r)}</span>
              {#if link}<a href={link}>{titleOf(r)}</a>{:else}<span>{titleOf(r)}</span>{/if}
              <time datetime={new Date(r.at * 1000).toISOString()}>{when(r.at)}</time>
            </p>
            {#if r.note}<p class="note">{r.note}</p>{/if}
          </div>
          {#if !r.done_at && ondone}<Button size="sm" variant="ghost" onclick={() => change(r, () => ondone(r))}>{words.done}</Button>{/if}
          {#if onsnooze}
            <Dropdown label={words.snooze} size="sm" variant="ghost">
              {#each SNOOZE as [name, fn] (name)}
                <MenuItem onclick={() => change(r, () => onsnooze(r, fn(new Date())), true)}>{words[name]}</MenuItem>
              {/each}
            </Dropdown>
          {/if}
          {#if ondelete}<Button size="sm" variant="ghost" onclick={() => change(r, () => ondelete(r))}>{words.delete}</Button>{/if}
        </li>
      {/each}
    </ul>
  {/each}
</section>

<style>
  .elyra-reminders { display: grid; gap: 8px; }
  .elyra-reminders .bar { display: flex; justify-content: flex-end; }
  .elyra-reminders h3 { margin: 8px 0 0; font-size: 0.95em; color: var(--elyra-muted); font-weight: 600; }
  .elyra-reminders h3.overdue { color: var(--elyra-danger); }
  .elyra-reminders ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  .elyra-reminders li { display: grid; grid-template-columns: 1fr auto auto auto; gap: 4px; align-items: center; }
  .elyra-reminders .title { margin: 0; display: flex; flex-wrap: wrap; gap: 6px; align-items: baseline; }
  .elyra-reminders .model, .elyra-reminders time, .elyra-reminders .none { color: var(--elyra-muted); font-size: 0.9em; }
  .elyra-reminders .note { margin: 2px 0 0; overflow-wrap: anywhere; }
  .elyra-reminders .failed { color: var(--elyra-danger); }
</style>
