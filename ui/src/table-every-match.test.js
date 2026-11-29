/** Table: every match selected (RFC 0077). From the page to every row the user's query matches, fetched with `every`. */
import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Table from "./Table.svelte";
import SelectTableFixture from "./test/SelectTableFixture.svelte";
import EveryMatchFixture from "./test/EveryMatchFixture.svelte";
import { assistant, clipboard, confirm, toast } from "./test/runtime.js";
import { EVERY_PAGE } from "./internal/every.js";

const settle = async () => {
  for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const customers = Array.from({ length: 250 }, (_, i) => ({ id: i + 1, name: `Customer ${i + 1}`, credit: 10 }));

/** A server's index command: filters by `search`, pages at most 100. */
function server(list = customers) {
  return vi.fn(async (q) => {
    const matched = q.search ? list.filter((c) => c.name.includes(q.search)) : list;
    const per = Math.min(q.per_page ?? 25, EVERY_PAGE);
    return { data: matched.slice((q.page - 1) * per, q.page * per), total: matched.length, per_page: per, current_page: q.page, last_page: Math.max(1, Math.ceil(matched.length / per)) };
  });
}
const pageOf = (n = 1, per = 25, list = customers) => ({ data: list.slice((n - 1) * per, n * per), total: list.length, per_page: per, current_page: n, last_page: Math.ceil(list.length / per) });
const columns = ["name", { key: "credit", align: "end", total: "sum" }];
const mount = (props) => render(Table, { page: pageOf(), columns, label: "Customers", select: true, ...props });
const bar = () => screen.getByRole("region");
const pickPage = () => userEvent.click(screen.getByRole("checkbox", { name: "Select all on this page" }));
const offer = (n) => screen.queryByRole("button", { name: `Select all ${n} that match` });

const PEOPLE = [
  { id: 1, name: "Ada", city: "London" },
  { id: 2, name: "Grace", city: "Arlington" },
  { id: 3, name: "Kristen", city: "Oslo" },
  { id: 4, name: "Ole-Johan", city: "Oslo" },
  { id: 5, name: "Margaret", city: "Boston" },
];
const selectedIds = () => JSON.parse(screen.getByTestId("selected").textContent);

describe("a plain array", () => {
  it("the page selected offers the rest; taken at once, and said", async () => {
    render(SelectTableFixture, { rows: PEOPLE, select: true, perPage: 2 });
    await pickPage();
    expect(within(bar()).getByText("All 2 on this page are selected.")).toBeTruthy();
    await userEvent.click(offer(5));
    expect(selectedIds()).toEqual([1, 2, 3, 4, 5]);
    expect(within(bar()).getByText("All 5 that match are selected")).toBeTruthy();
    expect(offer(5)).toBeNull();
    // One unticked: a count again.
    await userEvent.click(screen.getByRole("checkbox", { name: "Select Ada" }));
    expect(within(bar()).getByText("4 selected")).toBeTruthy();
  });

  it("only what the search matches", async () => {
    render(SelectTableFixture, { rows: PEOPLE, select: true, perPage: 1, query: { search: "Oslo" } });
    await pickPage();
    await userEvent.click(offer(2));
    expect(selectedIds()).toEqual([3, 4]);
  });

  it("no offer when the page is the whole list", async () => {
    render(SelectTableFixture, { rows: PEOPLE, select: true });
    await pickPage();
    expect(within(bar()).getByText("5 selected")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /that match/ })).toBeNull();
  });
});

