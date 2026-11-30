/** Table: many cells at once (RFC 0079). A range, a block pasted, filled down, and undone. */
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/svelte";
import { tick } from "svelte";
import Table from "./Table.svelte";
import EditTableFixture from "./test/EditTableFixture.svelte";
import { clipboard, toast } from "./test/runtime.js";
import { blockOf, numberOf, pastedValue, placed } from "./internal/edit.js";
import { HISTORY, undoing, withStep } from "./internal/history.js";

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
const cell = (customer, key) => {
  const tr = document.querySelector(`tbody tr[data-key="${IDS[customer] ?? customer}"]`);
  return [...tr.querySelectorAll("td[data-col]")].find((td) => td.dataset.col === key);
};
const rowsNow = () => JSON.parse(screen.getByTestId("rows").textContent);
const said = () => document.querySelector(".said").textContent;
/** A key on the focused cell, and the focus moved where it goes. */
async function key(k, more = {}) {
  fireEvent.keyDown(document.activeElement, { key: k, ...more });
  await settle();
}
const paste = (text) => fireEvent.paste(document.activeElement, { clipboardData: { getData: () => text } });
const mount = (props = {}) => render(EditTableFixture, { rows: INVOICES, oneditrow: vi.fn(async () => {}), ...props });
async function focus(customer, col) {
  cell(customer, col).focus();
  await tick();
}
/** Writes the test lets go, one by one. */
function held() {
  const waiting = [];
  const fn = vi.fn(() => new Promise((resolve, reject) => waiting.push({ resolve, reject })));
  return { fn, waiting, releaseAll: () => waiting.splice(0).forEach((w) => w.resolve()) };
}

describe("edit.js and history.js", () => {
  it("a block from the clipboard: tabs, lines, quotes", () => {
    expect(blockOf("a\tb\n1\t2\n")).toEqual([["a", "b"], ["1", "2"]]);
    expect(blockOf("a\r\nb\r\n")).toEqual([["a"], ["b"]]);
    expect(blockOf('"two\nlines"\tz')).toEqual([["two\nlines", "z"]]);
    expect(blockOf('"say ""hi"""')).toEqual([['say "hi"']]);
    expect(blockOf("a\t\tc")).toEqual([["a", "", "c"]]);
    expect(blockOf("")).toEqual([]);
  });

  it("where a block goes: from a cell, one value over a range, a block repeated, what doesn't fit", () => {
    expect(placed([["x", "y"]], { r: 0, c: 1 }, null, 3, 3).cells).toEqual([
      { r: 0, c: 1, text: "x" },
      { r: 0, c: 2, text: "y" },
    ]);
    expect(placed([["x"]], { r: 0, c: 0 }, { r0: 0, c0: 0, r1: 1, c1: 1 }, 5, 5).cells).toHaveLength(4);
    expect(placed([["a"], ["b"]], { r: 0, c: 0 }, { r0: 0, c0: 0, r1: 3, c1: 0 }, 5, 5).cells.map((c) => c.text)).toEqual(["a", "b", "a", "b"]);
    // A block the range doesn't hold a whole number of times goes as it is.
    expect(placed([["a"], ["b"]], { r: 0, c: 0 }, { r0: 0, c0: 0, r1: 2, c1: 0 }, 5, 5).cells).toHaveLength(2);
    expect(placed([["a"], ["b"], ["c"]], { r: 1, c: 0 }, null, 2, 1)).toEqual({ cells: [{ r: 1, c: 0, text: "a" }], overflow: 2 });
  });

  it("a pasted value, read by its column's kind", () => {
    const status = { edit: { options: [["open", "Open"], ["paid", "Paid"]] } };
    expect(pastedValue("options", "Paid", status)).toBe("paid");
    expect(pastedValue("options", "open", status)).toBe("open");
    expect(pastedValue("options", "lost", status)).toBeUndefined();
    expect(pastedValue("boolean", "ja")).toBe(true);
    expect(pastedValue("boolean", "No")).toBe(false);
    expect(pastedValue("boolean", "")).toBe(false);
    expect(pastedValue("boolean", "maybe")).toBeUndefined();
    expect(pastedValue("boolean", "Oui", null, { yes: ["oui"] })).toBe(true);
    expect(pastedValue("number", "1,234.50")).toBe(1234.5);
    expect(pastedValue("date", "2026-12-05T10:00:00")).toBe("2026-12-05");
    expect(pastedValue("text", "  x ")).toBe("x");
    expect(numberOf("1.234,5")).toBe(1234.5);
    expect(numberOf("1.234.567")).toBe(1234567);
    expect(numberOf("−12")).toBe(-12);
    expect(numberOf("12 kr")).toBeUndefined();
  });

  it("undoing a step: the cells still as it left them; the history keeps the last 50", () => {
    const step = { cells: [{ row: "1", col: "a", before: 1, after: 2 }, { row: "2", col: "a", before: 1, after: 2 }, { row: "9", col: "a", before: 1, after: 2 }] };
    const now = (row) => (row === "1" ? { value: 2 } : row === "2" ? { value: 5 } : null);
    expect(undoing(step, now, (a, b) => a === b)).toEqual({ back: [{ row: "1", col: "a", value: 1 }], left: 2 });
    let list = [];
    for (let i = 0; i < 60; i++) list = withStep(list, i);
    expect(list).toHaveLength(HISTORY);
    expect(list[0]).toBe(10);
  });
});

