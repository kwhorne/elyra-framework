<!--
  The app's activity (RFC 0090): every record's history in one place, by
  day, newest first. `of(query)` fetches a page of lines (`query`: the
  `models`, `user`, `actions`, `since`, `until` and `before` a line's id),
  as `activity_index` answers; `models` names each model (`label`, `one`,
  `many`, and its `fields`' labels) and is what the feed may show. A batch
  is one line that opens to its rows through `batch(id)`; `users()` gives
  the *Who* filter its people; `href(model, record)` links a line to its
  record. `filter` is bindable, so a page can keep it in its URL.
  `comments(query)` (RFC 0093) fetches a page of comments with the same
  query, shown among the lines by time; *Commented* is then a choice of
  *What*.
-->
<script>
  import { useAppLocale, useWords } from "./internal/words.js";
  import { segments } from "./internal/comments.js";
  import Button from "./Button.svelte";
  import Select from "./Select.svelte";
  import Spinner from "./Spinner.svelte";

  let {
    of,
    models = {},
    batch = undefined,
    comments = undefined,
    users = undefined,
    href = undefined,
    filter = $bindable({}),
    pageSize = 25,
    watch = undefined,
    labels = {},
    class: className = "",
    ...rest
  } = $props();

  const words = useWords("activity", () => labels);
  const said = useWords("history");
  const appLocale = useAppLocale();
  const ANY = "*";

  let lines = $state.raw([]);
  let loading = $state(false);
  let more = $state(false);
  /** The comments fetched, and whether there are older ones. */
  let notes = $state.raw([]);
  let moreNotes = $state(false);
  let failed = $state(null);
  let people = $state.raw([]);
  /** Each opened batch's rows, by its id. */
  let opened = $state.raw(new Map());

  /** The query a page is fetched with: the filter's, over the models given. */
  function query(before) {
    const all = Object.keys(models);
    const since = filter.when === "today" ? startOfDay(0) : filter.when === "week" ? startOfDay(6) : filter.when === "month" ? startOfDay(29) : null;
    return {
      models: filter.model && all.includes(filter.model) ? [filter.model] : all,
      user: filter.user ?? null,
      actions: filter.action ? [filter.action] : [],
      since,
      until: null,
      before,
    };
  }
  /** Midnight `days` ago, unix seconds. */
  function startOfDay(days) {
    const d = new Date();
    d.setHours(0, 0, 0, 0);
    d.setDate(d.getDate() - days);
    return Math.floor(d.getTime() / 1000);
  }

  const pageOf = (answer) => (Array.isArray(answer) ? answer : (answer?.data ?? []));
  /** Only comments asked for: no lines to fetch. */
  const onlyComments = () => Boolean(comments) && filter.action === "commented";

  async function fetchLines(before) {
    if (onlyComments()) {
      lines = [];
      more = false;
      return;
    }
    const page = pageOf(await of(query(before)));
    lines = before === null ? page : [...lines, ...page];
    more = page.length >= pageSize;
  }
  async function fetchNotes(before) {
    if (!comments) return;
    const page = pageOf(await comments(query(before)));
    notes = before === null ? page : [...notes, ...page];
    moreNotes = page.length >= pageSize;
  }
  /** The newest page of both, or `older`'s next page. */
  async function fetchPage(older = null) {
    loading = true;
    failed = null;
    try {
      if (older === "lines") await fetchLines(lines.at(-1)?.id ?? null);
      else if (older === "notes") await fetchNotes(notes.at(-1)?.id ?? null);
      else await Promise.all([fetchLines(null), fetchNotes(null)]);
    } catch (error) {
      failed = error?.message ?? String(error);
    } finally {
      loading = false;
    }
  }
  /**
   * The lines and the comments, newest first. While one has older entries
   * to fetch, the other's older than its oldest wait, so neither runs
   * ahead.
   */
  const entries = $derived.by(() => {
    const cut = Math.max(more ? (lines.at(-1)?.at ?? -Infinity) : -Infinity, moreNotes ? (notes.at(-1)?.at ?? -Infinity) : -Infinity);
    const all = [...lines.map((line) => ({ key: `l${line.id}`, at: line.at, id: line.id, line })), ...notes.map((comment) => ({ key: `c${comment.id}`, at: comment.at, id: comment.id, comment }))];
    return all.filter((e) => e.at >= cut).sort((a, b) => b.at - a.at || b.id - a.id);
  });
  /** Which feed's next page comes first: the one whose oldest is newest. */
  const older = $derived.by(() => {
    if (more && moreNotes) return (lines.at(-1)?.at ?? 0) >= (notes.at(-1)?.at ?? 0) ? "lines" : "notes";
    return more ? "lines" : moreNotes ? "notes" : null;
  });

  // The newest again whenever the source or the filter is another one.
  let source = null;
  let asked = null;
  $effect(() => {
    const key = JSON.stringify([filter.user ?? null, filter.model ?? null, filter.action ?? null, filter.when ?? null, Object.keys(models)]);
    if (of === source && key === asked) return;
    source = of;
    asked = key;
    lines = [];
    notes = [];
    opened = new Map();
    void fetchPage();
  });
  // Written meanwhile (`watch` changed): the newest page again, in place.
  let watched = false;
  $effect(() => {
    void watch;
    if (!watched) {
      watched = true;
      return;
    }
    void fetchPage();
  });
  // The people to filter by, once.
  $effect(() => {
    if (!users) return;
    void Promise.resolve(users()).then(
      (found) => (people = found ?? []),
      () => (people = []),
    );
  });

  function set(name, value) {
    filter = { ...filter, [name]: value === ANY ? undefined : value };
  }

  async function toggle(line) {
    const next = new Map(opened);
    if (next.has(line.batch)) {
      next.delete(line.batch);
      opened = next;
      return;
    }
    next.set(line.batch, null);
    opened = next;
    try {
      const rows = await batch(line.batch);
      opened = new Map(opened).set(line.batch, rows ?? []);
    } catch (error) {
      opened = new Map(opened).set(line.batch, { failed: error?.message ?? String(error) });
    }
  }

  const modelOf = (line) => models[line.model] ?? {};
  const one = (line) => modelOf(line).one ?? line.model;
  const many = (line) => modelOf(line).many ?? modelOf(line).label?.toLowerCase() ?? line.model;
  const who = (line) => line.user?.name ?? said.theApp;
  const titleOf = (line) => line.title ?? `#${line.record}`;
  const linkOf = (line) => (href && line.action !== "deleted" ? href(line.model, line.record) : null);
  const label = (line, field) => modelOf(line).fields?.[field] ?? field.replace(/_/g, " ").replace(/^./, (c) => c.toUpperCase());
  function text(value, line = undefined) {
    // A person field's, named with the line (RFC 0096).
    const person = value === null || value === undefined ? undefined : line?.names?.[String(value)];
    if (person) return person;
    if (value === null || value === undefined || value === "") return said.empty;
    if (typeof value === "boolean") return value ? said.yes : said.no;
    const s = typeof value === "object" ? JSON.stringify(value) : String(value);
    return s.length > 80 ? `${s.slice(0, 79)}…` : s;
  }

  /** The entries by day: "Today", "Yesterday", or the date. */
  const days = $derived.by(() => {
    const out = [];
    for (const entry of entries) {
      const d = new Date(entry.at * 1000);
      const key = `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
      if (out.at(-1)?.key !== key) out.push({ key, at: entry.at, entries: [] });
      out.at(-1).entries.push(entry);
    }
    return out;
  });
  /** A comment's first line, mentions as `@name`. */
  function firstLine(comment) {
    const text = segments(comment.body)
      .map((part) => (part.kind === "mention" ? `@${part.name}` : part.text))
      .join("");
    const first = text.split("\n").find((l) => l.trim()) ?? "";
    return first.length > 140 ? `${first.slice(0, 139)}…` : first;
  }
  function dayName(at) {
    const start = startOfDay(0);
    if (at >= start) return words.today;
    if (at >= start - 86400) return words.yesterday;
    return new Date(at * 1000).toLocaleDateString(appLocale(), { weekday: "long", day: "numeric", month: "long", year: "numeric" });
  }
  const time = (at) => new Date(at * 1000).toLocaleTimeString(appLocale(), { hour: "2-digit", minute: "2-digit" });
  const exact = (at) => new Date(at * 1000).toLocaleString(appLocale());

  /** ↑/↓ between the feed's links and buttons. */
  function keys(event) {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    const items = [...event.currentTarget.querySelectorAll("a, button")];
    const at = items.indexOf(document.activeElement);
    if (at < 0) return;
    const next = items[at + (event.key === "ArrowDown" ? 1 : -1)];
    if (next) {
      event.preventDefault();
      next.focus();
    }
  }

  const modelOptions = $derived([{ value: ANY, label: words.everything }, ...Object.entries(models).map(([value, m]) => ({ value, label: m.label ?? value }))]);
  const userOptions = $derived([{ value: ANY, label: words.everyone }, ...people.filter((p) => p.id !== null && p.id !== undefined).map((p) => ({ value: String(p.id), label: p.name }))]);
  const actionOptions = $derived([
    { value: ANY, label: words.allChanges },
    { value: "created", label: words.created },
    { value: "updated", label: words.updated },
    { value: "deleted", label: words.deleted },
    { value: "restored", label: words.restored },
    ...(comments ? [{ value: "commented", label: words.commented }] : []),
  ]);
  const whenOptions = $derived([
    { value: ANY, label: words.anyTime },
    { value: "today", label: words.today },
    { value: "week", label: words.lastWeek },
    { value: "month", label: words.lastMonth },
  ]);
</script>

{#snippet record(line)}
  {@const link = linkOf(line)}
  {#if link}<a href={link}>{titleOf(line)}</a>{:else}<span class="title">{titleOf(line)}</span>{/if}
{/snippet}

{#snippet changes(line)}
  {@const list = Object.entries(line.changes ?? {})}
  {#if line.action === "updated" && list.length}
    <ul class="changes">
      {#each list as [field, [before, after]] (field)}
        <li>
          {#if line.batch_size > 1}{said.set(label(line, field), text(after, line))}
          {:else if before === null || before === undefined || before === ""}{said.set(label(line, field), text(after, line))}
          {:else if after === null || after === undefined || after === ""}{said.emptied(label(line, field))}
          {:else}{said.changedFrom(label(line, field), text(before, line), text(after, line))}{/if}
        </li>
      {/each}
    </ul>
  {/if}
{/snippet}

<section class="elyra-activity {className}" aria-label={words.activity} {...rest}>
  <div class="filters">
    {#if users}
      <label><span>{words.who}</span><Select aria-label={words.who} options={userOptions} value={filter.user ?? ANY} onchange={(v) => set("user", v)} /></label>
    {/if}
    {#if Object.keys(models).length > 1}
      <label><span>{words.which}</span><Select aria-label={words.which} options={modelOptions} value={filter.model ?? ANY} onchange={(v) => set("model", v)} /></label>
    {/if}
    <label><span>{words.what}</span><Select aria-label={words.what} options={actionOptions} value={filter.action ?? ANY} onchange={(v) => set("action", v)} /></label>
    <label><span>{words.when}</span><Select aria-label={words.when} options={whenOptions} value={filter.when ?? ANY} onchange={(v) => set("when", v)} /></label>
  </div>

  {#if failed}
    <p class="failed" role="alert">{failed}</p>
  {:else if !loading && entries.length === 0}
    <p class="none">{words.noActivity}</p>
  {/if}

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="feed" onkeydown={keys}>
    {#each days as day (day.key)}
      <h3>{dayName(day.at)}</h3>
      <ol>
        {#each day.entries as entry (entry.key)}
          {#if entry.comment}
            {@const c = entry.comment}
            <li class="comment">
              <p class="what">
                <span>{words.commentedRecord(c.author?.name ?? said.theApp, one(c))}</span>
                {@render record(c)}
                <time datetime={new Date(c.at * 1000).toISOString()} title={exact(c.at)}>{time(c.at)}</time>
              </p>
              <p class="said">{firstLine(c)}</p>
            </li>
          {:else}
          {@const line = entry.line}
          <li>
            <p class="what">
              {#if line.batch && line.batch_size > 1}
                <span>
                  {#if line.action === "deleted"}{words.deletedMany(who(line), line.batch_size, many(line))}
                  {:else if line.action === "restored"}{words.restoredMany(who(line), line.batch_size, many(line))}
                  {:else}{words.changedMany(who(line), line.batch_size, many(line))}{/if}
                </span>
                {#if batch}
                  <Button size="sm" variant="ghost" aria-expanded={opened.has(line.batch)} onclick={() => toggle(line)}>
                    {opened.has(line.batch) ? words.hideRows : words.showRows(line.batch_size)}
                  </Button>
                {/if}
              {:else}
                <span>
                  {#if line.action === "created"}{words.createdRecord(who(line), one(line))}
                  {:else if line.action === "deleted"}{words.deletedRecord(who(line), one(line))}
                  {:else if line.action === "restored"}{words.restoredRecord(who(line), one(line))}
                  {:else if line.action === "asked"}{words.askedRecord(who(line), one(line))}
                  {:else if line.action === "approved"}{words.approvedRecord(who(line), one(line))}
                  {:else if line.action === "declined"}{words.declinedRecord(who(line), one(line))}
                  {:else if line.action === "withdrawn"}{words.withdrawnRecord(who(line), one(line))}
                  {:else if line.action === "reopened"}{words.reopenedRecord(who(line), one(line))}
                  {:else}{words.changedRecord(who(line), one(line))}{/if}
                </span>
                {@render record(line)}
              {/if}
              <time datetime={new Date(line.at * 1000).toISOString()} title={exact(line.at)}>{time(line.at)}</time>
            </p>
            {@render changes(line)}
            {#if line.batch && opened.has(line.batch)}
              {@const rows = opened.get(line.batch)}
              {#if rows === null}
                <Spinner size="sm" label={words.loading} />
              {:else if rows.failed}
                <p class="failed" role="alert">{rows.failed}</p>
              {:else}
                <ul class="rows">
                  {#each rows as row (row.id)}<li>{@render record(row)}</li>{/each}
                </ul>
              {/if}
            {/if}
          </li>
          {/if}
        {/each}
      </ol>
    {/each}
  </div>

  {#if loading}
    <Spinner size="sm" label={words.loading} />
  {:else if older}
    <Button size="sm" variant="ghost" onclick={() => fetchPage(older)}>{words.showMore}</Button>
  {/if}
</section>

<style>
  .elyra-activity { display: grid; gap: 12px; }
  .elyra-activity .filters { display: flex; flex-wrap: wrap; gap: 8px 16px; align-items: center; }
  .elyra-activity .filters label { display: inline-flex; gap: 6px; align-items: center; color: var(--elyra-muted); font-size: 0.9em; }
  .elyra-activity h3 { margin: 8px 0 4px; font-size: 0.95em; color: var(--elyra-muted); font-weight: 600; }
  .elyra-activity ol { list-style: none; margin: 0; padding: 0; display: grid; gap: 10px; }
  .elyra-activity .what { margin: 0; display: flex; flex-wrap: wrap; gap: 6px; align-items: baseline; }
  .elyra-activity time, .elyra-activity .none { color: var(--elyra-muted); font-size: 0.9em; }
  .elyra-activity ul { margin: 4px 0 0; padding-inline-start: 18px; }
  .elyra-activity .failed { color: var(--elyra-danger); }
  .elyra-activity .said { margin: 2px 0 0; color: var(--elyra-muted); overflow-wrap: anywhere; }
</style>
