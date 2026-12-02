<!--
  A list as a board (RFC 0108): a column per stage (RFC 0107), its count
  at the top, the records as cards. `board` is the server's answer, `{
  stages: [{ key, label, closed, count, data }] }`, each card with
  `stage_next` (where the user may move it). A card is moved by dragging
  it to a column, by the keyboard (Space picks it up, ←/→ choose, Space
  drops, Esc puts it back), or by its *Move to…*; it moves at once, and
  `onmove(record, to)` writes: a refusal puts it back and says why. A
  closed stage is folded to its count and latest few; `onmore(key, page)`
  answers a column's next page. `card` is the app's snippet for a card,
  else its `title`, `person` and `due`, and, when the server keeps the
  moves (RFC 0110), how long it's been in its stage (`stage_since`, by
  the answer's `now` when it has one) and *Stale* (`stale`, its border
  and the word, not the colour alone).
-->
<script>
  import { useWords } from "./internal/words.js";
  import Button from "./Button.svelte";
  import Dropdown from "./Dropdown.svelte";
  import MenuItem from "./MenuItem.svelte";
  import DueBadge from "./DueBadge.svelte";
  import { since as elapsed, span } from "./internal/durations.js";

  let {
    board = null,
    onmove,
    onmore = undefined,
    onopen = undefined,
    card = undefined,
    title = undefined,
    person = undefined,
    due = undefined,
    keyOf = undefined,
    labels = {},
    class: className = "",
    ...rest
  } = $props();

  const words = useWords("board", () => labels);
  const stageWords = useWords("stage", () => labels);

  /** The columns, kept here so a move shows at once. */
  let columns = $state([]);
  $effect(() => {
    columns = (board?.stages ?? []).map((s) => ({ ...s, data: [...(s.data ?? [])], open: !s.closed }));
  });

  let dragged = $state(null);
  let over = $state(null);
  let picked = $state(null);
  let failed = $state(null);
  let said = $state("");

  const titleOf = (record) => String(title ? title(record) : (record.title ?? record.name ?? `#${record.id}`));
  const idOf = (record) => (keyOf ? keyOf(record) : record.id);
  const nextOf = (record) => record.stage_next ?? [];
  const canGo = (record, to) => nextOf(record).includes(to);
  const labelOf = (key) => columns.find((c) => c.key === key)?.label ?? key;

  async function move(record, from, to) {
    if (from === to || !canGo(record, to)) return;
    failed = null;
    const id = idOf(record);
    const source = columns.find((c) => c.key === from);
    const target = columns.find((c) => c.key === to);
    const at = source.data.findIndex((r) => idOf(r) === id);
    // At once, here: out of its column, at the top of the other.
    source.data.splice(at, 1);
    source.count -= 1;
    target.data.unshift({ ...record, stage_next: [] });
    target.count += 1;
    said = words.droppedIn(titleOf(record), target.label);
    try {
      const answer = await onmove(record, to);
      const moved = target.data.find((r) => idOf(r) === id);
      if (moved) moved.stage_next = answer?.next?.map((s) => s.key) ?? [];
    } catch (error) {
      // Put back where it was.
      const i = target.data.findIndex((r) => idOf(r) === id);
      if (i >= 0) target.data.splice(i, 1);
      target.count -= 1;
      source.data.splice(Math.max(0, at), 0, record);
      source.count += 1;
      failed = error?.message ?? String(error);
      said = failed;
    }
  }

  async function more(column) {
    if (!onmore) return;
    const page = (column.page ?? 1) + 1;
    const rows = await onmore(column.key, page);
    const answer = Array.isArray(rows) ? rows : (rows?.stages?.[0]?.data ?? rows?.data ?? []);
    const seen = new Set(column.data.map(idOf));
    column.data.push(...answer.filter((r) => !seen.has(idOf(r))));
    column.page = page;
  }

  // Dragging.
  function dragStart(event, record, from) {
    dragged = { record, from };
    event.dataTransfer?.setData("text/plain", String(idOf(record)));
    if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
  }
  function dragOver(event, to) {
    if (!dragged || !canGo(dragged.record, to)) return;
    event.preventDefault();
    over = to;
  }
  function drop(event, to) {
    event.preventDefault();
    const was = dragged;
    dragged = null;
    over = null;
    if (was) move(was.record, was.from, to);
  }
  function dragEnd() {
    dragged = null;
    over = null;
  }

  // The keyboard: Space picks up, ←/→ choose among where it may go, Space drops, Esc puts back.
  function key(event, record, from) {
    if (event.key === " " || event.key === "Enter") {
      if (event.key === "Enter" && !picked && onopen) {
        onopen(record);
        return;
      }
      event.preventDefault();
      if (!picked) {
        const ways = nextOf(record);
        if (ways.length === 0) {
          said = words.cantMove(titleOf(record));
          return;
        }
        picked = { record, from, to: ways[0] };
        said = words.pickedUp(titleOf(record), labelOf(ways[0]));
      } else {
        const { record: r, from: f, to } = picked;
        picked = null;
        move(r, f, to);
      }
    } else if (picked && (event.key === "ArrowRight" || event.key === "ArrowLeft")) {
      event.preventDefault();
      const ways = columns.map((c) => c.key).filter((k) => canGo(picked.record, k));
      const i = ways.indexOf(picked.to);
      const to = ways[(i + (event.key === "ArrowRight" ? 1 : ways.length - 1)) % ways.length];
      picked = { ...picked, to };
      said = labelOf(to);
    } else if (picked && event.key === "Escape") {
      event.preventDefault();
      picked = null;
      said = words.putBack(titleOf(record));
    }
  }

  const goes = (to) => (dragged ? canGo(dragged.record, to) : picked ? picked.to === to : false);
  const dim = (to) => (dragged && !canGo(dragged.record, to) && dragged.from !== to) || false;
