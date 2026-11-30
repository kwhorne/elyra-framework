/** Table: a new row (RFC 0081). Typed at the end, or pasted as many. */
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Table from "./Table.svelte";
import EditTableFixture from "./test/EditTableFixture.svelte";
import { confirm, toast } from "./test/runtime.js";
import { createKind, newDefaults } from "./internal/edit.js";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const INVOICES = [
  { id: 1, customer: "Ada", status: "open", amount: 100, sent: false },
  { id: 2, customer: "Grace", status: "paid", amount: 250, sent: true },
];
const COLUMNS = [
  { key: "customer", create: "text" },
  { key: "status", edit: { options: [["open", "Open"], ["paid", "Paid"]] }, filter: { options: [["open", "Open"], ["paid", "Paid"]] } },
  { key: "amount", align: "end", edit: "number" },
  { key: "sent", edit: "boolean" },
];
const newRow = () => document.querySelector("tr.new-row");
const newCell = (col) => newRow().querySelector(`td[data-col="${col}"]`);
const cell = (id, col) => document.querySelector(`tbody tr[data-key="${id}"] td[data-col="${col}"]`);
const rowsNow = () => JSON.parse(screen.getByTestId("rows").textContent);
const said = () => document.querySelector(".said").textContent;
const editor = () => document.querySelector(".cell-editor");
async function key(k, more = {}) {
  fireEvent.keyDown(document.activeElement, { key: k, ...more });
  await settle();
}
async function type(text) {
  await fireEvent.input(editor(), { target: { value: text } });
}
const mount = (props = {}) =>
  render(EditTableFixture, { rows: INVOICES, columns: COLUMNS, oneditrow: vi.fn(async () => {}), oncreate: vi.fn(async () => undefined), ...props });
async function focusNew(col = "customer") {
  newCell(col).focus();
  await settle();
}

describe("edit.js", () => {
  it("a column's kind in the new row: its create, else its edit", () => {
    expect(createKind({ create: "text" })).toBe("text");
    expect(createKind({ edit: "number" })).toBe("number");
    expect(createKind({ create: "date", edit: "text" })).toBe("date");
    expect(createKind({})).toBeNull();
  });

  it("the defaults: a one-value options filter, the group, the app's newRow", () => {
    const cols = [{ key: "status", filter: { options: [["open", "Open"]] } }, { key: "city", filter: "text" }, { key: "team" }];
    expect(newDefaults(cols, { filters: { status: ["open"], city: "Oslo" } })).toEqual({ status: "open" });
    expect(newDefaults(cols, { filters: { status: ["open", "paid"] } })).toEqual({});
    expect(newDefaults(cols, {}, { group: "team", groupValue: "red", newRow: { status: "draft" } })).toEqual({ team: "red", status: "draft" });
    expect(newDefaults(cols, { search: "x" }, { newRow: (q) => ({ note: q.search }) })).toEqual({ note: "x" });
  });
});

