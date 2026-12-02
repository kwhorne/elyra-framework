<!--
  Away (RFC 0105): the user's own period away and who decides their
  approvals meanwhile. `of()` reads `{ away, standing_in_for }`, as
  `away()` answers; `onset({ stand_in, starts_at, ends_at, note })` and
  `onback()` write, and answer the same. `people(search)` gives the picker
  its people. The form's *Until* is the last day away (empty: until
  they're back); a period from today starts now. `banner` is the short
  form for the layout: shown only while the user is away, or decides for
  someone who is, with *I'm back*.
-->
<script>
  import { useAppLocale, useWords } from "./internal/words.js";
  import { today, addDays } from "./internal/dates.js";
  import Button from "./Button.svelte";
  import Combobox from "./Combobox.svelte";
  import DatePicker from "./DatePicker.svelte";

  let {
    of,
    onset = undefined,
    onback = undefined,
    people = undefined,
    banner = false,
    watch = undefined,
    labels = {},
    class: className = "",
    ...rest
  } = $props();

  const words = useWords("away", () => labels);
  const appLocale = useAppLocale();

  let state = $state(null);
  let failed = $state(null);
  let busy = $state(false);
  let open = $state(false);
  let from = $state(null);
  let until = $state(null);
  let standIn = $state(null);
  let standInName = $state("");
  let note = $state("");

  async function read() {
    try {
      state = (await of()) ?? null;
      failed = null;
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

  async function act(write) {
    if (busy) return;
    busy = true;
    failed = null;
    try {
      const answer = await write();
      if (answer && "away" in answer) state = answer;
      else await read();
      open = false;
    } catch (error) {
      failed = error?.message ?? String(error);
    } finally {
      busy = false;
    }
  }

  /** Local midnight of an ISO date, in Unix seconds. */
  const midnight = (iso) => {
    const [y, m, d] = iso.split("-").map(Number);
    return Math.floor(new Date(y, m - 1, d).getTime() / 1000);
  };
  /** The local ISO date of Unix seconds `s`. */
  const isoOf = (s) => {
    const d = new Date(s * 1000);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  };
  const day = (s) => new Date(s * 1000).toLocaleDateString(appLocale(), { dateStyle: "medium" });
  // `until` is when they're back: the day before it is the last away.
  const lastDay = (s) => day(s - 1);
  const names = (list) => {
    const all = list.map((p) => p.name);
    try {
      return new Intl.ListFormat(appLocale(), { type: "conjunction" }).format(all);
    } catch {
      return all.join(", ");
    }
  };

  function edit() {
    const away = state?.away;
    from = away ? isoOf(away.from) : today();
    until = away?.until ? isoOf(away.until - 1) : null;
    standIn = away?.stand_in?.id ?? null;
    standInName = away?.stand_in?.name ?? "";
    note = away?.note ?? "";
    open = true;
  }

  function save() {
    const start = !from || from <= today() ? Math.floor(Date.now() / 1000) : midnight(from);
    const end = until ? midnight(addDays(until, 1)) : null;
    return act(() => onset({ stand_in: String(standIn), starts_at: start, ends_at: end, note: note.trim() }));
  }

  const away = $derived(state?.away ?? null);
  const standing = $derived(state?.standing_in_for ?? []);
  const said = $derived.by(() => {
    if (!away) return null;
    const name = away.stand_in.name;
    if (!away.now) return away.until ? words.youWillBeAwayUntil(day(away.from), lastDay(away.until), name) : words.youWillBeAway(day(away.from), name);
    return away.until ? words.youAreAway(lastDay(away.until), name) : words.youAreAwayUntilBack(name);
  });
</script>

{#if banner}
  {#if away?.now || standing.length}
    <div class="elyra-away banner {className}" role="status" {...rest}>
      {#if away?.now}<p>{said}</p>{/if}
      {#if standing.length}<p>{words.standingInFor(names(standing))}</p>{/if}
      {#if away?.now && onback}<Button size="sm" variant="ghost" disabled={busy} onclick={() => act(() => onback())}>{words.imBack}</Button>{/if}
      {#if failed}<p class="failed" role="alert">{failed}</p>{/if}
    </div>
  {/if}
{:else}
  <section class="elyra-away {className}" aria-label={words.away} {...rest}>
    <p class="state">{said ?? words.notAway}</p>
    {#if away?.note}<p class="note">{away.note}</p>{/if}
    {#if standing.length}<p class="standing">{words.standingInFor(names(standing))}</p>{/if}
    {#if failed}<p class="failed" role="alert">{failed}</p>{/if}

    {#if open}
      <div class="form">
        <label><span>{words.from}</span><DatePicker bind:value={from} clearable={false} aria-label={words.from} /></label>
        <label><span>{words.until}</span><DatePicker bind:value={until} min={from ?? undefined} placeholder={words.untilBack} aria-label={words.until} /></label>
        <label><span>{words.standIn}</span>
          <Combobox bind:value={standIn} bind:label={standInName} options={people} optionValue="id" optionLabel="name" aria-label={words.standIn} />
        </label>
        <textarea bind:value={note} aria-label={words.note} placeholder={words.note} rows="2"></textarea>
        <div class="actions">
          <Button size="sm" variant="ghost" onclick={() => (open = false)}>{words.cancel}</Button>
          <Button size="sm" variant="primary" disabled={!standIn || busy} onclick={save}>{words.save}</Button>
        </div>
      </div>
    {:else}
      <div class="actions">
        {#if onset}<Button size="sm" variant={away ? "ghost" : "primary"} onclick={edit}>{words.setAway}</Button>{/if}
        {#if away && onback}<Button size="sm" variant="ghost" disabled={busy} onclick={() => act(() => onback())}>{words.imBack}</Button>{/if}
      </div>
    {/if}
  </section>
{/if}

<style>
  .elyra-away { display: grid; gap: 6px; }
  .elyra-away p { margin: 0; }
  .elyra-away .state { font-weight: 500; }
  .elyra-away .note, .elyra-away .standing { color: var(--elyra-muted); font-size: 0.9em; overflow-wrap: anywhere; }
  .elyra-away .form { display: grid; gap: 6px; }
  .elyra-away .form label { display: grid; gap: 4px; color: var(--elyra-muted); font-size: 0.9em; }
  .elyra-away textarea { font: inherit; padding: 4px 8px; border: 1px solid var(--elyra-border); border-radius: 6px; background: var(--elyra-bg); color: var(--elyra-text); resize: vertical; }
  .elyra-away .actions { display: flex; flex-wrap: wrap; gap: 6px; }
  .elyra-away .failed { color: var(--elyra-danger); }
  .elyra-away.banner { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; padding: 6px 12px; border-radius: 6px; background: var(--elyra-surface, var(--elyra-bg)); border: 1px solid var(--elyra-border); font-size: 0.9em; }
</style>
