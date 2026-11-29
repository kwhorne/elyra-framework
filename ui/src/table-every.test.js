/** Table: every row out of a paged list (RFC 0073). `every` fetches page by page, with progress and a cancel. */
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Table from "./Table.svelte";
import { clipboard, confirm, files, menus, toast } from "./test/runtime.js";
import { EVERY_PAGE, fetchEvery, fetches } from "./internal/every.js";

const settle = () => new Promise((r) => setTimeout(r, 0));
const customers = Array.from({ length: 250 }, (_, i) => ({ id: i + 1, name: `Customer ${i + 1}`, credit: i * 10 }));

/** A server's index command: filters by `search`, pages at most `cap` a page. */
function server(list = customers, { cap = EVERY_PAGE } = {}) {
  return vi.fn(async (q) => {
    const matched = q.search ? list.filter((c) => c.name.includes(q.search)) : list;
    const per = Math.min(q.per_page ?? 25, cap);
    const last = Math.max(1, Math.ceil(matched.length / per));
    return { data: matched.slice((q.page - 1) * per, q.page * per), total: matched.length, per_page: per, current_page: q.page, last_page: last };
  });
}

/** The first page, as the live query has it. */
const firstPage = (per = 25, list = customers) => ({ data: list.slice(0, per), total: list.length, per_page: per, current_page: 1, last_page: Math.ceil(list.length / per) });

function mount(props) {
  return render(Table, { page: firstPage(), columns: ["name", "credit"], label: "Customers", ...props }).component;
}

describe("every.js", () => {
  it("every page, in order, at 100 a page, with the user's query; the progress after each", async () => {
    const every = server();
    const progress = [];
    const rows = await fetchEvery(every, { search: "Customer", sort: "name", page: 3 }, { onprogress: (t, n) => progress.push([t, n]) });
    expect(rows).toHaveLength(250);
    expect(rows.at(-1).id).toBe(250);
    expect(every.mock.calls.map(([q]) => q)).toEqual([1, 2, 3].map((page) => ({ search: "Customer", sort: "name", page, per_page: 100 })));
    expect(progress).toEqual([[100, 250], [200, 250], [250, 250]]);
  });

  it("a server that answers fewer a page is followed", async () => {
    const every = server(customers, { cap: 50 });
    expect(await fetchEvery(every)).toHaveLength(250);
    expect(every).toHaveBeenCalledTimes(5);
  });

  it("a row already taken is dropped (the list moved between pages); an empty page ends it", async () => {
    const answers = [
      { data: [{ id: 1 }, { id: 2 }], total: 5, last_page: 3 },
      { data: [{ id: 2 }, { id: 3 }], total: 5, last_page: 3 },
      { data: [], total: 3, last_page: 3 },
    ];
    const every = vi.fn(async (q) => answers[q.page - 1]);
    expect((await fetchEvery(every)).map((r) => r.id)).toEqual([1, 2, 3]);
  });

  it("a cancel rejects with an AbortError, and asks for no more", async () => {
    const stop = new AbortController();
    const every = server();
    const run = fetchEvery(every, {}, { signal: stop.signal, onprogress: () => stop.abort() });
    await expect(run).rejects.toMatchObject({ name: "AbortError" });
    expect(every).toHaveBeenCalledTimes(1);
  });

  it("fetches with `every` and more than one page", () => {
    expect(fetches(() => {}, { last_page: 3 })).toBe(true);
    expect(fetches(() => {}, { last_page: 1 })).toBe(false);
    expect(fetches(undefined, { last_page: 3 })).toBe(false);
  });
});

