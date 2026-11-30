/** Table: a filter by a related record (RFC 0083). Picked by searching, sent as keys. */
import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Table from "./Table.svelte";
import { chipText, filterRows, isEmpty, kindOf } from "./internal/filters.js";

const settle = async (ms = 0) => {
  if (ms) await new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const CUSTOMERS = [
  { id: 1, name: "Acme Ltd" },
  { id: 2, name: "Globex" },
  { id: 3, name: "Initech" },
];
const ref = {
  search: vi.fn(async (term) => CUSTOMERS.filter((c) => c.name.toLowerCase().includes(String(term).toLowerCase()))),
  find: vi.fn(async (id) => CUSTOMERS.find((c) => c.id === id)),
};
const INVOICES = [
  { id: 10, number: "A-1", customer_id: 2 },
  { id: 11, number: "A-2", customer_id: 3 },
  { id: 12, number: "A-3", customer_id: 1 },
];
const columns = ["number", { key: "customer_id", label: "Customer", ref, filter: "ref" }];
const numbers = () => [...document.querySelectorAll("tbody tr td:first-child")].map((td) => td.textContent.trim());
const chips = () => [...document.querySelectorAll(".chips .chip span")].map((s) => s.textContent);

describe("filters.js", () => {
  it("the ref kind: only with a ref; its rows and its emptiness as an options filter's", () => {
    expect(kindOf({ filter: "ref", ref })).toBe("ref");
    expect(kindOf({ filter: "ref" })).toBeNull();
    expect(isEmpty("ref", [])).toBe(true);
    expect(filterRows(INVOICES, { customer_id: [2, 3] }, columns.slice(1)).map((r) => r.id)).toEqual([10, 11]);
  });

  it("the chip: by name, past three how many more", () => {
    const words = { chipMore: (first, n) => `${first} and ${n} more` };
    const names = (v) => ({ 1: "Acme Ltd", 2: "Globex", 3: "Initech" })[v] ?? null;
    const col = { key: "customer_id", label: "Customer", ref, filter: "ref" };
    expect(chipText(col, [2, 3], { words, names })).toBe("Customer: Globex, Initech");
    expect(chipText(col, [1, 2, 3, 4, 9], { words, names })).toBe("Customer: Acme Ltd, Globex, Initech and 2 more");
  });
});

describe("the panel", () => {
  it("picks by searching, lists the chosen, takes one out, and applies their keys", async () => {
    render(Table, { rows: INVOICES, columns, label: "Invoices" });
    await settle();
    await userEvent.click(screen.getByRole("button", { name: "Filter Customer" }));
    const panel = screen.getByRole("dialog", { name: "Filter Customer" });
    for (const term of ["glob", "init", "acme"]) {
      await userEvent.type(within(panel).getByRole("combobox", { name: "Find Customer" }), term);
      await settle(260);
      await userEvent.click(screen.getByRole("option"));
      await settle();
    }
    const chosen = within(panel).getByRole("list", { name: "Customer" });
    expect(within(chosen).getAllByRole("listitem").map((li) => li.textContent.trim())).toEqual(["Globex", "Initech", "Acme Ltd"]);
    await userEvent.click(within(panel).getByRole("button", { name: "Remove Acme Ltd" }));
    await userEvent.click(within(panel).getByRole("button", { name: "Apply" }));
    await settle();
    expect(numbers()).toEqual(["A-1", "A-2"]);
    expect(chips()).toEqual(["Customer: Globex, Initech"]);
  });

  it("Enter picking from the open list doesn't apply the filter", async () => {
    render(Table, { rows: INVOICES, columns, label: "Invoices" });
    await settle();
    await userEvent.click(screen.getByRole("button", { name: "Filter Customer" }));
    const panel = screen.getByRole("dialog", { name: "Filter Customer" });
    await userEvent.type(within(panel).getByRole("combobox", { name: "Find Customer" }), "glob");
    await settle(260);
    await userEvent.keyboard("{ArrowDown}{Enter}");
    await settle();
    expect(screen.getByRole("dialog", { name: "Filter Customer" })).toBeTruthy();
    expect(within(panel).getAllByRole("listitem").map((li) => li.textContent.trim())).toEqual(["Globex"]);
  });
});

describe("keys that come with the query", () => {
  it("a view's keys are named by find, and filter a live page's command as options do", async () => {
    render(Table, {
      page: { data: INVOICES.slice(0, 2), total: 2, per_page: 25, current_page: 1, last_page: 1 },
      columns,
      label: "Invoices",
      query: { filters: { customer_id: [2, 3] } },
    });
    await settle();
    expect(chips()).toEqual(["Customer: Globex, Initech"]);
  });
});
