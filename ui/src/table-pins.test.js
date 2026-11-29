/** Table: pinned columns (RFC 0075). Kept at the start while the rest scroll, the actions at the end. */
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { fireEvent, render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Table from "./Table.svelte";
import TableFixture from "./test/TableFixture.svelte";
import { menus, store } from "./test/runtime.js";
import { arrange, keptOf, moved, pinToggled, toggled } from "./internal/columns.js";
import { matches, viewOf } from "./internal/views.js";

const rows = [
  { id: 1, number: "2041", customer: "Ada", status: "open", amount: 100, note: "first" },
  { id: 2, number: "2042", customer: "Grace", status: "paid", amount: 20, note: "second" },
];
const cols = (extra = {}) => [
  { key: "number", label: "Number", ...extra.number },
  { key: "customer", label: "Customer", ...extra.customer },
  { key: "status", label: "Status" },
  { key: "amount", label: "Amount" },
  { key: "note", label: "Note" },
];
const keys = (list) => list.map((c) => c.key);
const settle = () => new Promise((r) => setTimeout(r, 0));
const headOf = (label) => screen.getByRole("columnheader", { name: label });

// The layout jsdom doesn't have: each header cell's width, the scroll area's.
const WIDTHS = { __pick: 36, number: 90, customer: 160, status: 80, amount: 100, note: 300 };
let realRect;
let realObserver;
beforeEach(() => {
  realRect = Element.prototype.getBoundingClientRect;
  realObserver = globalThis.ResizeObserver;
  Element.prototype.getBoundingClientRect = function () {
    const k = this.dataset?.key ?? (this.classList?.contains("pick") ? "__pick" : null);
    const width = this.tagName === "TH" && k ? WIDTHS[k] : 0;
    return { left: 0, right: width, top: 0, bottom: 30, width, height: 30, x: 0, y: 0 };
  };
  globalThis.ResizeObserver = class {
    observe() {}
    disconnect() {}
  };
});
afterEach(() => {
  Element.prototype.getBoundingClientRect = realRect;
  globalThis.ResizeObserver = realObserver;
});

/** The scroll area as wide as `client`, the table `scroll` wide, scrolled `left`. */
async function layout({ client = 1000, scroll = 1000, left = 0 } = {}) {
  const area = document.querySelector(".scroll");
  Object.defineProperty(area, "clientWidth", { configurable: true, value: client });
  Object.defineProperty(area, "scrollWidth", { configurable: true, value: scroll });
  Object.defineProperty(area, "scrollLeft", { configurable: true, value: left, writable: true });
  await fireEvent.scroll(area);
  await tick();
}

describe("columns.js", () => {
  it("the pinned columns first, the app's pin unless the user has chosen", () => {
    const list = cols({ customer: { pin: true } });
    const a = arrange(list, null);
    expect(keys(a.all)).toEqual(["customer", "number", "status", "amount", "note"]);
    expect([...a.pinned]).toEqual(["customer"]);
    expect(a.pinsChosen).toBe(false);
    const user = arrange(list, { hidden: [], order: keys(list), pinned: ["status"] });
    expect(keys(user.shown).slice(0, 2)).toEqual(["status", "number"]);
    // A choice kept before pins (0.63) has the app's.
    expect([...arrange(list, { hidden: [], order: keys(list) }).pinned]).toEqual(["customer"]);
  });

  it("pinned, a column is the last of the pinned; unpinned, the first of the rest", () => {
    const a = arrange(cols({ number: { pin: true } }), null);
    const pinned = pinToggled(a, "amount");
    expect(pinned.pinned).toEqual(["number", "amount"]);
    expect(pinned.order).toEqual(["number", "amount", "customer", "status", "note"]);
    const back = pinToggled(arrange(cols({ number: { pin: true } }), pinned), "number");
    expect(back.pinned).toEqual(["amount"]);
    expect(back.order).toEqual(["amount", "number", "customer", "status", "note"]);
  });

  it("showing or moving keeps the pins the user chose, and adds none they didn't", () => {
    const app = arrange(cols({ number: { pin: true } }), null);
    expect("pinned" in toggled(app, "note")).toBe(false);
    expect("pinned" in moved(app, "note", { by: -1 })).toBe(false);
    const mine = arrange(cols(), { hidden: [], order: keys(cols()), pinned: ["note"] });
    expect(toggled(mine, "status").pinned).toEqual(["note"]);
    expect(keptOf({ widths: {}, hidden: [], order: [], pinned: ["a"] }).choice.pinned).toEqual(["a"]);
    expect("pinned" in keptOf({ widths: {}, hidden: [], order: [] }).choice).toBe(false);
  });

  it("a view keeps the pins, and the list changed from them isn't the view", () => {
    const choice = { hidden: [], order: ["a", "b"], pinned: ["b"] };
    expect(viewOf("Mine", {}, choice).columns).toEqual({ hidden: [], order: ["a", "b"], pinned: ["b"] });
    expect(matches({ name: "x", columns: { hidden: [], order: ["a", "b"], pinned: ["b"] } }, {}, choice)).toBe(true);
    expect(matches({ name: "x", columns: { hidden: [], order: ["a", "b"], pinned: [] } }, {}, choice)).toBe(false);
    // A view made before pins doesn't ask about them.
    expect(matches({ name: "x", columns: { hidden: [], order: ["a", "b"] } }, {}, choice)).toBe(true);
  });
});

describe("a Table with pinned columns", () => {
  it("a pinned column first, sticky at its offset, after the checkboxes, which are pinned with it", async () => {
    render(Table, { rows, columns: cols({ customer: { pin: true }, number: { pin: true } }), select: true });
    await layout();
    expect([...document.querySelectorAll("thead th")].map((th) => th.textContent.trim()).slice(1, 3)).toEqual(["Number", "Customer"]);
    expect(document.querySelector("thead th.pick").style.insetInlineStart).toBe("0px");
    expect(headOf("Number").style.insetInlineStart).toBe("36px");
    expect(headOf("Customer").style.insetInlineStart).toBe("126px");
    expect(headOf("Status").classList.contains("pin")).toBe(false);
    // The body's cells too, and the last pinned has the edge.
    const cells = document.querySelectorAll("tbody tr")[0].children;
    expect([...cells].slice(0, 3).map((c) => c.classList.contains("pin"))).toEqual([true, true, true]);
    expect(cells[2].classList.contains("pin-edge")).toBe(true);
    // A focused cell is scrolled clear of them.
    expect(document.querySelector(".scroll").style.scrollPaddingInlineStart).toBe("286px");
  });

  it("at most half the visible width: a pin past it scrolls with the rest", async () => {
    render(Table, { rows, columns: cols({ customer: { pin: true }, number: { pin: true } }) });
    await layout({ client: 400 });
    expect(headOf("Number").classList.contains("pin")).toBe(true);
    expect(headOf("Customer").classList.contains("pin")).toBe(false);
  });

  it("the edge's shadow while scrolled; the actions pinned at the end while it overflows", async () => {
    render(TableFixture, { rows, columns: cols({ number: { pin: true } }), withActions: true });
    await layout({ client: 600, scroll: 900, left: 40 });
    expect(document.querySelector(".scroll").classList.contains("scrolled")).toBe(true);
    expect(document.querySelector("tbody td.actions").classList.contains("pin-end")).toBe(true);
    await layout({ client: 1000, scroll: 1000 });
    expect(document.querySelector("tbody td.actions").classList.contains("pin-end")).toBe(false);
  });

  it("pinActions={false} lets the actions scroll", async () => {
    render(TableFixture, { rows, columns: cols(), withActions: true, pinActions: false });
    await layout({ client: 600, scroll: 900 });
    expect(document.querySelector("tbody td.actions").classList.contains("pin-end")).toBe(false);
  });

  it("the Columns menu pins, by its button and Alt+← / Alt+→, kept with persist", async () => {
    render(Table, { rows, columns: cols(), choosable: true, persist: "pins" });
    await settle();
    await userEvent.click(screen.getByRole("button", { name: "Columns" }));
    await userEvent.click(screen.getByTitle("Pin Status"));
    await settle();
    expect(store.set).toHaveBeenLastCalledWith("elyra-ui.table.pins", expect.objectContaining({ pinned: ["status"] }));
    expect(document.querySelector("thead th[data-key]").dataset.key).toBe("status");
    expect(document.querySelector(".said").textContent).toBe("Status pinned");
    const item = screen.getByRole("menuitemcheckbox", { name: /Amount/ });
    item.focus();
    await userEvent.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect([...document.querySelectorAll("thead th[data-key]")].map((th) => th.dataset.key).slice(0, 2)).toEqual(["status", "amount"]);
    expect(screen.getByRole("menuitemcheckbox", { name: /Amount/ }).textContent).toContain("pinned");
    screen.getByRole("menuitemcheckbox", { name: /Amount/ }).focus();
    await userEvent.keyboard("{Alt>}{ArrowRight}{/Alt}");
    expect(document.querySelector(".said").textContent).toBe("Amount unpinned");
  });

  it("the pins come back from the store", async () => {
    await store.set("elyra-ui.table.pins", { widths: {}, hidden: [], order: keys(cols()), pinned: ["note"] });
    render(Table, { rows, columns: cols({ number: { pin: true } }), choosable: true, persist: "pins" });
    await settle();
    await tick();
    expect(document.querySelector("thead th[data-key]").dataset.key).toBe("note");
  });

  it("a header's menu pins and unpins it", async () => {
    render(Table, { rows, columns: cols(), choosable: true });
    await fireEvent.contextMenu(headOf("Customer"));
    await menus.at(-1).items.find((i) => i.label === "Pin Customer").action();
    await tick();
    expect(document.querySelector("thead th[data-key]").dataset.key).toBe("customer");
    await fireEvent.contextMenu(headOf("Customer"));
    expect(menus.at(-1).items.map((i) => i.label)).toContain("Unpin Customer");
  });

  it("grouped (RFC 0074), a group's header is pinned too", async () => {
    render(Table, { rows, columns: cols({ number: { pin: true } }), group: "status" });
    await layout();
    expect(document.querySelector("tr.group-head th").classList.contains("pin")).toBe(true);
  });

  it("printed, nothing is sticky", async () => {
    render(Table, { rows, columns: cols({ number: { pin: true } }) });
    await layout();
    window.dispatchEvent(new Event("beforeprint"));
    await tick();
    expect(document.querySelectorAll(".pin")).toHaveLength(0);
    window.dispatchEvent(new Event("afterprint"));
    await tick();
    expect(headOf("Number").classList.contains("pin")).toBe(true);
  });

  it("without pins, nothing is sticky", async () => {
    render(Table, { rows, columns: cols() });
    await layout();
    expect(document.querySelectorAll(".pin")).toHaveLength(0);
  });
});
