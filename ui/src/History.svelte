<!--
  A record's history (RFC 0089): who changed what, and when, newest first.
  `of(before)` fetches the lines before the line `before` (null for the
  newest), as `{p}_history(id, before)` answers them; `fields` names a key
  ("status" → "Status"), and `refs` gives a related field its `ref`
  (RFC 0082), so its keys read as names. *Show more* fetches the next page.
  `watch` (the record, say) reads the newest again whenever it changes.
  `onputback(line, fields)` puts a change back (RFC 0091), `onputbackbatch(line)`
  a batch's rows; without them the history is read-only. `comments` (the
  record's, RFC 0092) are put in the timeline among the changes, by time.
-->
<script>
  import { confirm } from "@elyra/runtime";
  import { useAppLocale, useWords } from "./internal/words.js";
  import { segments } from "./internal/comments.js";
  import { findNames, refOf } from "./internal/refs.js";
  import Button from "./Button.svelte";
  import Spinner from "./Spinner.svelte";

  let {
    of,
    fields = {},
    refs = {},
    pageSize = 25,
    watch,
    comments = [],
    onputback = undefined,
    onputbackbatch = undefined,
    labels = {},
    class: className = "",
    ...rest
  } = $props();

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
  function text(field, value, line = undefined) {
    if (value === null || value === undefined || value === "") return words.empty;
    // A person field's, named with the line (RFC 0096).
    const person = line?.names?.[String(value)];
    if (person) return person;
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

  /** An escalation's line (RFC 0109): *Escalated to Lena: overdue*; stuck (RFC 0111), *in Waiting too long*. */
  function escalated(line) {
    const [, why] = line.changes?.why ?? [];
    const [, to] = line.changes?.to ?? [];
    const names = (Array.isArray(to) ? to : []).map((id) => line.names?.[id] ?? `#${id}`).join(", ");
    if (why === "stale") return words.escalatedStuck(names, line.changes?.stage?.[1] ?? "");
    return why === "approval" ? words.escalatedWaiting(names) : words.escalatedLate(names);
  }

  /**
   * The lines and the comments, newest first. While there are older lines
   * to fetch, a comment older than the oldest one shown waits for them.
   */
  const timeline = $derived.by(() => {
    const oldest = more ? (lines.at(-1)?.at ?? Infinity) : -Infinity;
    const notes = (comments ?? []).filter((c) => c.at >= oldest).map((c) => ({ key: `c${c.id}`, at: c.at, comment: c }));
    const changes = lines.map((l) => ({ key: `l${l.id}`, at: l.at, line: l }));
    return [...changes, ...notes].sort((a, b) => b.at - a.at || (a.comment ? -1 : 1));
  });

  /** What the last putting back said: what was skipped, or how a batch went. */
  let said = $state(null);
  let putting = $state(false);
  const empty = (v) => v === null || v === undefined || v === "";

  /** Put `line`'s `changes` (`[field, [before, after]]`) back, asked first. */
  async function putBack(line, changes) {
    const ask =
      changes.length === 1
        ? words.putBackAsk(label(changes[0][0]), text(changes[0][0], changes[0][1][0], line))
        : words.putBackAllAsk(changes.length);
    if (!(await confirm(ask, { confirmLabel: words.putBack, cancelLabel: words.cancel }))) return;
    putting = true;
    said = null;
    try {
      const done = await onputback(line, changes.map(([field]) => field));
      const skipped = Object.entries(done?.skipped ?? {});
      said = skipped.length
        ? { notes: skipped.map(([field, s]) => words.skippedSince(label(field), s.by?.name ?? words.theApp, when(s.at))) }
        : { notes: [words.putBackDone] };
      await fetchPage(null);
    } catch (error) {
      said = { failed: error?.message ?? String(error) };
    } finally {
      putting = false;
    }
  }

  /** Put a batch's rows back, each to its own value, asked first. */
  async function putBackBatch(line) {
    if (!(await confirm(words.putBackBatchAsk(line.batch_size), { confirmLabel: words.putBack, cancelLabel: words.cancel }))) return;
    putting = true;
    said = null;
    try {
      const done = await onputbackbatch(line);
      const failed = Object.entries(done?.failed ?? {});
      said = { notes: [words.putBackRows(done?.put_back ?? 0)], failed: failed.length ? words.notPutBack(failed.length) : null, rows: failed };
      await fetchPage(null);
    } catch (error) {
      said = { failed: error?.message ?? String(error) };
    } finally {
      putting = false;
    }
  }
</script>

<section class="elyra-history {className}" aria-label={words.history} {...rest}>
  {#if said}
    <div class="said" role="status">
      {#each said.notes ?? [] as note, i (i)}<p>{note}</p>{/each}
      {#if said.failed}<p class="failed">{said.failed}</p>{/if}
      {#if said.rows?.length}
        <ul>{#each said.rows as [id, why] (id)}<li>#{id}: {why}</li>{/each}</ul>
      {/if}
    </div>
  {/if}
  {#if failed}
    <p class="failed" role="alert">{failed}</p>
  {:else if !loading && lines.length === 0}
    <p class="none">{words.noHistory}</p>
  {/if}
  <ol>
    {#each timeline as item (item.key)}
      {#if item.comment}
        <li class="comment">
          <p class="what">
            {words.commented(item.comment.author?.name ?? words.theApp)}
            <time datetime={new Date(item.comment.at * 1000).toISOString()} title={exact(item.comment.at)}>{when(item.comment.at)}</time>
          </p>
          <blockquote>
            {#each segments(item.comment.body) as part, i (i)}{#if part.kind === "mention"}<span class="mention">@{part.name}</span>{:else}{part.text}{/if}{/each}
          </blockquote>
        </li>
      {:else}
      {@const line = item.line}
      {@const changes = Object.entries(line.changes ?? {})}
      <li>
        <p class="what">
          {#if line.action === "created"}{words.created(who(line))}
          {:else if line.action === "deleted"}{words.deleted(who(line))}
          {:else if line.action === "restored"}{words.restored(who(line))}
          {:else if line.action === "asked"}{words.asked(who(line))}
          {:else if line.action === "approved"}{words.approved(who(line))}
          {:else if line.action === "declined"}{words.declined(who(line))}
          {:else if line.action === "withdrawn"}{words.withdrawn(who(line))}
          {:else if line.action === "reopened"}{words.reopened(who(line))}
          {:else if line.action === "escalated"}{escalated(line)}
          {:else if line.put_back}{words.putBackLine(who(line))}
          {:else}{words.updated(who(line))}{/if}
          {#if line.batch && line.batch_size > 1}<span class="batch">{words.batch(line.batch_size - 1)}</span>{/if}
          <time datetime={new Date(line.at * 1000).toISOString()} title={exact(line.at)}>{when(line.at)}</time>
          {#if line.action === "updated" && line.batch && line.batch_size > 1 && onputbackbatch}
            <Button size="sm" variant="ghost" disabled={putting} onclick={() => putBackBatch(line)}>{words.putBackOnAll(line.batch_size)}</Button>
          {:else if line.action === "updated" && onputback && changes.length > 1}
            <Button size="sm" variant="ghost" disabled={putting} onclick={() => putBack(line, changes)}>{words.putBackAll}</Button>
          {/if}
        </p>
        {#if line.action !== "created" && line.action !== "escalated" && changes.length}
          <ul>
            {#each changes as [field, [before, after]] (field)}
              <li title={`${whole(before)} → ${whole(after)}`}>
                {#if empty(before)}{words.set(label(field), text(field, after, line))}
                {:else if empty(after)}{words.emptied(label(field))}
                {:else}{words.changedFrom(label(field), text(field, before, line), text(field, after, line))}{/if}
                {#if line.action === "updated" && onputback && !(line.batch && line.batch_size > 1 && onputbackbatch)}
                  <Button
                    size="sm"
                    variant="ghost"
                    class="put-back"
                    disabled={putting}
                    aria-label={words.putBackField(label(field), text(field, before, line))}
                    onclick={() => putBack(line, [[field, [before, after]]])}>{words.putBack}</Button
                  >
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </li>
      {/if}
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
  .elyra-history blockquote { margin: 4px 0 0; padding-inline-start: 10px; border-inline-start: 2px solid var(--elyra-border); white-space: pre-wrap; overflow-wrap: anywhere; }
  .elyra-history .mention { color: var(--elyra-accent); font-weight: 500; }
  .elyra-history .said { margin: 0 0 8px; color: var(--elyra-muted); }
  .elyra-history .said p { margin: 0; }
  .elyra-history :global(.put-back) { margin-inline-start: 6px; opacity: 0; }
  .elyra-history li:hover > :global(.put-back),
  .elyra-history li:focus-within > :global(.put-back) { opacity: 1; }
</style>
