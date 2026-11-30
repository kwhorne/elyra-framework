/** Table: a related record in a cell (RFC 0082). Shown by its name, picked by searching. */
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Table from "./Table.svelte";
import EditTableFixture from "./test/EditTableFixture.svelte";
import { clipboard, toast } from "./test/runtime.js";
import { findNames, lookUp, refOf } from "./internal/refs.js";

const settle = async (ms = 0) => {
  if (ms) await new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const CUSTOMERS = [
  { id: 1, name: "Acme Ltd" },
  { id: 2, name: "Globex" },
  { id: 3, name: "Initech" },
  { id: 4, name: "Acme Ltd" },
];
function backend() {
  const find = vi.fn(async (id) => {
    const c = CUSTOMERS.find((x) => x.id === id);
    if (!c) throw new Error("not found");
    return c;
  });
  const search = vi.fn(async (term) => ({ data: CUSTOMERS.filter((c) => c.name.toLowerCase().includes(String(term).toLowerCase())) }));
  return { find, search };
}
const INVOICES = [
  { id: 10, number: "A-1", customer_id: 2 },
  { id: 11, number: "A-2", customer_id: 3 },
  { id: 12, number: "A-3", customer_id: 2 },
  { id: 13, number: "A-4", customer_id: 99 },
];
const columnsOf = (b, more = {}) => ["number", { key: "customer_id", label: "Customer", ref: { search: b.search, find: b.find }, edit: "ref", ...more }];
const cell = (id, col) => document.querySelector(`tbody tr[data-key="${id}"] td[data-col="${col}"]`);
/** The body's rows, each its cells' text joined by "|". */
const lines = () => [...document.querySelectorAll("tbody tr")].map((tr) => [...tr.querySelectorAll("td")].map((td) => td.textContent.trim()).join("|"));
const rowsNow = () => JSON.parse(screen.getByTestId("rows").textContent);
async function key(k, more = {}) {
  fireEvent.keyDown(document.activeElement, { key: k, ...more });
  await settle();
}

describe("refs.js", () => {
  it("a column's ref, with its defaults", () => {
    const search = () => [];
    expect(refOf({ ref: { search } })).toMatchObject({ search, value: "id", label: "name" });
    expect(refOf({ ref: {} })).toBeNull();
    expect(refOf({})).toBeNull();
  });

  it("names found six at a time, a key not found is null; findMany when there is one", async () => {
    const b = backend();
    const names = await findNames(refOf({ ref: b }), [1, 2, 99]);
    expect([...names]).toEqual([["1", "Acme Ltd"], ["2", "Globex"], ["99", null]]);
    const findMany = vi.fn(async (ids) => CUSTOMERS.filter((c) => ids.includes(c.id)));
    const many = await findNames(refOf({ ref: { ...b, findMany } }), [2, 3]);
    expect(findMany).toHaveBeenCalledWith([2, 3]);
    expect(b.find).toHaveBeenCalledTimes(3);
    expect(many.get("3")).toBe("Initech");
  });

  it("a name looked up: the one exact match, else a key, else none or many", async () => {
    const ref = refOf({ ref: backend() });
    expect(await lookUp(ref, " globex ")).toEqual({ value: 2, name: "Globex" });
    expect(await lookUp(ref, "Acme Ltd")).toEqual({ many: true });
    expect(await lookUp(ref, "Glob")).toEqual({ none: true });
    expect(await lookUp(ref, "3")).toEqual({ value: 3, name: "Initech" });
    expect(await lookUp(ref, "")).toEqual({ value: null, name: null });
  });
});

describe("shown by name", () => {
  it("each key's name found once; a key not found stays shown as it is", async () => {
    const b = backend();
    render(Table, { rows: INVOICES, columns: columnsOf(b), label: "Invoices" });
    await settle();
    expect(cell(10, "customer_id")).toBeNull(); // not a grid without a write
    expect(lines()).toEqual(["A-1|Globex", "A-2|Initech", "A-3|Globex", "A-4|99"]);
    expect(b.find.mock.calls.map((c) => c[0]).sort()).toEqual([2, 3, 99]);
  });

  it("the search and the sort are by name, Copy has the name, and a format still wins", async () => {
    const b = backend();
    const { rerender } = render(Table, { rows: INVOICES, columns: columnsOf(b, { sortable: true }), label: "Invoices", query: { search: "initech" } });
    await settle();
    expect(lines()).toEqual(["A-2|Initech"]);
    await rerender({ rows: INVOICES, columns: columnsOf(b, { sortable: true }), label: "Invoices", query: { sort: "customer_id", direction: "asc" } });
    await settle();
    expect(lines()).toEqual(["A-4|99", "A-1|Globex", "A-3|Globex", "A-2|Initech"]);
    await rerender({ rows: INVOICES, columns: columnsOf(b, { format: (v) => `#${v}` }), label: "Invoices" });
    await settle();
    expect(lines()[0]).toBe("A-1|#2");
  });

  it("copied by name", async () => {
    const b = backend();
    render(EditTableFixture, { rows: INVOICES, columns: columnsOf(b), oneditrow: vi.fn(async () => {}) });
    await settle();
    cell(10, "customer_id").focus();
    await key("c", { metaKey: true });
    expect(clipboard.writeText).toHaveBeenLastCalledWith("A-1\tGlobex\n");
  });
});

describe("edited", () => {
  it("Enter opens a search; a pick writes the key, and the name shows at once", async () => {
    const b = backend();
    const oneditrow = vi.fn(async () => {});
    render(EditTableFixture, { rows: INVOICES, columns: columnsOf(b), oneditrow });
    await settle();
    cell(10, "customer_id").focus();
    await key("Enter");
    const input = screen.getByRole("combobox", { name: "Customer of A-1" });
    expect(input.value).toBe("Globex");
    await userEvent.clear(input);
    await userEvent.type(input, "ini");
    await settle(260);
    expect(b.search).toHaveBeenCalled();
    await userEvent.click(screen.getByRole("option", { name: "Initech" }));
    await settle();
    expect(oneditrow).toHaveBeenCalledWith(expect.objectContaining({ id: 10 }), { customer_id: 3 });
    expect(rowsNow()[0].customer_id).toBe(3);
    expect(cell(10, "customer_id").textContent.trim()).toBe("Initech");
  });

  it("Esc leaves it as it was", async () => {
    const b = backend();
    const oneditrow = vi.fn(async () => {});
    render(EditTableFixture, { rows: INVOICES, columns: columnsOf(b), oneditrow });
    await settle();
    cell(10, "customer_id").focus();
    await key("Enter");
    await fireEvent.keyDown(screen.getByRole("combobox"), { key: "Escape" });
    await settle();
    expect(screen.queryByRole("combobox")).toBeNull();
    expect(oneditrow).not.toHaveBeenCalled();
  });
});

describe("pasted", () => {
  const paste = (text) => fireEvent.paste(document.activeElement, { clipboardData: { getData: () => text } });

  it("names found by search, each once; written as keys", async () => {
    const b = backend();
    const oneditrow = vi.fn(async () => {});
    render(EditTableFixture, { rows: INVOICES, columns: columnsOf(b), oneditrow });
    await settle();
    cell(10, "customer_id").focus();
    await tick();
    paste("Initech\ninitech\n1");
    await settle();
    // A-2 is Initech already; "1" is a key.
    expect(oneditrow.mock.calls.map((c) => [c[0].id, c[1]])).toEqual([
      [10, { customer_id: 3 }],
      [12, { customer_id: 1 }],
    ]);
    // Each text searched once.
    expect(b.search.mock.calls.map((c) => c[0]).sort()).toEqual(["1", "Initech", "initech"]);
  });

  it("a name not found, or found twice, writes nothing, and says which", async () => {
    const b = backend();
    const oneditrow = vi.fn(async () => {});
    render(EditTableFixture, { rows: INVOICES, columns: columnsOf(b), oneditrow });
    await settle();
    cell(10, "customer_id").focus();
    await tick();
    paste("Globex\nAcme Ltd");
    await settle();
    expect(oneditrow).not.toHaveBeenCalled();
    expect(toast).toHaveBeenLastCalledWith("Nothing pasted. A-2, Customer: more than one Acme Ltd found.", { variant: "danger" });
    expect(document.activeElement).toBe(cell(11, "customer_id"));
    // The cursor went to A-2: pasted there.
    paste("Umbrella");
    await settle();
    expect(toast).toHaveBeenLastCalledWith("Nothing pasted. A-2, Customer: no Umbrella found.", { variant: "danger" });
  });

  it("on the new row, a line's name is looked up too", async () => {
    const b = backend();
    const oncreate = vi.fn(async () => undefined);
    render(EditTableFixture, {
      rows: INVOICES,
      columns: [{ key: "number", create: "text" }, { key: "customer_id", label: "Customer", ref: { search: b.search, find: b.find }, edit: "ref" }],
      oneditrow: vi.fn(async () => {}),
      oncreate,
    });
    await settle();
    document.querySelector('tr.new-row td[data-col="number"]').focus();
    await tick();
    paste("A-9\tGlobex");
    await settle();
    expect(oncreate).toHaveBeenCalledWith({ number: "A-9", customer_id: 2 });
  });
});

describe("Set on the selection", () => {
  it("the panel's editor is the search, and the key is set", async () => {
    const b = backend();
    const oneditrow = vi.fn(async () => {});
    render(EditTableFixture, { rows: INVOICES, columns: columnsOf(b), oneditrow, select: true, selected: [10, 11] });
    await settle();
    await userEvent.click(screen.getByRole("button", { name: "Set" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Customer" }));
    const panel = screen.getByRole("group", { name: "Set Customer" });
    await userEvent.type(within(panel).getByRole("combobox", { name: "Customer" }), "glob");
    await settle(260);
    await userEvent.click(screen.getByRole("option", { name: "Globex" }));
    await userEvent.click(within(panel).getByRole("button", { name: "Set for 2 rows" }));
    await settle();
    expect(oneditrow.mock.calls.map((c) => [c[0].id, c[1]])).toEqual([[11, { customer_id: 2 }]]);
  });
});
