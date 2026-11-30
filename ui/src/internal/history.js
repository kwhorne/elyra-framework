// A table's own undo (RFC 0079): the steps it wrote, each cell's value
// before and after, and what of a step can still be taken back.

/** The most steps a table keeps. */
export const HISTORY = 50;

/** `list` with `step` at its end, the oldest dropped past `limit`. */
export const withStep = (list, step, limit = HISTORY) => [...list, step].slice(-limit);

/**
 * What undoing `step` writes: each cell's value before, where the table
 * still shows the value the step wrote (`now(row, col)` is `{ value }` as
 * shown, or null for a row not in the table). `left` is the cells that aren't.
 */
export function undoing(step, now, same) {
  const back = [];
  let left = 0;
  for (const cell of step.cells) {
    const shown = now(cell.row, cell.col);
    if (!shown || !same(shown.value, cell.after)) left++;
    else back.push({ row: cell.row, col: cell.col, value: cell.before });
  }
  return { back, left };
}
