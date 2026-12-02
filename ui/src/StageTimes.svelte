<!--
  How long work sits in each stage (RFC 0110): `times` is the list's
  answer to `times=1`, `{ stages: [{ key, label, closed, entered, left,
  median, p90, now, oldest }], cycle: { count, median, p90 }, from, to }`.
  A row per stage: its label, a bar for the median with the 90th
  percentile marked (the bars share one scale), how many entered and
  left it, and how many are in it now and since when the oldest; then
  the cycle, from the first stage to a closed one. Durations read *2
  days*, *5 hours*; `now` (the server's) for the oldest, else this clock.
-->
<script>
  import { useWords } from "./internal/words.js";
  import { since as elapsed, span } from "./internal/durations.js";

  let { times = null, now = undefined, labels = {}, class: className = "", ...rest } = $props();

  const words = useWords("stageTimes", () => labels);
  const stageWords = useWords("stage", () => labels);

  const rows = $derived(times?.stages ?? []);
  /** The scale: the longest 90th percentile (or median) of any stage. */
  const scale = $derived(Math.max(1, ...rows.map((r) => r.p90 ?? r.median ?? 0)));
  const empty = $derived(times !== null && rows.every((r) => !r.entered && !r.left && !r.now));
  const pct = (seconds) => `${Math.min(100, (100 * (seconds ?? 0)) / scale).toFixed(1)}%`;
  const time = (seconds) => span(seconds, stageWords);
</script>

<section class="elyra-stage-times {className}" aria-label={words.stageTimes} {...rest}>
  {#if times === null}
    <p class="none">…</p>
  {:else if empty}
    <p class="none">{words.noTimes}</p>
  {:else}
    <table>
      <thead>
        <tr>
          <th scope="col">{words.stage}</th>
          <th scope="col">{words.median} · {words.p90}</th>
          <th scope="col">{words.howMany}</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as row (row.key)}
          <tr data-stage={row.key} class:closed={row.closed}>
            <th scope="row">{row.label}</th>
            <td class="bar-cell">
              {#if row.median !== null && row.median !== undefined}
                <div class="bar" role="img" aria-label={`${words.median} ${time(row.median)}, ${words.p90} ${time(row.p90)}`}>
                  <span class="median" style:width={pct(row.median)}></span>
                  {#if row.p90 !== null && row.p90 !== undefined}<span class="p90" style:left={pct(row.p90)}></span>{/if}
                </div>
                <span class="numbers">{time(row.median)} · {time(row.p90)}</span>
              {:else}
                <span class="numbers">—</span>
              {/if}
            </td>
            <td class="counts">
              {words.entered(row.entered)}, {words.left(row.left)};
              {words.nowIn(row.now)}{#if row.now > 0 && row.oldest}, {words.oldest(time(elapsed(row.oldest, now)))}{/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    {#if times.cycle}
      <p class="cycle">
        <strong>{words.cycle}:</strong>
        {words.closedCount(times.cycle.count)}{#if times.cycle.median !== null && times.cycle.median !== undefined}{" "}·
          {words.median} {time(times.cycle.median)} · {words.p90} {time(times.cycle.p90)}{/if}
      </p>
    {/if}
  {/if}
</section>

<style>
  .elyra-stage-times { display: grid; gap: 12px; }
  .elyra-stage-times table { border-collapse: collapse; width: 100%; }
  .elyra-stage-times th, .elyra-stage-times td { text-align: left; padding: 6px 8px; border-bottom: 1px solid var(--elyra-border); vertical-align: middle; }
  .elyra-stage-times thead th { font-size: 0.85em; color: var(--elyra-muted); font-weight: 500; }
  .elyra-stage-times tbody th { font-weight: 500; white-space: nowrap; }
  .elyra-stage-times tr.closed th { color: var(--elyra-muted); }
  .elyra-stage-times .bar-cell { width: 50%; }
  .elyra-stage-times .bar { position: relative; height: 10px; border-radius: 5px; background: color-mix(in srgb, var(--elyra-accent) 12%, transparent); }
  .elyra-stage-times .median { position: absolute; inset: 0 auto 0 0; border-radius: 5px; background: var(--elyra-accent); }
  .elyra-stage-times .p90 { position: absolute; top: -3px; bottom: -3px; width: 2px; background: var(--elyra-text); }
  .elyra-stage-times .numbers, .elyra-stage-times .counts, .elyra-stage-times .none { font-size: 0.85em; color: var(--elyra-muted); }
  .elyra-stage-times .cycle { margin: 0; }
</style>
