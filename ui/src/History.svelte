<!--
  A record's history (RFC 0089): who changed what, and when, newest first.
  `of(before)` fetches the lines before the line `before` (null for the
  newest), as `{p}_history(id, before)` answers them; `fields` names a key
  ("status" → "Status"), and `refs` gives a related field its `ref`
  (RFC 0082), so its keys read as names. *Show more* fetches the next page.
  `watch` (the record, say) reads the newest again whenever it changes.
-->
<script>
  import { useAppLocale, useWords } from "./internal/words.js";
  import { findNames, refOf } from "./internal/refs.js";
  import Button from "./Button.svelte";
  import Spinner from "./Spinner.svelte";

  let { of, fields = {}, refs = {}, pageSize = 25, watch, labels = {}, class: className = "", ...rest } = $props();

  const words = useWords("history", () => labels);
  const appLocale = useAppLocale();

  let lines = $state.raw([]);
  let loading = $state(false);
  let more = $state(false);
  let failed = $state(null);
  /** Names of related records' keys, by field and key. */
  let names = $state.raw(new Map());

  async function fetchPage(before) {
    loading = true;
    failed = null;
    try {
      const answer = await of(before);
      const page = Array.isArray(answer) ? answer : (answer?.data ?? []);
      lines = before === null ? page : [...lines, ...page];
      more = page.length >= pageSize;
      void name(page);
    } catch (error) {
      failed = error?.message ?? String(error);
    } finally {
      loading = false;
    }
  }

  // The newest, again whenever the source is another one.
  let source = null;
  $effect(() => {
    if (of === source) return;
    source = of;
    lines = [];
    void fetchPage(null);
  });

  // The record written (`watch` changed): the newest page again, in place.
  let watched = false;
  $effect(() => {
    void watch;
    if (!watched) {
      watched = true;
      return;
    }
    void fetchPage(null);
  });

  /** The related keys in these lines, named once each. */
  async function name(page) {
    for (const [field, raw] of Object.entries(refs)) {
      const ref = refOf({ ref: raw });
      if (!ref) continue;
      const ids = new Set();
      for (const line of page) {
        for (const value of line.changes?.[field] ?? []) {
          if (value !== null && value !== undefined && !names.has(`${field}\u0000${value}`)) ids.add(value);
        }
      }
      if (ids.size === 0) continue;
      const found = await findNames(ref, [...ids]);
      const next = new Map(names);
      for (const [id, label] of found) if (label) next.set(`${field}\u0000${id}`, label);
      names = next;
    }
  }

  const label = (field) => fields[field] ?? field.replace(/_/g, " ").replace(/^./, (c) => c.toUpperCase());
  /** A value as the line says it: a name, yes or no, "(empty)", cut when long. */
  function text(field, value) {
    if (value === null || value === undefined || value === "") return words.empty;
    const named = names.get(`${field}\u0000${value}`);
    if (named) return named;
    if (typeof value === "boolean") return value ? words.yes : words.no;
    const s = typeof value === "object" ? JSON.stringify(value) : String(value);
    return s.length > 80 ? `${s.slice(0, 79)}…` : s;
  }
  const whole = (value) => (value === null || value === undefined ? "" : typeof value === "object" ? JSON.stringify(value) : String(value));

  /** When, as the user reads it: "2 hours ago", or the date past a week. */
  function when(at) {
    const seconds = Math.round(Date.now() / 1000 - at);
    const rtf = new Intl.RelativeTimeFormat(appLocale(), { numeric: "auto" });
    if (seconds < 60) return rtf.format(-seconds, "second");
    if (seconds < 3600) return rtf.format(-Math.round(seconds / 60), "minute");
    if (seconds < 86400) return rtf.format(-Math.round(seconds / 3600), "hour");
    if (seconds < 7 * 86400) return rtf.format(-Math.round(seconds / 86400), "day");
    return new Date(at * 1000).toLocaleDateString(appLocale(), { dateStyle: "medium" });
  }
  const exact = (at) => new Date(at * 1000).toLocaleString(appLocale());
  const who = (line) => line.user?.name ?? words.theApp;
</script>

<section class="elyra-history {className}" aria-label={words.history} {...rest}>
  {#if failed}
    <p class="failed" role="alert">{failed}</p>
  {:else if !loading && lines.length === 0}
    <p class="none">{words.noHistory}</p>
  {/if}
  <ol>
    {#each lines as line (line.id)}
      {@const changes = Object.entries(line.changes ?? {})}
      <li>
        <p class="what">
          {#if line.action === "created"}{words.created(who(line))}
          {:else if line.action === "deleted"}{words.deleted(who(line))}
          {:else if line.action === "restored"}{words.restored(who(line))}
          {:else}{words.updated(who(line))}{/if}
          {#if line.batch && line.batch_size > 1}<span class="batch">{words.batch(line.batch_size - 1)}</span>{/if}
          <time datetime={new Date(line.at * 1000).toISOString()} title={exact(line.at)}>{when(line.at)}</time>
        </p>
        {#if line.action !== "created" && changes.length}
          <ul>
            {#each changes as [field, [before, after]] (field)}
              <li title={`${whole(before)} → ${whole(after)}`}>
                {#if before === null || before === undefined || before === ""}{words.set(label(field), text(field, after))}
                {:else if after === null || after === undefined || after === ""}{words.emptied(label(field))}
                {:else}{words.changedFrom(label(field), text(field, before), text(field, after))}{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </li>
    {/each}
  </ol>
  {#if loading}
    <Spinner size="sm" label={words.loading} />
  {:else if more}
    <Button size="sm" variant="ghost" onclick={() => fetchPage(lines.at(-1)?.id ?? null)}>{words.showMore}</Button>
  {/if}
</section>

<style>
  .elyra-history ol { list-style: none; margin: 0; padding: 0; display: grid; gap: 10px; }
  .elyra-history .what { margin: 0; display: flex; flex-wrap: wrap; gap: 6px; align-items: baseline; }
  .elyra-history time, .elyra-history .batch, .elyra-history .none { color: var(--elyra-muted); font-size: 0.9em; }
  .elyra-history ul { margin: 4px 0 0; padding-inline-start: 18px; color: var(--elyra-text); }
  .elyra-history .failed { color: var(--elyra-danger); }
</style>