describe("a range", () => {
  it("Shift and the arrows mark one; it's said; a move without Shift ends it, and so does Esc", async () => {
    mount();
    await focus("Ada", "status");
    await key("ArrowDown", { shiftKey: true });
    await settle();
    await key("ArrowRight", { shiftKey: true });
    await settle();
    const marked = [...document.querySelectorAll('td[aria-selected="true"]')].map((td) => `${td.closest("tr").dataset.key}:${td.dataset.col}`);
    expect(marked).toEqual(["1:status", "1:amount", "2:status", "2:amount"]);
    expect(said()).toBe("4 cells selected (2 × 2)");
    await key("ArrowDown");
    await settle();
    expect(document.querySelectorAll('td[aria-selected="true"]')).toHaveLength(0);
    await key("ArrowUp", { shiftKey: true });
    await settle();
    expect(document.querySelectorAll('td[aria-selected="true"]')).toHaveLength(2);
    await key("Escape");
    await settle();
    expect(document.querySelectorAll('td[aria-selected="true"]')).toHaveLength(0);
  });

  it("a Shift-click marks one from the cursor, and doesn't open the row", async () => {
    const onrowclick = vi.fn();
    mount({ onrowclick });
    await focus("Ada", "amount");
    await fireEvent.click(cell("Kristen", "note"), { shiftKey: true });
    await settle();
    expect(document.querySelectorAll('td[aria-selected="true"]')).toHaveLength(3 * 4);
    expect(onrowclick).not.toHaveBeenCalled();
  });

  it("⌘C copies its cells; Delete empties the ones that may be, a row's in one write", async () => {
    const oneditrow = vi.fn(async () => {});
    mount({ oneditrow });
    await focus("Ada", "amount");
    await key("ArrowDown", { shiftKey: true });
    await key("ArrowRight", { shiftKey: true });
    await key("ArrowRight", { shiftKey: true });
    await settle();
    await key("c", { metaKey: true });
    await settle();
    expect(clipboard.writeText).toHaveBeenLastCalledWith("100\t2026-12-01\tfalse\n250\t2026-12-05\ttrue\n");
    await key("Delete");
    await settle();
    // `sent` is a boolean: it can't be empty.
    expect(oneditrow).toHaveBeenCalledTimes(2);
    expect(oneditrow.mock.calls[0][1]).toEqual({ amount: null, due: null });
    expect(oneditrow.mock.calls[1][1]).toEqual({ amount: null, due: null });
    expect(said()).toBe("Emptied 4 cells. 2 can't be changed.");
  });
});