describe("a live page", () => {
  it("without every: no offer, the table can't reach the rest", async () => {
    mount();
    await pickPage();
    expect(within(bar()).getByText("25 selected")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /that match/ })).toBeNull();
  });

  it("with every: fetched with the user's query; the rows copied and totalled", async () => {
    const every = server();
    const { component } = mount({ every });
    await pickPage();
    expect(within(bar()).getByText("All 25 on this page are selected.")).toBeTruthy();
    await userEvent.click(offer(250));
    await settle();
    expect(every.mock.calls.map(([q]) => q.page)).toEqual([1, 2, 3]);
    expect(every.mock.calls[0][0]).toMatchObject({ per_page: 100 });
    expect(within(bar()).getByText("All 250 that match are selected")).toBeTruthy();
    expect(screen.getByText("All 250 that match are selected", { selector: ".said" })).toBeTruthy();
    expect(component.selectedRows()).toHaveLength(250);
    // The foot's Selected line is over all of them.
    expect(screen.getByRole("row", { name: /Selected \(250\)/ }).textContent).toContain("2500");
    // ⌘C on a selected row copies every selected row.
    const first = screen.getByRole("cell", { name: "Customer 1" }).closest("tr");
    first.focus();
    await userEvent.keyboard("{Meta>}c{/Meta}");
    await settle();
    expect(clipboard.writeText.mock.calls.at(-1)[0].trim().split("\n")).toHaveLength(250);
  });

  it("joins what was selected before", async () => {
    const every = server();
    const { component } = mount({ every, selected: [9999] });
    await pickPage();
    expect(within(bar()).getByText("26 selected")).toBeTruthy();
    expect(await component.selectEvery()).toHaveLength(250);
    expect(within(bar()).getByText("251 selected")).toBeTruthy();
  });

  it("the progress says it's selecting; Esc stops it and the selection is as it was", async () => {
    let release;
    const every = vi.fn((q) => (q.page === 1 ? server()(q) : new Promise((r) => (release = () => r(server()(q))))));
    const { component } = mount({ every });
    await pickPage();
    const run = component.selectEvery();
    await settle();
    expect(screen.getByRole("group", { name: "Selecting every match" })).toBeTruthy();
    expect(screen.getByText("Selecting rows… 100 of 250")).toBeTruthy();
    screen.getByRole("button", { name: "Cancel" }).focus();
    await userEvent.keyboard("{Escape}");
    release();
    expect(await run).toBeNull();
    expect(within(bar()).getByText("All 25 on this page are selected.")).toBeTruthy();
    expect(component.selectedRows()).toHaveLength(25);
  });

  it("asks first above everyLimit", async () => {
    const every = server();
    const { component } = mount({ every, everyLimit: 100 });
    await pickPage();
    confirm.mockResolvedValueOnce(false);
    expect(await component.selectEvery()).toBeNull();
    expect(confirm).toHaveBeenLastCalledWith("Fetch 250 rows? It can take a while.", { confirmLabel: "Fetch them", cancelLabel: "Cancel" });
    expect(every).not.toHaveBeenCalled();
  });

  it("a failure is said, and the selection is as it was", async () => {
    const every = vi.fn(async (q) => {
      if (q.page === 2) throw new Error("offline");
      return server()(q);
    });
    mount({ every });
    await pickPage();
    await userEvent.click(offer(250));
    await settle();
    expect(toast).toHaveBeenLastCalledWith("Couldn't select every match: offline", { variant: "danger" });
    expect(within(bar()).getByText("All 25 on this page are selected.")).toBeTruthy();
  });

  it("⌘A selects the page, and again every match", async () => {
    const every = server();
    mount({ every });
    screen.getByRole("cell", { name: "Customer 2" }).closest("tr").focus();
    await userEvent.keyboard("{Meta>}a{/Meta}");
    expect(within(bar()).getByText("All 25 on this page are selected.")).toBeTruthy();
    expect(every).not.toHaveBeenCalled();
    await userEvent.keyboard("{Meta>}a{/Meta}");
    await settle();
    expect(within(bar()).getByText("All 250 that match are selected")).toBeTruthy();
  });

  it("another search: no longer 'all that match', the count", async () => {
    const { component } = render(EveryMatchFixture, { pageOf: (n) => pageOf(n), every: server() });
    await component.selectEvery();
    await settle();
    expect(within(bar()).getByText("All 250 that match are selected")).toBeTruthy();
    component.search("Customer 1");
    await settle();
    expect(within(bar()).getByText("250 selected")).toBeTruthy();
  });

  it("rows selected on two pages are copied together", async () => {
    const { component } = render(EveryMatchFixture, { pageOf: (n) => pageOf(n) });
    await userEvent.click(screen.getByRole("checkbox", { name: "Select Customer 2" }));
    component.go(2);
    await settle();
    await userEvent.click(screen.getByRole("checkbox", { name: "Select Customer 30" }));
    await settle();
    expect(component.selectedRows().map((r) => r.name)).toEqual(["Customer 2", "Customer 30"]);
    const row = screen.getByRole("cell", { name: "Customer 30" }).closest("tr");
    row.focus();
    await userEvent.keyboard("{Meta>}c{/Meta}");
    await settle();
    expect(clipboard.writeText.mock.calls.at(-1)[0].trim().split("\n")).toEqual(["Customer 2\t10", "Customer 30\t10"]);
  });

  it("the assistant is sent the first 1,000 and how many", async () => {
    const many = Array.from({ length: 1500 }, (_, i) => ({ id: i + 1, name: `Customer ${i + 1}`, credit: 1 }));
    const { component } = mount({ every: server(many), page: pageOf(1, 25, many), select: "customers" });
    await component.selectEvery();
    await new Promise((r) => setTimeout(r, 200));
    const [kind, ids, options] = assistant.selected.mock.calls.at(-1);
    expect(kind).toBe("customers");
    expect(ids).toHaveLength(1000);
    expect(options).toEqual({ total: 1500 });
  });
});
