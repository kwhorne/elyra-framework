/** Table: a value for the selected rows (RFC 0080). One column set for every row selected. */
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Table from "./Table.svelte";
import EditTableFixture from "./test/EditTableFixture.svelte";
import { confirm, toast } from "./test/runtime.js";
import { EVERY_PAGE } from "./internal/every.js";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const INVOICES = [
  { id: 1, customer: "Ada", status: "open", amount: 100, due: "2026-12-01", sent: false, note: "" },
  { id: 2, customer: "Grace", status: "paid", amount: 250, due: "2026-12-05", sent: true, note: "Paid early" },
  { id: 3, customer: "Kristen", status: "open", amount: 40, due: null, sent: false, note: null },
];
const IDS = { Ada: 1, Grace: 2, Kristen: 3 };
const cell = (customer, key) => document.querySelector(`tbody tr[data-key="${IDS[customer] ?? customer}"] td[data-col="${key}"]`);
const rowsNow = () => JSON.parse(screen.getByTestId("rows").textContent);
const said = () => document.querySelector(".said").textContent;
const pick = (name) => userEvent.click(screen.getByRole("checkbox", { name: `Select ${name}` }));
const mount = (props = {}) => render(EditTableFixture, { rows: INVOICES, oneditrow: vi.fn(async () => {}), select: true, ...props });
const setMenu = () => screen.queryByRole("button", { name: "Set" });
async function openSet(label) {
  await userEvent.click(setMenu());
  await userEvent.click(screen.getByRole("menuitem", { name: label }));
  return screen.getByRole("group", { name: `Set ${label}` });
}
async function focus(customer, col) {
  cell(customer, col).focus();
  await tick();
}

describe("Set in the selection bar", () => {
  it("is there with a selection; its columns are the editable ones a selected row may change, hidden ones too", async () => {
    mount({
      editable: (row) => row.id !== 2,
      columns: ["customer", { key: "amount", edit: "number" }, { key: "note", edit: "text", hidden: true }, { key: "due" }],
    });
    expect(setMenu()).toBeNull();
    await pick("Ada");
    await userEvent.click(setMenu());
    expect(screen.getAllByRole("menuitem").map((m) => m.textContent.trim())).toEqual(["Amount", "Note"]);
  });

  it("isn't offered for a column no selected row may change", async () => {
    mount({ editable: (row) => row.id !== 2 });
    await pick("Grace");
    expect(setMenu()).toBeNull();
  });

  it("an option for the selected rows on the page: written at once, a row at a time, the selection kept", async () => {
    const oneditrow = vi.fn(async () => {});
    mount({ oneditrow });
    await pick("Ada");
    await pick("Kristen");
    const panel = await openSet("Status");
    await userEvent.selectOptions(within(panel).getByRole("combobox", { name: "Status" }), "paid");
    await userEvent.click(within(panel).getByRole("button", { name: "Set for 2 rows" }));
    await settle();
    expect(confirm).not.toHaveBeenCalled();
    expect(oneditrow.mock.calls.map((c) => [c[0].id, c[1]])).toEqual([
      [1, { status: "paid" }],
      [3, { status: "paid" }],
    ]);
    expect(rowsNow().map((r) => r.status)).toEqual(["paid", "paid", "paid"]);
    expect(said()).toBe("Set Status for 2 rows.");
    expect(screen.queryByRole("group", { name: "Set Status" })).toBeNull();
    expect(screen.getByRole("checkbox", { name: "Select Ada" }).checked).toBe(true);
  });

  it("a value that doesn't read is said under the editor, and nothing is written; Esc closes it", async () => {
    const oneditrow = vi.fn(async () => {});
    mount({ oneditrow });
    await pick("Ada");
    const panel = await openSet("Amount");
    const input = within(panel).getByRole("textbox", { name: "Amount" });
    await userEvent.type(input, "lots{Enter}");
    expect(within(panel).getByRole("alert").textContent).toBe("Not a number");
    expect(input.getAttribute("aria-invalid")).toBe("true");
    expect(oneditrow).not.toHaveBeenCalled();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("group", { name: "Set Amount" })).toBeNull();
  });

  it("a boolean is its checkbox; rows that can't change are left and said", async () => {
    const oneditrow = vi.fn(async () => {});
    mount({ oneditrow, editable: (row) => row.id !== 2, selected: [1, 2, 3] });
    const panel = await openSet("Sent");
    await userEvent.click(within(panel).getByRole("button", { name: "Set for 3 rows" }));
    await settle();
    expect(oneditrow.mock.calls.map((c) => [c[0].id, c[1]])).toEqual([
      [1, { sent: true }],
      [3, { sent: true }],
    ]);
    expect(said()).toBe("Set Sent for 2 rows. 1 can't be changed.");
  });
});