describe("a paged Table with every", () => {
  it("save(): every row the query matches, the user's search with it", async () => {
    const every = server();
    const table = mount({ every, query: { search: "Customer 1", page: 1 } });
    expect(await table.save()).toBe("/tmp/table.csv");
    const lines = files.save.mock.calls[0][0].trim().split("\r\n");
    // Customer 1, 10–19, 100–199: 111 rows, the label and the head.
    expect(lines).toHaveLength(113);
    expect(lines.slice(0, 3)).toEqual(["Customers", "Name,Credit", "Customer 1,0"]);
    expect(every.mock.calls[0][0]).toMatchObject({ search: "Customer 1", page: 1, per_page: 100 });
  });

  it("the menu says how many it takes, and Copy all copies them", async () => {
    mount({ every: server() });
    await fireEvent.contextMenu(screen.getByText("Customer 3"));
    await settle();
    const items = menus[0].items;
    expect(items.map((i) => i.label ?? "—")).toEqual(["Copy row", "Copy all 250 rows", "—", "Save 250 rows as CSV…"]);
    await items[1].action();
    await settle();
    expect(clipboard.writeText.mock.calls.at(-1)[0].split("\n")).toHaveLength(252);
    expect(toast).toHaveBeenLastCalledWith("Copied", { variant: "success" });
  });

  it("allRows() and csvAll(); csv() stays the page's", async () => {
    const table = mount({ every: server() });
    expect(await table.allRows()).toHaveLength(250);
    expect((await table.csvAll()).trim().split("\r\n")).toHaveLength(252);
    expect(table.csv().trim().split("\r\n")).toHaveLength(27);
  });

  it("a page of one: no fetch, the menu as it was", async () => {
    const every = server();
    const table = mount({ every, page: firstPage(25, customers.slice(0, 3)) });
    expect(await table.allRows()).toHaveLength(3);
    expect(every).not.toHaveBeenCalled();
    await fireEvent.contextMenu(screen.getByText("Customer 2"));
    await settle();
    expect(menus[0].items.map((i) => i.label ?? "—")).toEqual(["Copy row", "Copy table", "—", "Save as CSV…"]);
  });

  it("shows its progress with a Cancel; Esc stops it and nothing is written", async () => {
    // Page 2 waits until the test lets it go, the first time.
    let release;
    let held = true;
    const every = vi.fn((q) => (q.page === 1 || !held ? server()(q) : new Promise((r) => (release = () => r(server()(q))))));
    const table = mount({ every });
    const saving = table.save();
    await settle();
    await tick();
    expect(screen.getByRole("group", { name: "Fetching every row" })).toBeTruthy();
    expect(screen.getByText("Fetching rows… 100 of 250")).toBeTruthy();
    screen.getByRole("button", { name: "Cancel" }).focus();
    await userEvent.keyboard("{Escape}");
    release();
    expect(await saving).toBeNull();
    expect(files.save).not.toHaveBeenCalled();
    // Page 2 was the last asked for: the cancel stopped it there.
    expect(every).toHaveBeenCalledTimes(2);
    held = false;
    await tick();
    expect(screen.queryByRole("group", { name: "Fetching every row" })).toBeNull();
    await expect(table.allRows()).resolves.toHaveLength(250);
  });

  it("asks first above everyLimit; a no fetches nothing", async () => {
    const every = server();
    const table = mount({ every, everyLimit: 100 });
    confirm.mockResolvedValueOnce(false);
    expect(await table.save()).toBeNull();
    expect(confirm).toHaveBeenLastCalledWith("Fetch 250 rows? It can take a while.", { confirmLabel: "Fetch them", cancelLabel: "Cancel" });
    expect(every).not.toHaveBeenCalled();
    await expect(table.allRows()).resolves.toHaveLength(250);
  });

  it("a page that fails: the toast, nothing copied", async () => {
    const every = vi.fn(async (q) => {
      if (q.page === 2) throw new Error("offline");
      return server()(q);
    });
    mount({ every });
    await fireEvent.contextMenu(screen.getByText("Customer 3"));
    await settle();
    await menus[0].items[1].action();
    await settle();
    expect(clipboard.writeText).not.toHaveBeenCalled();
    expect(toast).toHaveBeenLastCalledWith("Couldn't copy or save the table: offline", { variant: "danger" });
  });
});
