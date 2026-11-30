/** Table: one write for many rows (RFC 0084). A set of the selection through `onsetmany`, in chunks. */
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import EditTableFixture from "./test/EditTableFixture.svelte";
import { toast } from "./test/runtime.js";

const settle = async () => {
  for (let i = 0; i < 8; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const INVOICES = [
  { id: 1, customer: "Ada", status: "open", amount: 100 },
  { id: 2, customer: "Grace", status: "open", amount: 250 },
  { id: 3, customer: "Kristen", status: "paid", amount: 40 },
];
const COLUMNS = ["customer", { key: "status", edit: { options: [["open", "Open"], ["paid", "Paid"]] } }, { key: "amount", edit: "number" }];
const cell = (id, col) => document.querySelector(`tbody tr[data-key="${id}"] td[data-col="${col}"]`);
async function setStatus(value, n) {
  await userEvent.click(screen.getByRole("button", { name: "Set" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "Status" }));
  const panel = screen.getByRole("group", { name: "Set Status" });
  await userEvent.selectOptions(within(panel).getByRole("combobox", { name: "Status" }), value);
  await userEvent.click(within(panel).getByRole("button", { name: `Set for ${n} rows` }));
  await settle();
}

describe("Set through onsetmany", () => {
  it("one call with the keys and the column's value; no write a row at a time", async () => {
    const onsetmany = vi.fn(async () => ({}));
    const oneditrow = vi.fn(async () => {});
    render(EditTableFixture, { rows: INVOICES, columns: COLUMNS, oneditrow, onsetmany, select: true, selected: [1, 2, 3] });
    await setStatus("paid", 3);
    expect(onsetmany).toHaveBeenCalledTimes(1);
    // Kristen is paid already: not sent.
    expect(onsetmany).toHaveBeenCalledWith([1, 2], { status: "paid" });
    expect(oneditrow).not.toHaveBeenCalled();
    expect(cell(1, "status").textContent.trim()).toBe("paid");
  });

  it("in chunks of 500, with progress and Cancel between them", { timeout: 20000 }, async () => {
    // 600: two chunks, 500 and 100, kept small enough for a slow runner.
    const many = Array.from({ length: 600 }, (_, i) => ({ id: i + 1, customer: `C${i + 1}`, status: "open", amount: 1 }));
    const waiting = [];
    const onsetmany = vi.fn(() => new Promise((resolve) => waiting.push(resolve)));
    render(EditTableFixture, { rows: many, columns: COLUMNS, oneditrow: vi.fn(async () => {}), onsetmany, select: true, selected: many.map((r) => r.id), perPage: 25 });
    await userEvent.click(screen.getByRole("button", { name: "Set" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Status" }));
    const panel = screen.getByRole("group", { name: "Set Status" });
    await userEvent.selectOptions(within(panel).getByRole("combobox", { name: "Status" }), "paid");
    await userEvent.click(within(panel).getByRole("button", { name: "Set for 600 rows" }));
    await settle();
    expect(onsetmany).toHaveBeenCalledTimes(1);
    expect(onsetmany.mock.calls[0][0]).toHaveLength(500);
    const progress = screen.getByRole("group", { name: "Saving the changes" });
    expect(within(progress).getByText("Saving rows… 0 of 600")).toBeTruthy();
    waiting.shift()({});
    await settle();
    expect(onsetmany).toHaveBeenCalledTimes(2);
    await fireEvent.click(within(screen.getByRole("group", { name: "Saving the changes" })).getByRole("button", { name: "Cancel" }));
    waiting.shift()({});
    await settle();
    expect(onsetmany).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("group", { name: "Saving the changes" })).toBeNull();
  });

  it("a key the answer says failed is taken back and marked; one toast", async () => {
    const onsetmany = vi.fn(async () => ({ updated: 1, failed: { 2: "Locked." } }));
    render(EditTableFixture, { rows: INVOICES, columns: COLUMNS, oneditrow: vi.fn(async () => {}), onsetmany, select: true, selected: [1, 2] });
    await setStatus("paid", 2);
    expect(cell(1, "status").textContent.trim()).toBe("paid");
    expect(cell(2, "status").textContent.trim()).toBe("open");
    expect(cell(2, "status").getAttribute("aria-invalid")).toBe("true");
    expect(cell(2, "status").getAttribute("aria-description")).toBe("Locked.");
    expect(toast).toHaveBeenLastCalledWith("Couldn't save 1 of 2 rows.", { variant: "danger" });
  });

  it("a call that throws fails its chunk: the column's message on each, anything else said", async () => {
    const onsetmany = vi.fn(async () => {
      throw Object.assign(new Error("invalid"), { errors: { status: ["Not allowed."] } });
    });
    render(EditTableFixture, { rows: INVOICES, columns: COLUMNS, oneditrow: vi.fn(async () => {}), onsetmany, select: true, selected: [1, 2] });
    await setStatus("paid", 2);
    expect(cell(1, "status").getAttribute("aria-description")).toBe("Not allowed.");
    expect(cell(2, "status").getAttribute("aria-description")).toBe("Not allowed.");
    onsetmany.mockRejectedValueOnce(new Error("offline"));
    await setStatus("paid", 2);
    expect(toast).toHaveBeenCalledWith("Couldn't save Status: offline", { variant: "danger" });
  });

  it("⌘Z takes it back through onsetmany, a call for each value before", async () => {
    const onsetmany = vi.fn(async () => ({}));
    render(EditTableFixture, { rows: INVOICES, columns: COLUMNS, oneditrow: vi.fn(async () => {}), onsetmany, select: true, selected: [1, 2, 3] });
    await setStatus("paid", 3);
    await userEvent.click(screen.getByRole("button", { name: "Set" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Amount" }));
    const panel = screen.getByRole("group", { name: "Set Amount" });
    await userEvent.type(within(panel).getByRole("textbox", { name: "Amount" }), "5");
    await userEvent.click(within(panel).getByRole("button", { name: "Set for 3 rows" }));
    await settle();
    onsetmany.mockClear();
    cell(1, "amount").focus();
    fireEvent.keyDown(document.activeElement, { key: "z", metaKey: true });
    await settle();
    // The amounts were 100, 250 and 40: a call for each.
    expect(onsetmany.mock.calls.map((c) => [c[0], c[1]])).toEqual([
      [[1], { amount: 100 }],
      [[2], { amount: 250 }],
      [[3], { amount: 40 }],
    ]);
  });

  it("a paste is still a row at a time", async () => {
    const onsetmany = vi.fn(async () => ({}));
    const oneditrow = vi.fn(async () => {});
    render(EditTableFixture, { rows: INVOICES, columns: COLUMNS, oneditrow, onsetmany });
    cell(1, "amount").focus();
    await tick();
    fireEvent.paste(document.activeElement, { clipboardData: { getData: () => "7\n8" } });
    await settle();
    expect(onsetmany).not.toHaveBeenCalled();
    expect(oneditrow).toHaveBeenCalledTimes(2);
  });
});
