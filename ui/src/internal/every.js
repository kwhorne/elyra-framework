// Every row out (RFC 0073): a paged list's every row, asked for page by page
// with the user's query, for Copy table and Save as CSV. A plain function
// over `every` (the app's `(query) => Promise<Page>`), so a test runs it
// without a table.

/** The largest page both `make:resource`'s commands and `elyraList` answer. */
export const EVERY_PAGE = 100;

/** The error a cancel rejects with, as `fetch` names it. */
export function aborted() {
  const error = new Error("The export was cancelled");
  error.name = "AbortError";
  return error;
}

/**
 * Every row `every` answers for `query`: pages from 1, at most
 * `EVERY_PAGE` a page (the server's own `per_page` followed), in order. A
 * row whose key was already taken (the list changed between pages) is
 * dropped. `onprogress(taken, total)` after each page; `signal` stops it,
 * rejecting with an `AbortError`.
 */
export async function fetchEvery(every, query = {}, { signal, onprogress, keyOf = (row) => row?.id } = {}) {
  const base = { ...query };
  delete base.page;
  const rows = [];
  const seen = new Set();
  let page = 1;
  let last = 1;
  let total = 0;
  do {
    if (signal?.aborted) throw aborted();
    const answer = await every({ ...base, page, per_page: EVERY_PAGE });
    if (signal?.aborted) throw aborted();
    if (!answer || !Array.isArray(answer.data)) throw new Error("The list's command didn't answer a page");
    for (const row of answer.data) {
      const k = keyOf(row);
      if (k !== undefined && k !== null) {
        if (seen.has(k)) continue;
        seen.add(k);
      }
      rows.push(row);
    }
    last = Number(answer.last_page) || 1;
    total = Math.max(Number(answer.total) || 0, rows.length);
    onprogress?.(rows.length, total);
    // A page that's empty before the last ends it: the list shrank.
    if (answer.data.length === 0) break;
    page++;
  } while (page <= last);
  return rows;
}

/** Whether a paged table's export fetches: `every` given and more than one page. */
export const fetches = (every, result) => typeof every === "function" && (Number(result?.last_page) || 1) > 1;
