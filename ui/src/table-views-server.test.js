/** Table: views on the server (RFC 0076). The team's shared views, sharing one, and the list read again. */
import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import TableFixture from "./test/TableFixture.svelte";
import { confirm, prompt, store, toast, views, viewsChanged, viewsState } from "./test/runtime.js";

const invoices = [
  { id: 1, customer: "Ada Lovelace", status: "open" },
  { id: 2, customer: "Grace Hopper", status: "paid" },
];
const columns = [{ key: "customer", filter: "text" }, { key: "status", filter: { options: [["open", "Open"], ["paid", "Paid"]] } }];
const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
};
const menu = async (label) => userEvent.click(screen.getByRole("button", { name: label }));
const items = () => [...document.querySelectorAll("[role=menu] [role^=menuitem]")].map((e) => e.textContent.trim());
const said = () => document.querySelector(".said").textContent;
const mount = (props = {}) => render(TableFixture, { rows: invoices, columns, views: [], persist: "invoices", ...props });

describe("views on the server", () => {
  it("the team's views under Shared, with who made them; the user's own under Mine", async () => {
    await store.set("elyra-ui.table.invoices.views", [{ name: "Mine open", filters: { status: ["open"] } }]);
    viewsState.team.set("invoices", [{ id: "7", name: "Paid this month", filters: { status: ["paid"] }, shared: true, mine: false, owner: "Grace", editable: false }]);
    mount();
    await settle();
    await menu("All");
    expect(screen.getByRole("group", { name: "Shared" })).toBeTruthy();
    expect(screen.getByRole("group", { name: "Mine" })).toBeTruthy();
    expect(items()).toEqual(["All", "Paid this month, Shared by Grace", "Mine open", "Save view…"]);
    await userEvent.click(screen.getByRole("menuitemradio", { name: /Paid this month/ }));
    expect([...document.querySelectorAll("tbody tr")].map((r) => r.textContent.replace(/\s+/g, " ").trim())).toEqual(["Grace Hopper paid"]);
    // Someone else's: not to save over, rename or delete.
    await menu("Paid this month");
    expect(items()).not.toContain("Rename view…");
    expect(items()).not.toContain("Delete view");
  });

  it("the menu reads the list again as it opens", async () => {
    mount();
    await settle();
    const before = views.list.mock.calls.length;
    await menu("All");
    await settle();
    expect(views.list.mock.calls.length).toBe(before + 1);
  });

  it("a user who may share: Share with the team, then Stop sharing", async () => {
    viewsState.canShare = true;
    await store.set("elyra-ui.table.invoices.views", [{ name: "Open", filters: { status: ["open"] } }]);
    mount();
    await settle();
    await menu("All");
    await userEvent.click(screen.getByRole("menuitemradio", { name: "Open" }));
    await menu("Open");
    await userEvent.click(screen.getByRole("menuitem", { name: "Share with the team" }));
    await settle();
    expect(views.update).toHaveBeenLastCalledWith("invoices", "Open", { shared: true });
    expect(said()).toBe("Open shared with the team");
    await menu("Open");
    expect(items()).toContain("Stop sharing");
  });

  it("without the ability there's no sharing", async () => {
    await store.set("elyra-ui.table.invoices.views", [{ name: "Open", filters: { status: ["open"] } }]);
    mount();
    await settle();
    await menu("All");
    await userEvent.click(screen.getByRole("menuitemradio", { name: "Open" }));
    await menu("Open");
    expect(items()).not.toContain("Share with the team");
  });

  it("deleting a shared view asks first, for the team loses it too", async () => {
    viewsState.canShare = true;
    await store.set("elyra-ui.table.invoices.views", [{ name: "Team list", shared: true, filters: { status: ["open"] } }]);
    mount();
    await settle();
    await menu("All");
    await userEvent.click(screen.getByRole("menuitemradio", { name: /Team list/ }));
    confirm.mockResolvedValueOnce(false);
    await menu("Team list");
    await userEvent.click(screen.getByRole("menuitem", { name: "Delete view" }));
    await settle();
    expect(confirm).toHaveBeenLastCalledWith("Delete Team list? The team loses it too.", { confirmLabel: "Delete view", danger: true });
    expect(views.remove).not.toHaveBeenCalled();
  });

  it("a name the server refuses is said", async () => {
    await store.set("elyra-ui.table.invoices.views", [{ name: "Open", filters: {} }]);
    mount();
    await settle();
    await menu("All");
    prompt.mockResolvedValueOnce("Open");
    await userEvent.click(screen.getByRole("menuitem", { name: "Save view…" }));
    await settle();
    expect(toast).toHaveBeenLastCalledWith("Couldn't save the view: A view of this list has that name.", { variant: "danger" });
    expect(screen.getByRole("button", { name: "All" })).toBeTruthy();
  });

  it("a change on another machine: the list's views read again", async () => {
    mount();
    await settle();
    await store.set("elyra-ui.table.invoices.views", [{ name: "From the laptop", filters: {} }]);
    viewsChanged("other-list");
    viewsChanged("invoices");
    await settle();
    await menu("All");
    expect(items()).toContain("From the laptop");
  });

  it("a view that's gone opens the list under All, and says so", async () => {
    render(TableFixture, { rows: invoices, columns, views: [], persist: "invoices", view: "Deleted elsewhere" });
    await settle();
    expect(screen.getByRole("button", { name: "All" })).toBeTruthy();
    expect(said()).toBe("Deleted elsewhere is gone");
  });
});