describe("paste", () => {
  it("a block from a spreadsheet goes right and down from the cursor, each value its column's", async () => {
    const oneditrow = vi.fn(async () => {});
    mount({ oneditrow });
    await focus("Ada", "status");
    paste("Paid\t1 200,50\t2027-01-02\nOpen\t300\t\n");
    await settle();
    expect(oneditrow).toHaveBeenCalledTimes(2);
    expect(oneditrow.mock.calls[0][1]).toEqual({ status: "paid", amount: 1200.5, due: "2027-01-02" });
    // An option by its label, and an empty cell empties.
    expect(oneditrow.mock.calls[1][1]).toEqual({ status: "open", amount: 300, due: null });
    expect(rowsNow()[0]).toMatchObject({ status: "paid", amount: 1200.5, due: "2027-01-02" });
  });

  it("a value that doesn't read writes nothing: the cursor goes to it, and it's said", async () => {
    const oneditrow = vi.fn(async () => {});
    mount({ oneditrow });
    await focus("Ada", "amount");
    paste("10\nlots\n30");
    await settle();
    expect(oneditrow).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(cell("Grace", "amount"));
    expect(toast).toHaveBeenLastCalledWith("Nothing pasted. Grace, Amount: Not a number.", { variant: "danger" });
  });

  it("one value over a range fills it; cells that can't change are left and said", async () => {
    const oneditrow = vi.fn(async () => {});
    mount({ oneditrow, editable: (row) => row.id !== 2 });
    await focus("Ada", "note");
    await key("ArrowDown", { shiftKey: true });
    await key("ArrowDown", { shiftKey: true });
    await settle();
    paste("Call them\n");
    await settle();
    expect(oneditrow.mock.calls.map((c) => [c[0].id, c[1]])).toEqual([
      [1, { note: "Call them" }],
      [3, { note: "Call them" }],
    ]);
    expect(said()).toBe("Pasted 2 cells. 1 can't be changed.");
  });

  it("lines past the last row aren't made, and it's said", async () => {
    mount();
    await focus("Grace", "amount");
    paste("1\n2\n3\n4\n");
    await settle();
    expect(rowsNow().map((r) => r.amount)).toEqual([100, 1, 2]);
    expect(said()).toBe("Pasted 2 cells. 2 rows didn't fit.");
  });

  it("in a cell's editor, a paste is the input's", async () => {
    const oneditrow = vi.fn(async () => {});
    mount({ oneditrow });
    await focus("Ada", "note");
    await key("Enter");
    await settle();
    paste("a\tb");
    await settle();
    expect(oneditrow).not.toHaveBeenCalled();
  });

  it("⌘V where the webview sends no paste event reads the shell's clipboard", async () => {
    clipboard.readText.mockResolvedValue("77");
    mount();
    await focus("Ada", "amount");
    await key("v", { metaKey: true });
    await new Promise((r) => setTimeout(r, 150));
    await settle();
    expect(rowsNow()[0].amount).toBe(77);
  });
});

describe("fill down", () => {
  it("⌘D gives a range's rows its top row's values; on one cell, the cell above's", async () => {
    const oneditrow = vi.fn(async () => {});
    mount({ oneditrow });
    await focus("Ada", "status");
    await key("ArrowDown", { shiftKey: true });
    await key("ArrowDown", { shiftKey: true });
    await key("ArrowRight", { shiftKey: true });
    await settle();
    await key("d", { metaKey: true });
    await settle();
    // Grace's status and amount, Kristen's amount: Kristen's status is already "open".
    expect(oneditrow.mock.calls.map((c) => [c[0].id, c[1]])).toEqual([
      [2, { status: "open", amount: 100 }],
      [3, { amount: 100 }],
    ]);
    await key("Escape");
    await focus("Kristen", "due");
    await key("d", { ctrlKey: true });
    await settle();
    expect(rowsNow()[2].due).toBe("2026-12-05");
  });
});

describe("the write of many", () => {
  it("with only onedit: a cell at a time per row, each given the values before it", async () => {
    const onedit = vi.fn(async () => {});
    render(EditTableFixture, { rows: INVOICES, onedit });
    await focus("Ada", "amount");
    paste("5\t2027-02-02");
    await settle();
    expect(onedit.mock.calls.map((c) => [c[1], c[2]])).toEqual([
      ["amount", 5],
      ["due", "2027-02-02"],
    ]);
    expect(onedit.mock.calls[1][0].amount).toBe(5);
  });

  it("four rows at once, and past 20 a progress with Cancel", async () => {
    const many = Array.from({ length: 30 }, (_, i) => ({ id: i + 1, customer: `C${i + 1}`, amount: i }));
    const write = held();
    render(EditTableFixture, { rows: many, oneditrow: write.fn, columns: ["customer", { key: "amount", edit: "number" }], perPage: 50 });
    document.querySelector('tbody tr[data-key="1"] td[data-col="amount"]').focus();
    await tick();
    paste(Array.from({ length: 30 }, () => "100").join("\n"));
    await settle();
    expect(write.fn).toHaveBeenCalledTimes(4);
    const progress = screen.getByRole("group", { name: "Saving the changes" });
    expect(within(progress).getByText("Saving rows… 0 of 30")).toBeTruthy();
    await fireEvent.click(within(progress).getByRole("button", { name: "Cancel" }));
    write.releaseAll();
    await settle();
    expect(write.fn).toHaveBeenCalledTimes(4);
    expect(screen.queryByRole("group", { name: "Saving the changes" })).toBeNull();
    // The rows not sent are taken back.
    expect(document.querySelector('tbody tr[data-key="10"] td[data-col="amount"]').textContent.trim()).toBe("9");
    expect(document.querySelector('tbody tr[data-key="2"] td[data-col="amount"]').textContent.trim()).toBe("100");
  });

  it("a row that fails is taken back and marked; the others stay; one toast", async () => {
    const oneditrow = vi.fn(async (row) => {
      if (row.id === 2) throw Object.assign(new Error("invalid"), { errors: { amount: ["Too much."] } });
    });
    mount({ oneditrow });
    await focus("Ada", "amount");
    paste("1\n2\n3");
    await settle();
    expect(rowsNow().map((r) => r.amount)).toEqual([1, 250, 3]);
    expect(cell("Grace", "amount").getAttribute("aria-invalid")).toBe("true");
    expect(cell("Grace", "amount").getAttribute("aria-description")).toBe("Too much.");
    expect(document.activeElement).toBe(cell("Grace", "amount"));
    expect(toast).toHaveBeenLastCalledWith("Couldn't save 1 of 3 rows.", { variant: "danger" });
  });
});

