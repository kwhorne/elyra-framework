/** Table: the trash (RFC 0088). Soft-deleted rows seen, restored, and a delete undone. */
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Table from "./Table.svelte";
import { toast } from "./test/runtime.js";

const settle = async () => {
  for (let i = 0; i < 8; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const ROWS = [
  { id: 1, name: "Ada", deleted_at: null },
  { id: 2, name: "Grace", deleted_at: null },
  { id: 3, name: "Kristen", deleted_at: 1795000000 },
];
const names = () => [...document.querySelectorAll("tbody tr td:nth-child(2)")].map((td) => td.textContent.trim());
async function openTrash() {
  await userEvent.click(screen.getByRole("button", { name: "All" }));
  await userEvent.click(screen.getByRole("menuitemradio", { name: "Trash" }));
  await settle();
}

describe("the trash", () => {
  it("is a view: the deleted rows, read-only, with when; out of it, the rest", async () => {
    render(Table, { rows: ROWS, columns: ["name", { key: "note", edit: "text" }], select: true, trash: true, oneditrow: vi.fn(async () => {}) });
    await settle();
    expect(names()).toEqual(["Ada", "Grace"]);
    expect(screen.getByRole("grid")).toBeTruthy();
    await openTrash();
    expect(names()).toEqual(["Kristen"]);
    expect(screen.queryByRole("grid")).toBeNull();
    expect(screen.getByText("Deleted rows. Restore them to use them again.")).toBeTruthy();
    expect(screen.getByRole("columnheader", { name: /Deleted/ })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Trash" })).toBeTruthy();
    // Another view leaves it.
    await userEvent.click(screen.getByRole("button", { name: "Trash" }));
    await userEvent.click(screen.getByRole("menuitemradio", { name: "All" }));
    await settle();
    expect(names()).toEqual(["Ada", "Grace"]);
  });

  it("Restore: the selected back, without a question, out of the trash", async () => {
    const onrestoremany = vi.fn(async () => ({ restored: 1 }));
    render(Table, { rows: ROWS, columns: ["name"], select: true, onrestoremany });
    await settle();
    await openTrash();
    await userEvent.click(screen.getByRole("checkbox", { name: "Select Kristen" }));
    await userEvent.click(screen.getByRole("button", { name: "Restore" }));
    await settle();
    expect(onrestoremany).toHaveBeenCalledWith([3]);
    expect(names()).toEqual([]);
    expect(toast).toHaveBeenLastCalledWith("Restored 1 row.", { variant: "success" });
  });

  it("with onrestoremany, a delete is undone with ⌘Z, and done again with ⇧⌘Z", async () => {
    const ondeletemany = vi.fn(async () => ({}));
    const onrestoremany = vi.fn(async () => ({}));
    render(Table, { rows: ROWS, columns: ["name", { key: "note", edit: "text" }], select: true, selected: [1], ondeletemany, onrestoremany, softDeletes: true, oneditrow: vi.fn(async () => {}) });
    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    await settle();
    expect(names()).toEqual(["Grace"]);
    expect(toast.mock.calls.at(-1)[0]).toMatch(/^Deleted 1 row\. (⌘Z|Ctrl\+Z) to undo\.$/);
    document.querySelector('tbody td[data-col="note"]').focus();
    fireEvent.keyDown(document.activeElement, { key: "z", metaKey: true });
    await settle();
    expect(onrestoremany).toHaveBeenCalledWith([1]);
    expect(names()).toEqual(["Ada", "Grace"]);
    document.querySelector('tbody td[data-col="note"]').focus();
    fireEvent.keyDown(document.activeElement, { key: "z", metaKey: true, shiftKey: true });
    await settle();
    expect(ondeletemany).toHaveBeenCalledTimes(2);
    expect(names()).toEqual(["Grace"]);
  });

  it("without a restore, a delete isn't a step", async () => {
    const ondeletemany = vi.fn(async () => ({}));
    render(Table, { rows: ROWS, columns: ["name", { key: "note", edit: "text" }], select: true, selected: [1], ondeletemany, oneditrow: vi.fn(async () => {}) });
    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    await settle();
    expect(toast).toHaveBeenLastCalledWith("Deleted 1 row.", { variant: "success" });
  });
});