describe("past the page", () => {
  const MANY = Array.from({ length: 12 }, (_, i) => ({ id: i + 1, customer: `C${i + 1}`, amount: 10 }));
  const columns = ["customer", { key: "amount", edit: "number", total: "sum" }];

  it("the user confirms first, told how many aren't on the page; no, and nothing is written", async () => {
    const oneditrow = vi.fn(async () => {});
    render(EditTableFixture, { rows: MANY, columns, oneditrow, select: true, perPage: 5, selected: [1, 2, 8, 9] });
    confirm.mockResolvedValueOnce(false);
    const panel = await openSet("Amount");
    await userEvent.type(within(panel).getByRole("textbox", { name: "Amount" }), "50");
    await userEvent.click(within(panel).getByRole("button", { name: "Set for 4 rows" }));
    await settle();
    expect(confirm).toHaveBeenLastCalledWith("Set Amount to 50 for 4 rows? 2 of them aren't on this page.", { confirmLabel: "Set", cancelLabel: "Cancel" });
    expect(oneditrow).not.toHaveBeenCalled();
    // Yes: every one, and ⌘Z takes them all back, the rows off the page too.
    await userEvent.click(within(panel).getByRole("button", { name: "Set for 4 rows" }));
    await settle();
    expect(rowsNow().filter((r) => r.amount === 50).map((r) => r.id)).toEqual([1, 2, 8, 9]);
    await focus("1", "amount");
    fireEvent.keyDown(document.activeElement, { key: "z", metaKey: true });
    await settle();
    expect(rowsNow().every((r) => r.amount === 10)).toBe(true);
    expect(said()).toBe("Undid 4 cells.");
  });

  it("every match of a paged list: its fetched rows written, kept with their new value, and undone", async () => {
    const list = Array.from({ length: 60 }, (_, i) => ({ id: i + 1, name: `Customer ${i + 1}`, credit: 10 }));
    const every = vi.fn(async (q) => {
      const per = Math.min(q.per_page ?? 25, EVERY_PAGE);
      return { data: list.slice((q.page - 1) * per, q.page * per), total: list.length, per_page: per, current_page: q.page, last_page: Math.ceil(list.length / per) };
    });
    const oneditrow = vi.fn(async () => {});
    const { component } = render(Table, {
      page: { data: list.slice(0, 25), total: 60, per_page: 25, current_page: 1, last_page: 3 },
      every,
      oneditrow,
      select: true,
      columns: ["name", { key: "credit", align: "end", edit: "number" }],
      label: "Customers",
    });
    await userEvent.click(screen.getByRole("checkbox", { name: "Select all on this page" }));
    await userEvent.click(screen.getByRole("button", { name: "Select all 60 that match" }));
    await settle();
    const panel = await openSet("Credit");
    await userEvent.type(within(panel).getByRole("textbox", { name: "Credit" }), "75{Enter}");
    await settle();
    expect(confirm).toHaveBeenLastCalledWith("Set Credit to 75 for 60 rows? 35 of them aren't on this page.", expect.anything());
    expect(oneditrow).toHaveBeenCalledTimes(60);
    expect(component.selectedRows().every((r) => r.credit === 75)).toBe(true);
    expect(toast).toHaveBeenLastCalledWith("Set Credit for 60 rows.", { variant: "success" });
    oneditrow.mockClear();
    await component.undo();
    await settle();
    expect(oneditrow).toHaveBeenCalledTimes(60);
    expect(oneditrow.mock.calls.every((c) => c[1].credit === 10)).toBe(true);
  });
});

describe("keys the table never had", () => {
  it("over a live page, selected keys it has no row for are left and said", async () => {
    const oneditrow = vi.fn(async () => {});
    render(Table, {
      page: { data: INVOICES, total: 3, per_page: 25, current_page: 1, last_page: 1 },
      oneditrow,
      select: true,
      selected: [1, 2, 999],
      columns: ["customer", { key: "amount", edit: "number" }],
      label: "Invoices",
    });
    const panel = await openSet("Amount");
    await userEvent.type(within(panel).getByRole("textbox", { name: "Amount" }), "5{Enter}");
    await settle();
    expect(oneditrow).toHaveBeenCalledTimes(2);
    expect(said()).toBe("Set Amount for 2 rows. 1 selected row isn't loaded.");
  });
});

describe("from a cell", () => {
  it("⌘Enter in the editor of a selected row: the value for every selected row", async () => {
    const oneditrow = vi.fn(async () => {});
    mount({ oneditrow });
    await pick("Ada");
    await pick("Grace");
    await focus("Ada", "note");
    fireEvent.keyDown(document.activeElement, { key: "Enter" });
    await settle();
    const input = document.querySelector(".cell-editor");
    await fireEvent.input(input, { target: { value: "Call" } });
    await fireEvent.keyDown(input, { key: "Enter", metaKey: true });
    await settle();
    expect(rowsNow().map((r) => r.note)).toEqual(["Call", "Call", null]);
    expect(said()).toBe("Set Note for 2 rows.");
  });

  it("on a row that isn't selected, ⌘Enter is Enter", async () => {
    const oneditrow = vi.fn(async () => {});
    mount({ oneditrow });
    await pick("Ada");
    await pick("Grace");
    await focus("Kristen", "note");
    fireEvent.keyDown(document.activeElement, { key: "Enter" });
    await settle();
    const input = document.querySelector(".cell-editor");
    await fireEvent.input(input, { target: { value: "Solo" } });
    await fireEvent.keyDown(input, { key: "Enter", ctrlKey: true });
    await settle();
    expect(rowsNow().map((r) => r.note)).toEqual(["", "Paid early", "Solo"]);
  });

  it("⌘Enter or ⌘Space on a selected row's boolean: its new value for every selected row", async () => {
    mount();
    await pick("Ada");
    await pick("Kristen");
    await focus("Ada", "sent");
    fireEvent.keyDown(document.activeElement, { key: " ", ctrlKey: true });
    await settle();
    expect(rowsNow().map((r) => r.sent)).toEqual([true, true, true]);
    await focus("Ada", "sent");
    fireEvent.keyDown(document.activeElement, { key: "Enter", metaKey: true });
    await settle();
    expect(rowsNow().map((r) => r.sent)).toEqual([false, true, false]);
  });
});
