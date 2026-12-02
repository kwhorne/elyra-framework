<!--
  When a record's work is due (RFC 0106): *Due today*, *Due tomorrow*,
  *Due Fri, 12 Dec*, *Overdue*, *3 days overdue*; nothing without a date.
  `due` is a day (`2026-12-12`, due by its end), a date and time (ISO), or
  the moment in Unix seconds (as the inbox answers it); `now` the server's
  clock when it says (the inbox's `now`), else this one's.
-->
<script>
  import { useAppLocale, useWords } from "./internal/words.js";

  let { due = null, now = undefined, labels = {}, class: className = "", ...rest } = $props();

  const words = useWords("due", () => labels);
  const appLocale = useAppLocale();

  /** Local midnight of the day `d` falls on, in ms. */
  const dayOf = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const DAY = 86_400_000;

  const state = $derived.by(() => {
    if (due === null || due === undefined || due === "") return null;
    const clock = new Date(now === undefined ? Date.now() : now * 1000);
    let moment;
    if (typeof due === "number") moment = new Date(due * 1000);
    else if (/^\d{4}-\d{2}-\d{2}$/.test(due)) {
      const [y, m, d] = due.split("-").map(Number);
      moment = new Date(y, m - 1, d + 1);
    } else moment = new Date(due);
    if (Number.isNaN(moment.getTime())) return null;
    // The day it's due on: a day's is the one before the midnight it ends at
    // (and a moment at midnight is the end of the day before).
    const dueDay = dayOf(new Date(moment.getTime() - 1000));
    const days = Math.round((dueDay - dayOf(clock)) / DAY);
    const overdue = clock.getTime() >= moment.getTime();
    if (overdue) return { overdue, text: days < 0 ? words.overdueDays(-days) : words.overdue };
    if (days === 0) return { overdue, text: words.dueToday };
    if (days === 1) return { overdue, text: words.dueTomorrow };
    const fmt = days < 7 ? { weekday: "short", day: "numeric", month: "short" } : { day: "numeric", month: "short", year: clock.getFullYear() === new Date(dueDay).getFullYear() ? undefined : "numeric" };
    return { overdue, text: words.dueOn(new Date(dueDay).toLocaleDateString(appLocale(), fmt)) };
  });
</script>

{#if state}
  <span class="elyra-due {className}" class:overdue={state.overdue} {...rest}>{state.text}</span>
{/if}

<style>
  .elyra-due { display: inline-block; padding: 0 6px; border-radius: 999px; font-size: 0.85em; line-height: 1.6; white-space: nowrap; color: var(--elyra-muted); border: 1px solid var(--elyra-border); }
  .elyra-due.overdue { color: var(--elyra-danger); border-color: currentColor; font-weight: 500; }
</style>