describe("the new row", () => {
  it("is at the end, saying what it's for; its cells are the create and edit columns", () => {
    mount({ newLabel: "New invoice…" });
    expect(newRow().getAttribute("aria-label")).toBe("New invoice…");
    expect(newCell("customer").textContent.trim()).toBe("New invoice…");
    expect(newCell("customer").hasAttribute("data-editable")).toBe(true);
    expect(newCell("amount").hasAttribute("data-editable")).toBe(true);
    // The customer isn't edited in the rows that are there.
    expect(cell(1, "customer").hasAttribute("data-editable")).toBe(false);
  });

  it("isn't there when the user may not make rows, nor without oncreate", () => {
    mount({ creatable: false });
    expect(newRow()).toBeNull();
  });

  it("↓ from the last row goes to it; typing edits; Enter goes on to the next cell; nothing is written yet", async () => {
    const oncreate = vi.fn(async () => undefined);
    mount({ oncreate });
    cell(2, "amount").focus();
    await settle();
    await key("ArrowDown");
    expect(document.activeElement).toBe(newCell("amount"));
    await key("Home");
    await key("A");
    await type("Ada Byron");
    await fireEvent.keyDown(editor(), { key: "Enter" });
    await settle();
    expect(document.activeElement).toBe(newCell("status"));
    expect(newCell("customer").textContent.trim()).toBe("Ada Byron");
    expect(oncreate).not.toHaveBeenCalled();
  });

  it("leaving it makes it, through oncreate; then it's empty again for the next", async () => {
    const oncreate = vi.fn(async () => undefined);
    mount({ oncreate });
    await focusNew("customer");
    await key("K");
    await type("Kristen");
    await fireEvent.keyDown(editor(), { key: "Tab" });
    await settle();
    // Tab went on to the status; the amount is next to it.
    expect(document.activeElement).toBe(newCell("status"));
    await key("ArrowRight");
    await key("7");
    await type("70");
    await fireEvent.keyDown(editor(), { key: "Enter" });
    await settle();
    await key("ArrowUp");
    await settle();
    expect(oncreate).toHaveBeenCalledWith({ customer: "Kristen", amount: 70 });
    expect(rowsNow().at(-1)).toMatchObject({ customer: "Kristen", amount: 70 });
    expect(newCell("customer").textContent.trim()).toBe("New row…");
    expect(said()).toBe("Added 1 row.");
  });

  it("⌘Enter makes it at once; an untouched new row isn't made; Esc drops what was typed", async () => {
    const oncreate = vi.fn(async () => undefined);
    mount({ oncreate });
    await focusNew("amount");
    await key("ArrowUp");
    expect(oncreate).not.toHaveBeenCalled();
    await focusNew("amount");
    await key("5");
    await type("5");
    await fireEvent.keyDown(editor(), { key: "Enter", metaKey: true });
    await settle();
    expect(oncreate).toHaveBeenCalledWith({ amount: 5 });
    await focusNew("sent");
    await key(" ");
    expect(newCell("sent").querySelector("input").checked).toBe(true);
    await key("Escape");
    expect(newCell("sent").querySelector("input").checked).toBe(false);
    expect(said()).toBe("The new row is cleared");
  });

  it("starts with the filters' one value and the app's newRow, sent with it", async () => {
    const oncreate = vi.fn(async () => undefined);
    mount({ oncreate, query: { filters: { status: ["paid"] } }, newRow: { sent: true } });
    expect(newCell("status").textContent.trim()).toBe("paid");
    await focusNew("amount");
    await key("9");
    await type("9");
    await fireEvent.keyDown(editor(), { key: "Enter", ctrlKey: true });
    await settle();
    expect(oncreate).toHaveBeenCalledWith({ status: "paid", sent: true, amount: 9 });
  });

  it("grouped, a new row is in the group the focus was in", async () => {
    const oncreate = vi.fn(async () => undefined);
    mount({ oncreate, group: "status" });
    cell(2, "amount").focus();
    await settle();
    await focusNew("amount");
    await key("1");
    await type("1");
    await fireEvent.keyDown(editor(), { key: "Enter", metaKey: true });
    await settle();
    expect(oncreate).toHaveBeenCalledWith({ status: "paid", amount: 1 });
  });
});

describe("over a live page", () => {
  it("the row made stays at the end, marked, until the page changes", async () => {
    const oncreate = vi.fn(async (values) => ({ id: 9, ...values }));
    render(Table, {
      page: { data: INVOICES, total: 2, per_page: 25, current_page: 1, last_page: 1 },
      columns: [{ key: "customer", create: "text", sortable: true }, { key: "amount", edit: "number" }],
      oneditrow: vi.fn(async () => {}),
      oncreate,
      label: "Invoices",
    });
    await focusNew("customer");
    await key("Z");
    await type("Zed");
    await fireEvent.keyDown(editor(), { key: "Enter", metaKey: true });
    await settle();
    const added = document.querySelector("tr.added");
    expect(added.textContent).toContain("Added");
    expect(added.textContent).toContain("Zed");
    await userEvent.click(screen.getByRole("button", { name: /Customer/ }));
    await settle();
    expect(document.querySelector("tr.added")).toBeNull();
  });
});

describe("when it isn't made", () => {
  it("a ValidationError keeps what was typed: the first field edited with its message, the others marked, one with no cell in a toast", async () => {
    const oncreate = vi.fn(async () => {
      throw Object.assign(new Error("invalid"), { errors: { customer: ["Required."], amount: ["Too much."], owner: ["Pick one."] } });
    });
    mount({ oncreate });
    await focusNew("amount");
    await key("9");
    await type("900");
    await fireEvent.keyDown(editor(), { key: "Enter", metaKey: true });
    await settle();
    expect(editor().getAttribute("aria-invalid")).toBe("true");
    expect(newRow().querySelector(".cell-error").textContent).toBe("Required.");
    expect(newCell("amount").getAttribute("aria-description")).toBe("Too much.");
    expect(newCell("amount").textContent.trim()).toBe("900");
    expect(toast).toHaveBeenLastCalledWith("Couldn't add the row: Pick one.", { variant: "danger" });
  });

  it("any other failure keeps it, and says why", async () => {
    mount({ oncreate: vi.fn(async () => Promise.reject(new Error("offline"))) });
    await focusNew("amount");
    await key("3");
    await type("3");
    await fireEvent.keyDown(editor(), { key: "Enter", metaKey: true });
    await settle();
    expect(toast).toHaveBeenLastCalledWith("Couldn't add the row: offline", { variant: "danger" });
    expect(newCell("amount").textContent.trim()).toBe("3");
  });
});