</script>

<div class="elyra-board {className}" {...rest}>
  {#if failed}<p class="failed" role="alert">{failed}</p>{/if}
  <div class="columns">
    {#each columns as column (column.key)}
      <section
        class="column"
        class:closed={column.closed}
        class:goes={goes(column.key)}
        class:over={over === column.key}
        class:dim={dim(column.key)}
        data-stage={column.key}
        aria-label={column.label}
        ondragover={(e) => dragOver(e, column.key)}
        ondragleave={() => over === column.key && (over = null)}
        ondrop={(e) => drop(e, column.key)}
      >
        <header>
          <h3>{column.label}</h3>
          <span class="count">{column.count}</span>
        </header>
        {#if column.closed && !column.open}
          <Button size="sm" variant="ghost" onclick={() => (column.open = true)}>{words.showClosed(column.count)}</Button>
        {:else}
          <ul>
            {#each column.data as record (idOf(record))}
              <li
                class="card"
                class:picked={picked && idOf(picked.record) === idOf(record)}
                class:stale={record.stale}
                draggable={nextOf(record).length > 0}
                tabindex="0"
                aria-roledescription={words.card}
                aria-label={titleOf(record)}
                ondragstart={(e) => dragStart(e, record, column.key)}
                ondragend={dragEnd}
                onkeydown={(e) => key(e, record, column.key)}
              >
                {#if card}
                  {@render card(record)}
                {:else}
                  <div class="title">
                    {#if onopen}<button class="link" onclick={() => onopen(record)}>{titleOf(record)}</button>{:else}{titleOf(record)}{/if}
                  </div>
                  <div class="meta">
                    {#if person}{@render person(record)}{/if}
                    {#if due && due(record)}<DueBadge due={due(record)} />{/if}
                  </div>
                  {#if record.stage_since}
                    <p class="since">
                      {stageWords.inStageFor(span(elapsed(record.stage_since, board?.now), stageWords))}{#if record.stale}<span class="stale">{stageWords.stale}</span>{/if}
                    </p>
                  {/if}
                {/if}
                {#if nextOf(record).length > 0}
                  <Dropdown size="sm" variant="ghost" label={words.moveTo} align="end">
                    {#each nextOf(record) as to (to)}
                      <MenuItem onclick={() => move(record, column.key, to)}>{labelOf(to)}</MenuItem>
                    {/each}
                  </Dropdown>
                {/if}
              </li>
            {/each}
          </ul>
          {#if column.data.length < column.count && onmore}
            <Button size="sm" variant="ghost" onclick={() => more(column)}>{words.moreInColumn(column.count - column.data.length)}</Button>
          {/if}
        {/if}
      </section>
    {/each}
  </div>
  <div class="said" aria-live="polite">{said}</div>
</div>

<style>
  .elyra-board { display: flex; flex-direction: column; gap: 8px; min-height: 0; }
  .elyra-board .failed { color: var(--elyra-danger); margin: 0; }
  .columns { display: flex; gap: 12px; overflow-x: auto; align-items: flex-start; padding-bottom: 4px; }
  .column { flex: 0 0 260px; display: flex; flex-direction: column; gap: 8px; padding: 8px; border-radius: 8px; background: var(--elyra-inset); border: 1px solid var(--elyra-border); transition: opacity var(--elyra-duration-fast); }
  .column.goes { border-color: var(--elyra-accent); }
  .column.over { background: var(--elyra-accent-soft); }
  .column.dim { opacity: 0.45; }
  .column header { display: flex; align-items: center; justify-content: space-between; }
  .column h3 { margin: 0; font-size: 0.9em; font-weight: 600; }
  .column .count { color: var(--elyra-muted); font-size: 0.85em; }
  .column ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .card { display: flex; flex-direction: column; gap: 4px; padding: 8px; border-radius: 6px; background: var(--elyra-surface, var(--elyra-bg)); border: 1px solid var(--elyra-border); cursor: grab; position: relative; }
  .card:focus-visible { outline: 2px solid var(--elyra-accent); outline-offset: 1px; }
  .card.picked { border-color: var(--elyra-accent); box-shadow: 0 2px 8px rgb(0 0 0 / 0.15); }
  .card .title { font-weight: 500; }
  .card .meta { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  .card .since { margin: 0; font-size: 0.85em; color: var(--elyra-muted); display: flex; gap: 6px; align-items: baseline; }
  .card .since .stale { color: var(--elyra-warning); font-weight: 600; }
  .card.stale { border-color: var(--elyra-warning); border-left-width: 3px; }
  .card :global(.elyra-dropdown) { align-self: flex-end; }
  .link { background: none; border: 0; padding: 0; color: inherit; font: inherit; cursor: pointer; text-align: left; }
  .link:hover { text-decoration: underline; }
  .said { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); }
</style>