describe("undo", () => {
  it("⌘Z takes an edit back, ⇧⌘Z does it again", async () => {
    const oneditrow = vi.fn(async () => {});
    mount({ oneditrow });
    await focus("Ada", "amount");
    await key("Enter");
    await settle();
    const input = document.querySelector(".cell-editor");
    await fireEvent.input(input, { target: { value: "500" } });
    await fireEvent.keyDown(input, { key: "Enter" });
    await settle();
    expect(rowsNow()[0].amount).toBe(500);
    await focus("Ada", "amount");
    await key("z", { metaKey: true });
    await settle();
    expect(oneditrow).toHaveBeenLastCalledWith(expect.objectContaining({ id: 1 }), { amount: 100 });
    expect(rowsNow()[0].amount).toBe(100);
    expect(said()).toBe("Undid 1 cell.");
    await key("z", { metaKey: true, shiftKey: true });
    await settle();
    expect(rowsNow()[0].amount).toBe(500);
    expect(said()).toBe("Redid 1 cell.");
  });

  it("a paste is one step, and its cells are the range again when undone", async () => {
    mount();
    await focus("Ada", "amount");
    paste("1\n2\n3");
    await settle();
    await key("Escape");
    await key("z", { ctrlKey: true });
    await settle();
    expect(rowsNow().map((r) => r.amount)).toEqual([100, 250, 40]);
    expect(said()).toBe("Undid 3 cells.");
    expect(document.querySelectorAll('td[aria-selected="true"]')).toHaveLength(3);
    expect(document.activeElement).toBe(cell("Ada", "amount"));
  });

  it("a cell changed since is left, and said", async () => {
    const onedit = vi.fn(async () => {});
    const props = { rows: INVOICES, onedit, columns: ["customer", { key: "amount", edit: "number" }], label: "Invoices" };
    const { rerender } = render(Table, props);
    await focus("Ada", "amount");
    paste("1\n2");
    await settle();
    // The app's rows: the paste, and someone else's change to Grace's since.
    await rerender({ ...props, rows: INVOICES.map((r) => (r.id === 1 ? { ...r, amount: 1 } : r.id === 2 ? { ...r, amount: 999 } : r)) });
    await settle();
    await focus("Ada", "amount");
    await key("z", { metaKey: true });
    await settle();
    expect(onedit).toHaveBeenLastCalledWith(expect.objectContaining({ id: 1 }), "amount", 100);
    expect(onedit).toHaveBeenCalledTimes(3);
    expect(said()).toBe("Undid 1 cell. 1 was changed since, and is left as it is.");
  });

  it("nothing to undo is said; in a cell's editor ⌘Z is the input's", async () => {
    const oneditrow = vi.fn(async () => {});
    mount({ oneditrow });
    await focus("Ada", "amount");
    await key("z", { metaKey: true });
    await settle();
    expect(said()).toBe("Nothing to undo");
    await key("Enter");
    await settle();
    await fireEvent.keyDown(document.querySelector(".cell-editor"), { key: "z", metaKey: true });
    await settle();
    expect(oneditrow).not.toHaveBeenCalled();
  });

  it("undo(), redo(), canUndo() and canRedo() for an app's own menu", async () => {
    let table;
    render(EditTableFixture, {
      rows: INVOICES,
      oneditrow: vi.fn(async () => {}),
      get table() {
        return table;
      },
      set table(t) {
        table = t;
      },
    });
    await tick();
    expect(table.canUndo()).toBe(false);
    await focus("Ada", "amount");
    paste("7");
    await settle();
    expect(table.canUndo()).toBe(true);
    await table.undo();
    await settle();
    expect(rowsNow()[0].amount).toBe(100);
    expect(table.canRedo()).toBe(true);
    await table.redo();
    await settle();
    expect(rowsNow()[0].amount).toBe(7);
  });
});
