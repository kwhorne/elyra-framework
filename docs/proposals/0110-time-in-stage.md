# RFC 0110 — Time in stage: how long work sits, and where

**Status:** implemented (2026-12-02) · **Target:** 0.71.0 · builds on [RFC 0089](0089-a-records-history.md), [RFC 0107](0107-stages.md), [RFC 0108](0108-the-board.md) and [RFC 0109](0109-escalation.md) · see [Decisions](#decisions)

## Summary

Lena leads support. The board (RFC 0108) shows nine cases in *Waiting
for the customer*. Some went there an hour ago, and one has been there
since October. The card doesn't say which. At the monthly review Lena is
asked how long a case takes from *New* to *Solved*, and which stage it
sits in longest. She can't answer either without exporting the history
to a spreadsheet. RFC 0107 left it out: "time in stage and reports on
it".

This RFC keeps each move and reads time from it:

- **Since when:** each record knows when it entered its stage. A card on
  the board and the stage badge say *Waiting · 5 days*.
- **Stale:** a stage can say how long is too long (`'stale' => '3
  days'`). A card past that is marked, so the board shows what's stuck.
- **The times:** for a period, per stage, how many entered it, the median
  and the 90th percentile of the time spent in it, and how many are in it
  now and the oldest of them. The same for the whole way, from the first
  stage to a closed one (the cycle time).
- **Shown** as `<StageTimes>`, a table with a bar per stage, beside the
  board.

## Motivation

- **Stuck work is the question a board can't answer today.** Nine cards
  in a column look the same whether they arrived today or last quarter.
  Every team with stages asks "what's been sitting there?".
- **Cycle time is the measure people report:** time to resolve a case,
  to ship an order, to hire. Apps work it out from timestamps they add
  for it, one per stage, or not at all.
- **The history has the moves, but not in a form to measure.** It's a
  JSON diff per write, only for models with `ElyraHistory`, pruned after
  a while (RFC 0089), and a query over it is slow and specific to the
  database.
- **The pieces are there:** every move goes through `Stages` (RFC 0107),
  which keeps the rules and fires `StageMoved`; the board (RFC 0108)
  has the cards; escalation (RFC 0109) has the "too long" machinery for
  later.

## Current state (0.71)

- `Stages::updated()` fires `StageMoved($record, $from, $to, $by)` and
  tells the person assigned. Nothing keeps when.
- A board's card is `{ id, title, due, stage_next, ... }`. The stage's
  state is `{ stage, label, closed, next }`.
- A record has `updated_at`, which changes on any write, not only a
  move.

## Design

### Over Laravel

- **Each move is kept** in `elyra_stage_moves` (`model`, `record`,
  `from`, `to`, `at`, `by_id`, `by_name`): a new record's first stage
  (`from` null) and every move after, written by `Stages` on the same
  write. A new `ElyraBackend::stages()` loads its migration. Without the table,
  nothing is kept and nothing below is answered.
- **Since when:** `Stages::since($record)` is the latest move's `at`. A
  record from before the table has none. `elyra:stage-moves
  --from-history` writes its moves once from the history's lines, where
  the model keeps one, and otherwise its `created_at` for the first
  stage.
- **Stale:** a stage may declare `'stale' => '3 days'` (or seconds).
  `Stages::state()` gains `since` and `stale`, and the board's cards
  `stage_since` and `stale`. Nobody is told. Telling someone is
  escalation's (RFC 0109), and a later RFC.
- **The times:** `GET /elyra/stages/{resource}/times?from=&to=` (the
  model's `viewAny`, by the list's filters as the board's are):

  ```json
  {
    "stages": [
      { "key": "waiting", "label": "Waiting for the customer",
        "entered": 41, "median": 172800, "p90": 950400,
        "now": 9, "oldest": 1759276800 }
    ],
    "cycle": { "count": 37, "median": 345600, "p90": 1209600 },
    "from": 1762041600, "to": 1764633600
  }
  ```

  A stay counts in the period it ends. A stay still open counts in `now`
  and `oldest`, not in the median. A record that goes back (*Solved* →
  *In progress*) has two stays, each counted. The cycle is from the first
  stage to the last time it entered a closed one, for the records closed
  in the period. Calendar time: no working days.
- **For the app's own queries:** `Stages::moves($record)` (its moves, in
  order), and the scopes `staleIn($stage)` and `inStageSince($at)`.

### `@elyra/ui`

- **`<StageBadge since stale>`:** *Waiting · 5 days*, the warning colour
  when stale.
- **`<Board>`:** a card's time in its stage under its title, the stale
  ones marked (a border and the words, not the colour alone).
- **`<StageTimes times>`:** a row per stage (its label, a bar for the
  median with the 90th percentile marked, *41 entered*, *9 now, the
  oldest 2 months*), then the cycle. The bars share one scale. The
  durations read *2 days*, *5 hours*, in the app's words.

### rata

- **`make:resource --board`** also writes `/{plural}/board/times`: a
  period picker (*30 days*, *90 days*, *this year*), `<StageTimes>`, and
  the command `{plural}_stage_times`. A *Times* link beside *List* and
  *Board*.
- The model's `stages()` hint shows `'stale'` on one stage, commented
  out.

### Words

`inStageFor(duration)`, `stale`, `entered(count)`, `nowIn(count)`,
`oldest(duration)`, `median`, `p90`, `cycle`, `last30Days`,
`last90Days`, `thisYear`, and the durations (`minutes`, `hours`,
`days`, `weeks`, `months`).

## Implementation plan

1. Laravel: the table and its migration, `Stages` writing moves,
   `since`, `stale`, `moves()`, the scopes, the times' route and its
   query, the board's cards, `elyra:stage-moves --from-history`; the
   test app (*Waiting* stale after 3 days) and
   `framework/tests/laravel_stage_times.rs`.
2. `@elyra/ui`: `<StageBadge>`'s and `<Board>`'s time, `<StageTimes>`;
   words, docs, gallery.
3. `ratatosk`: the times page, the command, the link, the hint; tests
   and the smoke.
4. Docs: `backend.md`, `resources.md`, `ui/stage-times.md`, the skills,
   CHANGELOG.

## Open questions

1. **Where are the moves kept?** *Recommendation:* a table of their own.
   The history is optional per model, pruned, and a JSON diff. A column
   per stage on the model (`opened_at`, `solved_at`) doesn't hold a
   record that goes back and forth, and needs a migration per stage.
2. **A record from before the table?** *Recommendation:*
   `elyra:stage-moves --from-history`, run once, from the history where
   there is one; else only its first stage from `created_at`, and its
   `since` unknown (no time on its card) until it next moves. Guessing
   from `updated_at` would be wrong for any record changed since.
3. **Stale: shown, or told?** *Recommendation:* shown only. Telling
   someone that a case has been in *Waiting* five days is escalation's
   rule with another trigger. It can be RFC 0109's next step, once
   apps have used the badge and a threshold that's worth telling.
4. **Which measures?** *Recommendation:* the count, the median and the
   90th percentile. A mean is pulled by the one case open since October;
   the median says what's typical, and the 90th says how bad the slow
   ones get. No charts of a trend over time in this RFC.
5. **Working days?** *Recommendation:* no, as RFCs 0106 and 0109 decided.
   A weekend in *Waiting* is time the customer waited.
6. **Who may see the times?** *Recommendation:* who may see the list
   (`viewAny`), narrowed by the list's filters the same way. An app
   that wants them for leads only says so in its policy or route.
7. **Computed when?** *Recommendation:* when asked, from the moves in
   the period, in SQL where it can and PHP for the percentiles. A
   cache or a summary table comes when an app has the numbers to need it.

## Decisions

Accepted 2026-12-02, with the open questions' recommendations:

1. **The moves are kept in a table of their own,** `elyra_stage_moves`.
2. **A record from before it:** `elyra:stage-moves --from-history`, once;
   without a history, its time is unknown until it next moves.
3. **Stale is shown, not told;** telling is escalation's, later.
4. **The count, the median and the 90th percentile;** no mean, no trends.
5. **No working days.**
6. **Who may see the list may see the times,** by its filters.
7. **Computed when asked;** no cache or summary table yet.

## As built

As designed, with these differences:

- **The times are the list's,** `times=1` on the list's own route when
  its `elyraList` has `'board' => 'stage'`, as the board's `board=1` is,
  not a route of the package's. So they're narrowed by the list's
  search and filters and its controller's policy without repeating them.
  The answer has `left` too (how many stays ended in the period, the
  median's count).
- **Since when** is the last kept move's, when that move is into the
  stage the record is in now; else null. A record whose moves weren't all
  kept doesn't get a wrong time.
- **Not built:** the scopes `staleIn($stage)` and `inStageSince($at)`.
  `Stages::moves($record)`, `Stages::since($record)` and
  `Stages::sinceMany($model, $keys, $stages)` are there for an app's own
  code; the scopes can come when an app needs to query by them.
- **Where the time shows:** a board card (*5 days in this stage*, and
  *Stale* with a warning border) and `<StageBadge since stale>`. The
  generated list's badge and the record's `<Stage>` don't show it yet:
  the list's rows don't carry `since`.
- **rata:** `/{plural}/board/times` is the list's third mode, *List*,
  *Board* and *Times* side by side, with *30 days*, *90 days* and *This
  year*; `{plural}_stage_times(query, from, to)` is a live command. The
  `stages()` hint marks the second stage's `'stale'`, commented out, and
  names `ElyraBackend::stages()`.
- **Tested** against the test app the Laravel CI job builds:
  `framework/tests/laravel_stage_times.rs` is a step of its own (a card's
  `stage_since`; *Waiting* stale once its move is four days back, moved
  with `php artisan tinker`; the times per stage and the cycle for 30
  days and for the last day; a record's moves deleted and written again
  by `elyra:stage-moves --from-history`); the components' tests (the
  durations, `<StageBadge>`'s since, a card's time and *Stale*,
  `<StageTimes>`'s rows, scale and cycle); and the ticket's times in the
  smoke.

## Not in this RFC

- Telling someone a record is stale (escalation on time in stage).
- Trends over time (cycle time by week) and a chart of them.
- Working days, holidays and business hours.
- Times by person or team ("Grace's median in *In progress*").
- Work-in-progress limits per column.
- Moves of a local (SQLite) resource.

## Alternatives considered

- **Read the moves from the history:** no new table, but only for
  models that keep a history, gone when it's pruned, and a query over
  JSON that differs per database.
- **A `stage_since` column on the model:** gives the card its time with
  one migration, but not the times of stages already left, so no report
  and no cycle time.
- **An app's own report from `StageMoved`:** what apps do today; every
  one writes the same table, query and percentiles.
