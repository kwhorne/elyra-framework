/** Table: grouped rows and subtotals (RFC 0074). Runs of a column's value, each under a header with its count and totals. */
import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Table from "./Table.svelte";
import TableFixture from "./test/TableFixture.svelte";
import { menus, store } from "./test/runtime.js";
import { groupKey, groupsOf, inGroupOrder, runsOf, wholesOf } from "./internal/groups.js";
import { queryOf, matches, viewOf } from "./internal/views.js";

const invoices = [
  { id: 1, number: "2041", customer: "Ada", status: "open", amount: 100 },
  { id: 2, number: "2042", customer: "Grace", status: "paid", amount: 20 },
  { id: 3, number: "2043", customer: "Ada", status: "paid", amount: 300 },
  { id: 4, number: "2044", customer: null, status: "open", amount: 5 },
  { id: 5, number: "2045", customer: "Grace", status: "open", amount: 40 },
];
const columns = ["number", "customer", "status", { key: "amount", align: "end", total: "sum" }];
const settle = () => new Promise((r) => setTimeout(r, 0));
const heads = () =>
  [...document.querySelectorAll("tr.group-head")].map((tr) =>
    [...tr.children].map((c) => c.textContent.replace(/\s+/g, " ").trim()).filter(Boolean).join(" "),
  );
const numbers = () => [...document.querySelectorAll("tbody tr[data-row]")].map((tr) => tr.querySelector("td").textContent.trim());

describe("groups.js", () => {
  it("a group's key is its value as text; none is the empty key", () => {
    expect([groupKey("Ada"), groupKey(3), groupKey(null), groupKey(undefined), groupKey(new Date("2026-11-29T10:00:00Z"))]).toEqual([
      "Ada",
      "3",
      "",
      "",
      "2026-11-29",
    ]);
  });

  it("the group's order first, then the rows' own; none last; desc when the sort is the group's", () => {
    expect(inGroupOrder(invoices, "customer").map((r) => r.id)).toEqual([1, 3, 2, 5, 4]);
    expect(inGroupOrder(invoices, "customer", { sort: "customer", direction: "desc" }).map((r) => r.id)).toEqual([2, 5, 1, 3, 4]);
    expect(inGroupOrder(invoices, "customer", { sort: "amount", direction: "desc" }).map((r) => r.id)).toEqual([1, 3, 2, 5, 4]);
    expect(inGroupOrder([{ n: 10 }, { n: 9 }, { n: 100 }], "n").map((r) => r.n)).toEqual([9, 10, 100]);
  });

  it("runs, wholes, and a group without its whole is the page's own", () => {
    const ordered = inGroupOrder(invoices, "customer");
    expect(runsOf(ordered, "customer").map((r) => [r.key, r.start, r.rows.length])).toEqual([["Ada", 0, 2], ["Grace", 2, 2], ["", 4, 1]]);
    const cols = [{ key: "amount", total: "sum" }];
    expect(wholesOf(invoices, "customer", cols)).toEqual({
      Ada: { count: 2, totals: { amount: 400 } },
      Grace: { count: 2, totals: { amount: 60 } },
      "": { count: 1, totals: { amount: 5 } },
    });
    const page = ordered.slice(0, 3);
    const groups = groupsOf(page, "customer", { cols, wholes: { Ada: { count: 2, totals: { amount: 400 } } } });
    expect(groups.map((g) => [g.key, g.count, g.totals.amount, g.partial])).toEqual([["Ada", 2, 400, false], ["Grace", 1, 20, true]]);
  });

  it("a view keeps its grouping; the list without one is changed from it", () => {
    expect(viewOf("By customer", { group: "customer" })).toEqual({ name: "By customer", group: "customer" });
    expect(queryOf({ name: "x", group: "status" }, { page: 3 }).group).toBe("status");
    expect("group" in queryOf({ name: "x" }, { group: "status" })).toBe(false);
    expect(queryOf({ name: "x" }, {}, { group: "customer" }).group).toBe("customer");
    expect(matches({ name: "x", group: "status" }, { group: "status" })).toBe(true);
    expect(matches({ name: "x", group: "status" }, {})).toBe(false);
  });
});

