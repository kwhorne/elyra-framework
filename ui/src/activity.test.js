/** Activity (RFC 0090): every record's history in one place, by day. */
import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Activity from "./Activity.svelte";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const now = Math.floor(Date.now() / 1000);
const ada = { id: "7", name: "Ada" };
const line = (id, more) => ({ id, model: "invoices", record: String(id), title: `INV-${id}`, at: now - 60, user: ada, action: "updated", changes: {}, batch: null, batch_size: null, ...more });
const items = () => [...document.querySelectorAll(".elyra-activity .feed > ol > li")].map((li) => li.textContent.replace(/\s+/g, " ").trim());
const models = { invoices: { label: "Invoices", one: "invoice", fields: { status: "Status" } }, customers: { label: "Customers", one: "customer" } };

describe("Activity", () => {
  it("says who did what to which record, by day, a deleted one without a link", async () => {
    const of = vi.fn(async () => [
      line(3, { changes: { status: ["open", "paid"] } }),
      line(2, { model: "customers", title: "Fjord AS", action: "deleted", at: now - 2 * 86400 }),
      line(1, { user: null, action: "created", at: now - 2 * 86400 }),
    ]);
    render(Activity, { of, models, href: (m, id) => `#/${m}/${id}` });
    await settle();
    expect(of).toHaveBeenCalledWith({ models: ["invoices", "customers"], user: null, actions: [], since: null, until: null, before: null });
    expect([...document.querySelectorAll(".elyra-activity h3")].map((h) => h.textContent)[0]).toBe("Today");
    expect(items()[0]).toContain("Ada changed invoice INV-3");
    expect(items()[0]).toContain("Status from open to paid");
    expect(screen.getByRole("link", { name: "INV-3" }).getAttribute("href")).toBe("#/invoices/3");
    expect(items()[1]).toContain("Ada deleted customer Fjord AS");
    expect(screen.queryByRole("link", { name: "Fjord AS" })).toBeNull();
    expect(items()[2]).toContain("The app created invoice INV-1");
  });

  it("a batch is one line that opens to its records", async () => {
    const batch = vi.fn(async () => [line(4, { title: "INV-4" }), line(5, { title: "INV-5" })]);
    render(Activity, {
      of: async () => [line(5, { changes: { status: ["open", "paid"] }, batch: "b1", batch_size: 2 })],
      batch,
      models,
      href: (m, id) => `#/${m}/${id}`,
    });
    await settle();
    expect(items()[0]).toContain("Ada changed 2 invoices");
    expect(items()[0]).toContain("Status set to paid");
    await userEvent.click(screen.getByRole("button", { name: "Show the 2" }));
    await settle();
    expect(batch).toHaveBeenCalledWith("b1");
    expect(screen.getByRole("link", { name: "INV-4" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Hide them" }).getAttribute("aria-expanded")).toBe("true");
  });

  it("filters by who, which, what and when, and reads again", async () => {
    const of = vi.fn(async () => []);
    const { rerender } = render(Activity, { of, models, users: async () => [ada] });
    await settle();
    expect(screen.getByText("Nothing has happened yet")).toBeTruthy();
    await rerender({ filter: { user: "7", model: "customers", action: "deleted", when: "today" } });
    await settle();
    const asked = of.mock.lastCall[0];
    expect(asked.user).toBe("7");
    expect(asked.models).toEqual(["customers"]);
    expect(asked.actions).toEqual(["deleted"]);
    const midnight = new Date();
    midnight.setHours(0, 0, 0, 0);
    expect(asked.since).toBe(Math.floor(midnight.getTime() / 1000));
  });

  it("a full page offers more, fetched before its last line", async () => {
    const of = vi.fn(async (q) => (q.before === null ? [line(9), line(8)] : [line(7)]));
    render(Activity, { of, models, pageSize: 2 });
    await settle();
    await userEvent.click(screen.getByRole("button", { name: "Show more" }));
    await settle();
    expect(of.mock.lastCall[0].before).toBe(8);
    expect(items()).toHaveLength(3);
  });
});
