<!--
  The user's open work across the app (RFC 0099), for a *For me* page:
  *Waiting for my approval*, *Assigned to me*, *Reminders due*. `of()`
  reads `{ waiting, assigned, reminders, counts }`, as `inbox_index()`
  answers; each item links to its record (`url`, in the app) with its kind
  and since when. A reminder has *Done* and *Snooze*: `ondone(item)`,
  `onsnooze(item, at)`; an item waiting for approval has *Approve* and
  *Decline…* (RFC 0100): `onapprove(item)`, `ondecline(item, reason)`.
  An item given to a team of the user's (RFC 0102, *For my teams*) has
  *Take it*: `ontake(item)`. An item asked of someone away the user
  stands in for (RFC 0105) says *for Linus*. *Escalated to me* (RFC 0109),
  shown when anything is, lists what waited too long and who has it; one
  stuck in a stage (RFC 0111) says which and for how long. An item with a due date
  (RFC 0106) has its badge, by the server's `now`. After any of them it reads again and calls
  `onchange()` (the navigation's count's `refresh`). `models` names a model's record
  ("invoice"); `watch` reads again when it changes.
-->
<script>
  import { href } from "@elyra/runtime";
  import { useAppLocale, useWords } from "./internal/words.js";
  import { anHour, nextMonday, tomorrowMorning } from "./internal/reminders.js";
  import Button from "./Button.svelte";
  import DueBadge from "./DueBadge.svelte";
  import { since as elapsed, span } from "./internal/durations.js";
  import Dropdown from "./Dropdown.svelte";
  import MenuItem from "./MenuItem.svelte";
  import Spinner from "./Spinner.svelte";

  let {
    of,
    ondone = undefined,
    onsnooze = undefined,
    onapprove = undefined,
    ondecline = undefined,
    ontake = undefined,
    onchange = undefined,
    models = {},
    watch = undefined,
    labels = {},
    class: className = "",
    ...rest
  } = $props();

  const words = useWords("inbox", () => labels);
  const approvalWords = useWords("approval", () => labels);
  const stageWords = useWords("stage", () => labels);
  const appLocale = useAppLocale();

  let inbox = $state.raw(null);
  let loading = $state(false);
  let failed = $state(null);
  /** The item being declined, by its key, and why. */
  let declining = $state(null);
  let reason = $state("");

  async function read() {
    loading = true;
    try {
      inbox = (await of()) ?? null;
      failed = null;
    } catch (error) {
      failed = error?.message ?? String(error);
    } finally {
      loading = false;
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

  const SECTIONS = [
    ["waiting", "nothingWaiting"],
    ["escalated", "nothingEscalated"],
    ["assigned", "nothingAssigned"],
    ["team", "nothingForTeams"],
    ["reminders", "nothingDue"],
  ];
  const SNOOZE = [
    ["anHour", anHour],
    ["tomorrowMorning", tomorrowMorning],
    ["nextMonday", nextMonday],
  ];
  const itemsOf = (name) => inbox?.[name] ?? [];
  const countOf = (name) => inbox?.counts?.[name] ?? itemsOf(name).length;
  const empty = $derived(inbox !== null && SECTIONS.every(([name]) => countOf(name) === 0));
  // A section the server answers: an app without teams has no `team`.
  // Escalated work (RFC 0109) is the exception: its section only when there is some.
  const shown = $derived(
    SECTIONS.filter(([name]) => (name === "team" ? inbox?.team !== undefined : name === "escalated" ? countOf(name) > 0 : true)),
  );

  async function act(write) {
    failed = null;
    try {
      await write();
      declining = null;
      reason = "";
      await read();
      onchange?.();
    } catch (error) {
      failed = error?.message ?? String(error);
    }
  }

  const kindOf = (item) => {
    const kind = models[item.model]?.one ?? item.kind ?? item.model;
    return kind.charAt(0).toUpperCase() + kind.slice(1);
  };
  const keyOf = (name, item) => (item.reminder ? `r${item.reminder.id}` : `${name}:${item.model}:${item.record}${item.why ? `:${item.why}` : ""}`);
  /** Who has an escalated item: *Grace has it*, *team Support has it*, *waiting for Omar*. */
  const holding = (item) =>
    item.why === "approval"
      ? words.waitingFor(item.holder?.name ?? "")
      : !item.holder
        ? words.nobodyHasIt
        : item.holder.team
          ? words.teamHasIt(item.holder.name)
          : words.hasIt(item.holder.name);
  const when = (s) => new Date(s * 1000).toLocaleString(appLocale(), { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
</script>

<section class="elyra-inbox {className}" aria-label={words.inbox} {...rest}>
  {#if failed}<p class="failed" role="alert">{failed}</p>{/if}
  {#if loading && inbox === null}
    <Spinner size="sm" label={words.loading} />
  {:else if empty}
    <p class="none">{words.allClear}</p>
  {:else if inbox}
    {#each shown as [name, none] (name)}
      {@const items = itemsOf(name)}
      <section class="part" aria-labelledby="elyra-inbox-{name}">
        <h3 id="elyra-inbox-{name}">{words[name]} <span class="count">{countOf(name)}</span></h3>
        {#if items.length === 0}
          <p class="none">{words[none]}</p>
        {:else}
          <ul>
            {#each items as item (keyOf(name, item))}
              <li>
                <div class="what">
                  <p class="title">
                    <span class="kind">{kindOf(item)}</span>
                    <a href={href(item.url)}>{item.title}</a>
                    {#if item.team}<span class="kind">· {item.team.name}</span>{/if}
                    {#if item.for}<span class="kind">· {words.forPerson(item.for.name)}</span>{/if}
                    {#if item.why}<span class="kind">· {holding(item)}</span>{/if}
                    {#if item.why === "stale" && item.stage}<span class="kind">· {words.stuckIn(item.stage.label, span(elapsed(item.late, inbox?.now), stageWords))}</span>{/if}
                    {#if item.due}<DueBadge due={item.due} now={inbox?.now} />{/if}
                    {#if item.since}<time datetime={new Date(item.since * 1000).toISOString()}>{when(item.since)}</time>{/if}
                  </p>
                  {#if item.reminder?.note}<p class="note">{item.reminder.note}</p>{/if}
                </div>
                {#if name === "waiting" && declining === keyOf(name, item)}
                  <span class="decline">
                    <input bind:value={reason} aria-label={approvalWords.reason} placeholder={approvalWords.reason} />
                    <Button size="sm" variant="ghost" onclick={() => ((declining = null), (reason = ""))}>{approvalWords.cancel}</Button>
                    <Button size="sm" variant="danger" disabled={!reason.trim()} onclick={() => act(() => ondecline(item, reason.trim()))}>{approvalWords.declineAction}</Button>
                  </span>
                {:else if name === "waiting"}
                  {#if onapprove}<Button size="sm" variant="primary" onclick={() => act(() => onapprove(item))}>{approvalWords.approve}</Button>{/if}
                  {#if ondecline}<Button size="sm" variant="ghost" onclick={() => ((declining = keyOf(name, item)), (reason = ""))}>{approvalWords.decline}</Button>{/if}
                {/if}
                {#if name === "team" && ontake}<Button size="sm" variant="primary" onclick={() => act(() => ontake(item))}>{words.takeIt}</Button>{/if}
                {#if item.reminder && ondone}<Button size="sm" variant="ghost" onclick={() => act(() => ondone(item))}>{words.done}</Button>{/if}
                {#if item.reminder && onsnooze}
                  <Dropdown label={words.snooze} size="sm" variant="ghost">
                    {#each SNOOZE as [label, fn] (label)}
                      <MenuItem onclick={() => act(() => onsnooze(item, fn(new Date())))}>{words[label]}</MenuItem>
                    {/each}
                  </Dropdown>
                {/if}
              </li>
            {/each}
          </ul>
          {#if countOf(name) > items.length}<p class="more">{words.more(countOf(name) - items.length)}</p>{/if}
        {/if}
      </section>
    {/each}
  {/if}
</section>

<style>
  .elyra-inbox { display: grid; gap: 16px; }
  .elyra-inbox .part { display: grid; gap: 8px; }
  .elyra-inbox h3 { margin: 0; font-size: 0.95em; font-weight: 600; display: flex; gap: 8px; align-items: baseline; }
  .elyra-inbox h3 .count { color: var(--elyra-muted); font-weight: 400; }
  .elyra-inbox ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  .elyra-inbox li { display: grid; grid-template-columns: 1fr auto auto; gap: 4px; align-items: center; }
  .elyra-inbox .title { margin: 0; display: flex; flex-wrap: wrap; gap: 6px; align-items: baseline; }
  .elyra-inbox .kind, .elyra-inbox time, .elyra-inbox .none, .elyra-inbox .more { color: var(--elyra-muted); font-size: 0.9em; margin: 0; }
  .elyra-inbox .note { margin: 2px 0 0; overflow-wrap: anywhere; }
  .elyra-inbox .failed { color: var(--elyra-danger); }
  .elyra-inbox .decline { display: inline-flex; gap: 4px; align-items: center; grid-column: 2 / -1; }
  .elyra-inbox .decline input {
    font: inherit; padding: 4px 8px; border-radius: 6px; min-width: 160px;
    border: 1px solid var(--elyra-border); background: var(--elyra-surface); color: var(--elyra-text);
  }
</style>
