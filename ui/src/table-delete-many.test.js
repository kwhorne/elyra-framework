/** Table: many rows deleted (RFC 0087). The selection's Delete, asked once, sent in chunks. */
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Table from "./Table.svelte";
import { confirm, toast } from "./test/runtime.js";

const settle = async () => {
  for (let i = 0; i < 8; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const ROWS = [
  { id: 1, name: "Ada", status: "draft" },
  { id: 2, name: "Grace", status: "draft" },
  { id: 3, name: "Kristen", status: "sent" },
];
const names = () => [...document.querySelectorAll("tbody tr td:nth-child(2)")].map((td) => td.textContent.trim());
const deleteButton = () => screen.queryByRole("button", { name: "Delete" });

describe("the selection's Delete", () => {
  it("is there with ondeletemany and a selection", async () => {
    const { rerender } = render(Table, { rows: ROWS, columns: ["name"], select: true, selected: [] });
    expect(deleteButton()).toBeNull();
    await rerender({ rows: ROWS, columns: ["name"], select: true, selected: [1], ondeletemany: vi.fn(async () => ({})) });
    expect(deleteButton()).toBeTruthy();
  });

  it("asks once with the count; no, and nothing is sent", async () => {
    const ondeletemany = vi.fn(async () => ({}));
    render(Table, { rows: ROWS, columns: ["name"], select: true, selected: [1, 2], ondeletemany });
    confirm.mockResolvedValueOnce(false);
    await userEvent.click(deleteButton());
    await settle();
    expect(confirm).toHaveBeenLastCalledWith("Delete 2 rows? This can't be undone.", { confirmLabel: "Delete", cancelLabel: "Cancel", danger: true });
    expect(ondeletemany).not.toHaveBeenCalled();
  });

  it("yes: the keys sent, the rows gone from the view and the selection at once", async () => {
    const ondeletemany = vi.fn(async () => ({ deleted: 2 }));
    render(Table, { rows: ROWS, columns: ["name"], select: true, selected: [1, 2], ondeletemany });
    await userEvent.click(deleteButton());
    await settle();
    expect(ondeletemany).toHaveBeenCalledWith([1, 2]);
    expect(names()).toEqual(["Kristen"]);
    expect(deleteButton()).toBeNull();
    expect(toast).toHaveBeenLastCalledWith("Deleted 2 rows.", { variant: "success" });
  });

  it("rows that can't be deleted are counted in the question and not sent; the server's failed stay selected", async () => {
    const ondeletemany = vi.fn(async () => ({ deleted: 1, failed: { 2: "It's been sent." } }));
    render(Table, { rows: ROWS, columns: ["name"], select: true, selected: [1, 2, 3], ondeletemany, deletable: (row) => row.status === "draft", softDeletes: true });
    await userEvent.click(deleteButton());
    await settle();
    expect(confirm).toHaveBeenLastCalledWith("Delete 2 rows? They can be restored. 1 can't be deleted.", expect.anything());
    expect(ondeletemany).toHaveBeenCalledWith([1, 2]);
    expect(names()).toEqual(["Grace", "Kristen"]);
    expect(screen.getByRole("checkbox", { name: "Select Grace" }).checked).toBe(true);
    expect(toast).toHaveBeenLastCalledWith("Deleted 1 row. 1 couldn't be deleted. It's been sent.", { variant: "danger" });
  });

  it("in chunks of 500, with progress and Cancel between them", { timeout: 20000 }, async () => {
    // 600: two chunks, 500 and 100, kept small enough for a slow runner.
    const many = Array.from({ length: 600 }, (_, i) => ({ id: i + 1, name: `C${i + 1}` }));
    const waiting = [];
    const ondeletemany = vi.fn(() => new Promise((resolve) => waiting.push(resolve)));
    render(Table, { rows: many, columns: ["name"], select: true, selected: many.map((r) => r.id), ondeletemany });
    await userEvent.click(deleteButton());
    await settle();
    expect(ondeletemany).toHaveBeenCalledTimes(1);
    expect(ondeletemany.mock.calls[0][0]).toHaveLength(500);
    const progress = screen.getByRole("group", { name: "Deleting the rows" });
    expect(within(progress).getByText("Deleting… 0 of 600")).toBeTruthy();
    waiting.shift()({});
    await settle();
    expect(ondeletemany).toHaveBeenCalledTimes(2);
    await fireEvent.click(within(screen.getByRole("group", { name: "Deleting the rows" })).getByRole("button", { name: "Cancel" }));
    waiting.shift()({});
    await settle();
    expect(ondeletemany).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("group", { name: "Deleting the rows" })).toBeNull();
    expect(toast).toHaveBeenLastCalledWith("Deleted 1000 rows.", { variant: "success" });
  });

  it("a call that fails stops the rest and says why", async () => {
    const ondeletemany = vi.fn(async () => {
      throw new Error("offline");
    });
    render(Table, { rows: ROWS, columns: ["name"], select: true, selected: [1], ondeletemany });
    await userEvent.click(deleteButton());
    await settle();
    expect(names()).toEqual(["Ada", "Grace", "Kristen"]);
    expect(toast).toHaveBeenLastCalledWith("Nothing deleted. 1 couldn't be deleted. offline", { variant: "danger" });
  });
});