describe("paste on the new row", () => {
  const paste = (text) => fireEvent.paste(document.activeElement, { clipboardData: { getData: () => text } });

  it("a row a line, in order, each read by its column", async () => {
    const oncreate = vi.fn(async () => undefined);
    mount({ oncreate });
    await focusNew("customer");
    paste("Edsger\tPaid\t12\nBarbara\topen\t1 200,5\n");
    await settle();
    expect(oncreate.mock.calls.map((c) => c[0])).toEqual([
      { customer: "Edsger", status: "paid", amount: 12 },
      { customer: "Barbara", status: "open", amount: 1200.5 },
    ]);
    expect(rowsNow()).toHaveLength(4);
    expect(said()).toBe("Added 2 rows.");
  });

  it("all or none: a value that doesn't read makes no row, and says which line", async () => {
    const oncreate = vi.fn(async () => undefined);
    mount({ oncreate });
    await focusNew("customer");
    paste("Edsger\tPaid\t12\nBarbara\tlost\t1\n");
    await settle();
    expect(oncreate).not.toHaveBeenCalled();
    expect(toast).toHaveBeenLastCalledWith("Nothing pasted. Line 2, Status: Not one of the options.", { variant: "danger" });
  });

  it("past 20 lines the user confirms, and a line that fails stays in the new row", async () => {
    const oncreate = vi.fn(async (values) => {
      if (values.customer === "C3") throw Object.assign(new Error("invalid"), { errors: { customer: ["Taken."] } });
    });
    mount({ oncreate });
    await focusNew("customer");
    confirm.mockResolvedValueOnce(true);
    paste(Array.from({ length: 25 }, (_, i) => `C${i + 1}`).join("\n"));
    await settle();
    expect(confirm).toHaveBeenLastCalledWith("Add 25 rows?", { confirmLabel: "Add", cancelLabel: "Cancel" });
    expect(oncreate).toHaveBeenCalledTimes(25);
    expect(rowsNow()).toHaveLength(26);
    expect(toast).toHaveBeenLastCalledWith("Added 24 rows. 1 couldn't be added.", { variant: "danger" });
    expect(newRow().querySelector(".cell-error").textContent).toBe("Taken.");
  });
});

describe("undo", () => {
  it("with ondelete, ⌘Z removes the row made, and ⇧⌘Z makes it again", async () => {
    const ondelete = vi.fn(async () => {});
    mount({ ondelete });
    await focusNew("amount");
    await key("4");
    await type("4");
    await fireEvent.keyDown(editor(), { key: "Enter", metaKey: true });
    await settle();
    expect(rowsNow()).toHaveLength(3);
    await key("z", { metaKey: true });
    expect(ondelete).toHaveBeenCalledWith(expect.objectContaining({ amount: 4 }));
    expect(rowsNow()).toHaveLength(2);
    expect(said()).toBe("Removed 1 row.");
    await key("z", { metaKey: true, shiftKey: true });
    expect(rowsNow()).toHaveLength(3);
  });

  it("past one row, the user confirms; without ondelete a row made isn't a step", async () => {
    const ondelete = vi.fn(async () => {});
    mount({ ondelete });
    await focusNew("customer");
    fireEvent.paste(document.activeElement, { clipboardData: { getData: () => "A\nB\nC" } });
    await settle();
    confirm.mockResolvedValueOnce(false);
    await key("z", { metaKey: true });
    expect(confirm).toHaveBeenLastCalledWith("Remove the 3 rows just added?", { confirmLabel: "Remove", cancelLabel: "Cancel" });
    expect(ondelete).not.toHaveBeenCalled();
    await key("z", { metaKey: true });
    expect(ondelete).toHaveBeenCalledTimes(3);
  });

  it("without ondelete, there's nothing to undo", async () => {
    mount();
    await focusNew("amount");
    await key("4");
    await type("4");
    await fireEvent.keyDown(editor(), { key: "Enter", metaKey: true });
    await settle();
    await key("z", { metaKey: true });
    expect(said()).toBe("Nothing to undo");
    expect(rowsNow()).toHaveLength(3);
  });
});