describe("a grouped Table", () => {
  it("each group under its header: the name, the count and the column's subtotal; none last", () => {
    render(Table, { rows: invoices, columns, group: "customer" });
    expect(heads()).toEqual(["Ada 2 rows 400", "Grace 2 rows 60", "(None) 1 row 5"]);
    expect(numbers()).toEqual(["2041", "2043", "2042", "2045", "2044"]);
    // A row group each, its header a rowgroup header with a button that folds it.
    expect(document.querySelectorAll("tbody.group")).toHaveLength(3);
    expect(screen.getByRole("button", { name: "Ada" }).getAttribute("aria-expanded")).toBe("true");
    expect(document.querySelector("tr.group-head th").getAttribute("scope")).toBe("rowgroup");
    // The foot is every row's, as before.
    expect(document.querySelector("tfoot").textContent).toContain("465");
  });

  it("a group cut by the page says its whole; the CSV is the rows, as grouped, without subtotals", async () => {
    const { component } = render(Table, { rows: invoices, columns, group: "customer", perPage: 3, label: "Invoices" });
    expect(heads()).toEqual(["Ada 2 rows 400", "Grace 2 rows 60"]);
    expect(numbers()).toEqual(["2041", "2043", "2042"]);
    expect(component.csv().trim().split("\r\n").slice(2, 7).map((l) => l.split(",")[0])).toEqual(["2041", "2043", "2042", "2045", "2044"]);
  });

  it("a live page: its groups from the server, else the page's own, said as this page", async () => {
    const page = { data: invoices.slice(0, 2), total: 9, per_page: 2, current_page: 1, last_page: 5 };
    const { rerender } = render(Table, { page: { ...page, groups: { Ada: { count: 7, totals: { amount: 1234 } } } }, columns, group: "customer" });
    await tick();
    expect(heads()).toEqual(["Ada 7 rows 1234", "Grace 1 row (this page) 20"]);
    await rerender({ page });
    await tick();
    expect(heads()[0]).toBe("Ada 1 row (this page) 100");
  });

  it("a header folds its group, Alt every group, and the keys fold and unfold; kept with persist", async () => {
    render(Table, { rows: invoices, columns, group: "customer", persist: "invoices" });
    await settle();
    await fireEvent.click(screen.getByRole("button", { name: "Ada" }));
    expect(numbers()).toEqual(["2042", "2045", "2044"]);
    expect(screen.getByRole("button", { name: "Ada" }).getAttribute("aria-expanded")).toBe("false");
    await settle();
    expect(store.set).toHaveBeenLastCalledWith("elyra-ui.table.invoices.groups", { customer: ["Ada"] });
    await fireEvent.click(screen.getByRole("button", { name: "Grace" }), { altKey: true });
    expect(numbers()).toEqual([]);
    const ada = screen.getByRole("button", { name: "Ada" });
    ada.focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(numbers()).toEqual(["2041", "2043"]);
    await userEvent.keyboard("{ArrowLeft}");
    expect(numbers()).toEqual([]);
  });

  it("the folds come back from the store", async () => {
    await store.set("elyra-ui.table.invoices.groups", { customer: ["Grace"] });
    render(Table, { rows: invoices, columns, group: "customer", persist: "invoices" });
    await settle();
    await tick();
    expect(numbers()).toEqual(["2041", "2043", "2044"]);
  });

  it("↑/↓ go through the headers and the rows; ← on a row goes to its header", async () => {
    render(TableFixture, { rows: invoices, columns, group: "customer", onopen: () => {} });
    screen.getByRole("button", { name: "Ada" }).focus();
    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement.dataset.row).toBe("0");
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Grace" }));
    await userEvent.keyboard("{ArrowDown}{ArrowLeft}");
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Grace" }));
  });

  it("with select, a group's checkbox selects its rows", async () => {
    render(Table, { rows: invoices, columns, group: "customer", select: true });
    await fireEvent.click(screen.getByRole("checkbox", { name: "Select Grace" }));
    expect([...document.querySelectorAll("tr.selected")].map((tr) => tr.dataset.row)).toEqual(["2", "3"]);
  });

  it("groupable: a header's menu groups by it, and Don't group; the user's grouping is in query", async () => {
    render(TableFixture, { rows: invoices, columns, groupable: ["customer", "status"] });
    expect(heads()).toEqual([]);
    const status = screen.getByRole("columnheader", { name: "Status" });
    await fireEvent.contextMenu(status);
    expect(menus.at(-1).items.map((i) => i.label)).toEqual(["Group by Status"]);
    await menus.at(-1).items[0].action();
    await tick();
    expect(JSON.parse(screen.getByTestId("query").textContent)).toMatchObject({ group: "status", page: 1 });
    expect(heads()).toEqual(["open 3 rows 145", "paid 2 rows 320"]);
    expect(document.querySelector(".said").textContent).toBe("Grouped by Status");
    // A column that isn't groupable has none; the grouped one has Don't group.
    await fireEvent.contextMenu(screen.getByRole("columnheader", { name: "Number" }));
    expect(menus.at(-1)?.items.map((i) => i.label)).not.toContain("Group by Number");
    await fireEvent.contextMenu(status);
    expect(menus.at(-1).items.map((i) => i.label)).toEqual(["Don't group"]);
    await menus.at(-1).items[0].action();
    await tick();
    expect(heads()).toEqual([]);
  });

  it("Shift+F10 on a header opens its menu", async () => {
    render(Table, { rows: invoices, columns, groupable: true });
    const header = within(screen.getByRole("columnheader", { name: "Customer" }));
    expect(header).toBeTruthy();
    screen.getByRole("columnheader", { name: "Customer" }).dispatchEvent(new KeyboardEvent("keydown", { key: "F10", shiftKey: true, bubbles: true }));
    await tick();
    expect(menus.at(-1).items.map((i) => i.label)).toEqual(["Group by Customer"]);
  });

  it("without grouping, the body is one row group, as before", () => {
    render(Table, { rows: invoices, columns });
    expect(document.querySelectorAll("tbody")).toHaveLength(1);
    expect(heads()).toEqual([]);
  });
});
