/** Table: editing in the table (RFC 0078). A cell changed where it is, with a spreadsheet's keys. */
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Table from "./Table.svelte";
import EditTableFixture from "./test/EditTableFixture.svelte";
import { toast } from "./test/runtime.js";
import { editKind, failureOf, same, textOf, typesOver, valueOf } from "./internal/edit.js";

const settle = async () => {
  for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const INVOICES = [
  { id: 1, customer: "Ada", status: "open", amount: 100, due: "2026-12-01", sent: false, note: "" },
  { id: 2, customer: "Grace", status: "paid", amount: 250, due: "2026-12-05", sent: true, note: "Paid early" },
  { id: 3, customer: "Kristen", status: "open", amount: 40, due: null, sent: false, note: null },
];
const IDS = { Ada: 1, Grace: 2, Kristen: 3 };
/** A cell by its row (the customer) and column: found by key, as a pending dot changes the cell's name. */
const cell = (customer, key) => {
  const tr = document.querySelector(`tbody tr[data-key="${IDS[customer]}"]`);
  return [...tr.querySelectorAll("td[data-col]")].find((td) => td.dataset.col === key);
};
const rowsNow = () => JSON.parse(screen.getByTestId("rows").textContent);
const editor = () => document.querySelector(".cell-editor");
const mount = (props = {}) => render(EditTableFixture, { rows: INVOICES, onedit: vi.fn(async () => {}), ...props });
/** A write the test lets go. */
function held() {
  let release;
  let fail;
  const fn = vi.fn(() => new Promise((resolve, reject) => ((release = resolve), (fail = reject))));
  return { fn, release: () => release(), fail: (e) => fail(e) };
}

describe("edit.js", () => {
  it("a column's kind", () => {
    expect(editKind({ edit: true })).toBe("text");
    expect(editKind({ edit: "number" })).toBe("number");
    expect(editKind({ edit: { options: [["a", "A"]] } })).toBe("options");
    expect(editKind({ edit: "nonsense" })).toBeNull();
    expect(editKind({})).toBeNull();
  });

  it("the value the text means", () => {
    expect(valueOf("text", "  Ada  ")).toBe("Ada");
    expect(valueOf("text", "   ")).toBeNull();
    expect(valueOf("number", "1 234,5")).toBe(1234.5);
    expect(valueOf("number", "")).toBeNull();
    expect(valueOf("number", "abc")).toBeUndefined();
    expect(valueOf("date", "2026-12-01")).toBe("2026-12-01");
    expect(valueOf("date", "1/12")).toBeUndefined();
    expect(valueOf("options", "2", { edit: { options: [[1, "One"], [2, "Two"]] } })).toBe(2);
    expect(valueOf("options", "9", { edit: { options: [[1, "One"]] } })).toBeUndefined();
    expect(valueOf("boolean", true)).toBe(true);
    expect(textOf("date", "2026-12-01T00:00:00Z")).toBe("2026-12-01");
    expect(textOf("number", null)).toBe("");
  });

  it("same, typing over, and what a failure says", () => {
    expect(same(5, "5")).toBe(true);
    expect(same(null, "")).toBe(true);
    expect(same(null, 0)).toBe(false);
    expect(same(false, true)).toBe(false);
    expect(typesOver({ key: "a" })).toBe(true);
    expect(typesOver({ key: "a", metaKey: true })).toBe(false);
    expect(typesOver({ key: "Enter" })).toBe(false);
    const bag = Object.assign(new Error("invalid"), { errors: { amount: ["Too much."], name: ["Taken."] } });
    expect(failureOf(bag, "amount")).toEqual({ field: "Too much." });
    expect(failureOf(bag, "status")).toEqual({ other: "Too much." });
    expect(failureOf(new Error("offline"), "amount")).toEqual({ other: "offline" });
  });
});

describe("a table that isn't edited", () => {
  it("without onedit there's no grid: the rows take the focus, as before", () => {
    render(Table, { rows: INVOICES, columns: ["customer", { key: "amount", edit: "number" }], onrowclick: () => {} });
    expect(screen.queryByRole("grid")).toBeNull();
    expect(screen.getByRole("cell", { name: "Ada" }).closest("tr").getAttribute("tabindex")).toBe("0");
  });
});

describe("the grid", () => {
  it("is a grid; one cell takes Tab, the arrows and Home/End move", async () => {
    mount();
    expect(screen.getByRole("grid", { name: "Invoices" })).toBeTruthy();
    const first = cell("Ada", "customer");
    expect(first.getAttribute("tabindex")).toBe("0");
    expect(cell("Ada", "status").getAttribute("tabindex")).toBe("-1");
    expect(first.getAttribute("aria-readonly")).toBe("true");
    first.focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement).toBe(cell("Ada", "status"));
    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(cell("Grace", "status"));
    await userEvent.keyboard("{End}");
    expect(document.activeElement).toBe(cell("Grace", "note"));
    await userEvent.keyboard("{Home}");
    expect(document.activeElement).toBe(cell("Grace", "customer"));
    expect(cell("Grace", "customer").getAttribute("tabindex")).toBe("0");
    expect(first.getAttribute("tabindex")).toBe("-1");
  });

  it("Enter edits; Enter saves and goes down; the value is shown at once, with the dot", async () => {
    const write = held();
    mount({ onedit: write.fn });
    cell("Ada", "amount").focus();
    await userEvent.keyboard("{Enter}");
    expect(editor().value).toBe("100");
    expect(editor().getAttribute("aria-label")).toBe("Amount of Ada");
    await userEvent.clear(editor());
    await userEvent.type(editor(), "175");
    await userEvent.keyboard("{Enter}");
    await settle();
    expect(write.fn).toHaveBeenCalledWith(expect.objectContaining({ id: 1, amount: 100 }), "amount", 175);
    expect(cell("Ada", "amount").textContent.trim()).toBe("175");
    expect(within(cell("Ada", "customer")).getByRole("img", { name: "Not sent yet" })).toBeTruthy();
    expect(document.activeElement).toBe(cell("Grace", "amount"));
    // The foot's total follows, over a plain array.
    expect(screen.getByRole("row", { name: /Total/ }).textContent).toContain("465");
    write.release();
    await settle();
    expect(rowsNow()[0].amount).toBe(175);
    expect(screen.queryByRole("img", { name: "Not sent yet" })).toBeNull();
  });

  it("typing starts over the value; F2 edits too", async () => {
    const onedit = vi.fn(async () => {});
    mount({ onedit });
    cell("Grace", "note").focus();
    await userEvent.keyboard("N");
    expect(editor().value).toBe("N");
    await userEvent.type(editor(), "ot yet");
    await userEvent.keyboard("{Enter}");
    await settle();
    expect(onedit).toHaveBeenLastCalledWith(expect.objectContaining({ id: 2 }), "note", "Not yet");
    cell("Ada", "note").focus();
    await userEvent.keyboard("{F2}");
    expect(editor()).toBeTruthy();
  });

  it("Tab saves and goes to the next editable cell, Shift+Tab back", async () => {
    const onedit = vi.fn(async () => {});
    mount({ onedit });
    cell("Ada", "note").focus();
    await userEvent.keyboard("{Enter}");
    await userEvent.type(editor(), "Call");
    await userEvent.keyboard("{Tab}");
    await settle();
    expect(onedit).toHaveBeenLastCalledWith(expect.objectContaining({ id: 1 }), "note", "Call");
    // The next row's first editable cell: the customer isn't one.
    expect(document.activeElement).toBe(cell("Grace", "status"));
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
    await settle();
    expect(document.activeElement).toBe(cell("Ada", "note"));
  });

  it("Esc leaves the value as it was; an unchanged value isn't written", async () => {
    const onedit = vi.fn(async () => {});
    mount({ onedit });
    cell("Ada", "amount").focus();
    await userEvent.keyboard("{Enter}");
    await userEvent.type(editor(), "999");
    await userEvent.keyboard("{Escape}");
    expect(editor()).toBeNull();
    expect(cell("Ada", "amount").textContent.trim()).toBe("100");
    expect(document.activeElement).toBe(cell("Ada", "amount"));
    await userEvent.keyboard("{Enter}{Enter}");
    await settle();
    expect(onedit).not.toHaveBeenCalled();
  });

  it("text that isn't a number stays in the editor, said", async () => {
    const onedit = vi.fn(async () => {});
    mount({ onedit });
    cell("Ada", "amount").focus();
    await userEvent.keyboard("x");
    await userEvent.keyboard("{Enter}");
    expect(editor().getAttribute("aria-invalid")).toBe("true");
    expect(screen.getByRole("alert").textContent).toBe("Not a number");
    expect(onedit).not.toHaveBeenCalled();
  });

  it("a ValidationError for the field opens the editor again with its message", async () => {
    const write = held();
    mount({ onedit: write.fn });
    cell("Ada", "amount").focus();
    await userEvent.keyboard("9");
    await userEvent.keyboard("{Enter}");
    write.fail(Object.assign(new Error("invalid"), { name: "ValidationError", errors: { amount: ["At least 10."] } }));
    await settle();
    expect(editor().value).toBe("9");
    expect(screen.getByRole("alert").textContent).toBe("At least 10.");
    expect(editor().getAttribute("aria-errormessage")).toBe(screen.getByRole("alert").id);
    // Not kept: the cell is as it was underneath.
    expect(rowsNow()[0].amount).toBe(100);
  });

  it("any other failure takes the value back, and says so", async () => {
    const write = held();
    mount({ onedit: write.fn });
    cell("Ada", "note").focus();
    await userEvent.keyboard("H{Enter}");
    expect(cell("Ada", "note").textContent.trim()).toBe("H");
    write.fail(Object.assign(new Error("invalid"), { errors: { customer: ["The customer is gone."] } }));
    await settle();
    expect(cell("Ada", "note").textContent.trim()).toBe("");
    expect(toast).toHaveBeenLastCalledWith("Couldn't save Note: The customer is gone.", { variant: "danger" });
  });

  it("Delete empties a cell", async () => {
    const onedit = vi.fn(async () => {});
    mount({ onedit });
    cell("Grace", "note").focus();
    await userEvent.keyboard("{Delete}");
    await settle();
    expect(onedit).toHaveBeenLastCalledWith(expect.objectContaining({ id: 2 }), "note", null);
    expect(document.querySelector(".said").textContent).toBe("Note emptied");
  });

  it("a boolean is its checkbox: Space or a click writes it", async () => {
    const onedit = vi.fn(async () => {});
    mount({ onedit });
    cell("Ada", "sent").focus();
    await userEvent.keyboard(" ");
    await settle();
    expect(onedit).toHaveBeenLastCalledWith(expect.objectContaining({ id: 1 }), "sent", true);
    await userEvent.click(screen.getByRole("checkbox", { name: "Sent of Grace" }));
    await settle();
    expect(onedit).toHaveBeenLastCalledWith(expect.objectContaining({ id: 2 }), "sent", false);
    expect(rowsNow().map((r) => r.sent)).toEqual([true, false, false]);
  });

  it("options: a select, and the choice is written", async () => {
    const onedit = vi.fn(async () => {});
    mount({ onedit });
    cell("Ada", "status").focus();
    await userEvent.keyboard("{Enter}");
    expect(editor().tagName).toBe("SELECT");
    await userEvent.selectOptions(editor(), "paid");
    await settle();
    expect(onedit).toHaveBeenLastCalledWith(expect.objectContaining({ id: 1 }), "status", "paid");
    expect(document.activeElement).toBe(cell("Ada", "status"));
  });

  it("a date: the date input, its value as YYYY-MM-DD", async () => {
    const onedit = vi.fn(async () => {});
    mount({ onedit });
    cell("Kristen", "due").focus();
    await userEvent.keyboard("{Enter}");
    expect(editor().type).toBe("date");
    await fireEvent.input(editor(), { target: { value: "2027-01-15" } });
    await userEvent.keyboard("{Enter}");
    await settle();
    expect(onedit).toHaveBeenLastCalledWith(expect.objectContaining({ id: 3 }), "due", "2027-01-15");
  });

  it("a double click edits; a click on an editable cell doesn't open the row, on another cell it does", async () => {
    const onrowclick = vi.fn();
    mount({ onrowclick });
    await userEvent.click(cell("Ada", "amount"));
    expect(onrowclick).not.toHaveBeenCalled();
    expect(editor()).toBeNull();
    await userEvent.dblClick(cell("Ada", "amount"));
    expect(editor()).toBeTruthy();
    await userEvent.keyboard("{Escape}");
    await userEvent.click(screen.getByRole("cell", { name: "Grace" }));
    expect(onrowclick).toHaveBeenCalledWith(expect.objectContaining({ id: 2 }));
    // Enter on a cell that isn't editable opens the row, as on a row.
    cell("Ada", "customer").focus();
    await userEvent.keyboard("{Enter}");
    expect(onrowclick).toHaveBeenLastCalledWith(expect.objectContaining({ id: 1 }));
  });

  it("editable(row): a row that may not be changed isn't", async () => {
    const onedit = vi.fn(async () => {});
    mount({ onedit, editable: (row) => row.status !== "paid" });
    expect(cell("Grace", "amount").hasAttribute("data-editable")).toBe(false);
    expect(screen.getByRole("checkbox", { name: "Sent of Grace" }).disabled).toBe(true);
    cell("Grace", "amount").focus();
    await userEvent.keyboard("{Enter}5");
    expect(editor()).toBeNull();
    expect(onedit).not.toHaveBeenCalled();
  });

  it("the selection's keys still work on a cell", async () => {
    mount({ select: true });
    cell("Ada", "customer").focus();
    await userEvent.keyboard(" ");
    expect(screen.getByRole("checkbox", { name: "Select Ada" }).checked).toBe(true);
    await userEvent.keyboard("{Meta>}a{/Meta}");
    expect(screen.getByRole("region", { name: "3 selected" })).toBeTruthy();
  });

  it("over a live page, the value stays until the page brings the row again", async () => {
    const onedit = vi.fn(async () => {});
    const page = { data: INVOICES, total: 3, per_page: 25, current_page: 1, last_page: 1 };
    const { rerender } = render(Table, {
      page,
      onedit,
      columns: ["customer", { key: "amount", edit: "number" }],
      label: "Invoices",
    });
    cell("Ada", "amount").focus();
    await userEvent.keyboard("7{Enter}");
    await settle();
    expect(cell("Ada", "amount").textContent.trim()).toBe("7");
    // The live query runs again: the server's row is what's shown.
    await rerender({ page: { ...page, data: INVOICES.map((r) => (r.id === 1 ? { ...r, amount: 8 } : r)) } });
    await settle();
    expect(cell("Ada", "amount").textContent.trim()).toBe("8");
  });
});
