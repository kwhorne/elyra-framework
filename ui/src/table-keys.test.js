/** Table: the keys, shown (RFC 0085). The sheet lists what works in this table, and only that. */
import { describe, expect, it, vi } from "vitest";
import { render } from "@testing-library/svelte";
import { tick } from "svelte";
import Table from "./Table.svelte";
import { shortcutGroups } from "./test/runtime.js";

const ROWS = [{ id: 1, name: "Ada", amount: 10 }];
const labels = () => [...shortcutGroups.values()].at(-1).items.map((i) => i.label);
const keysOf = (label) => [...shortcutGroups.values()].at(-1).items.find((i) => i.label === label)?.keys;

describe("a table's keys", () => {
  it("a list that opens rows: its rows, Enter and the export, named by its label, for its element", async () => {
    shortcutGroups.clear();
    const { container } = render(Table, { rows: ROWS, columns: ["name"], label: "Customers", onrowclick: () => {} });
    await tick();
    const group = [...shortcutGroups.values()].at(-1);
    expect(group.title).toBe("Customers");
    expect(group.element).toBe(container.querySelector(".elyra-table"));
    expect(labels()).toEqual(["The next or previous row", "Open the row", "Copy the row, the selected rows or the range", "The row's menu"]);
  });

  it("an edited table with a selection and a new row: the grid's, the range's, undo, the selection's and the new row's", async () => {
    shortcutGroups.clear();
    render(Table, {
      rows: ROWS,
      columns: [{ key: "name", create: "text" }, { key: "amount", edit: "number" }],
      oneditrow: vi.fn(async () => {}),
      oncreate: vi.fn(async () => {}),
      select: true,
      exportable: false,
    });
    await tick();
    const said = labels();
    for (const label of ["Move between cells", "Edit the cell", "Mark a range of cells", "Paste a block from a spreadsheet", "Fill down", "Undo", "The value for every selected row", "Add the new row", "Select the row", "Select the page; again, every match"]) {
      expect(said).toContain(label);
    }
    expect(said).not.toContain("Copy the row, the selected rows or the range");
    expect(keysOf("Fill down")).toBe("Mod+D");
    expect([...shortcutGroups.values()].at(-1).title).toBe("This table");
  });

  it("a table that isn't edited lists none of the grid's; unmounted, it lists nothing", async () => {
    shortcutGroups.clear();
    const { unmount } = render(Table, { rows: ROWS, columns: ["name", { key: "amount", edit: "number" }], select: true });
    await tick();
    expect(labels()).not.toContain("Fill down");
    expect(labels()).toContain("Select the row");
    unmount();
    expect(shortcutGroups.size).toBe(0);
  });
});

describe("the other components' keys", () => {
  it("a combobox, a date, a tree, tabs and panes register theirs, for their own element", async () => {
    const { default: Combobox } = await import("./Combobox.svelte");
    const { default: DatePicker } = await import("./DatePicker.svelte");
    const { default: TreeView } = await import("./TreeView.svelte");
    const { default: Tabs } = await import("./Tabs.svelte");
    const titles = async (component, props) => {
      shortcutGroups.clear();
      const { unmount } = render(component, props);
      await tick();
      const group = [...shortcutGroups.values()].at(-1);
      const said = [group.title, group.items.length, !!group.element];
      unmount();
      return said;
    };
    expect(await titles(Combobox, { options: ["a", "b"] })).toEqual(["This search field", 4, true]);
    expect(await titles(DatePicker, {})).toEqual(["This date", 6, true]);
    expect(await titles(TreeView, { nodes: [{ id: 1, label: "One" }], label: "Folders" })).toEqual(["Folders", 7, true]);
    expect(await titles(Tabs, { tabs: [{ id: "a", label: "A" }], label: "Views" })).toEqual(["Views", 2, true]);
  });
});
