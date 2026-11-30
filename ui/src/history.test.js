/** History (RFC 0089): a record's lines, who changed what, and when. */
import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import History from "./History.svelte";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const now = Math.floor(Date.now() / 1000);
const line = (id, more) => ({ id, at: now - 3600, user: { id: "7", name: "Ada" }, action: "updated", changes: {}, batch: null, batch_size: null, ...more });
const items = () => [...document.querySelectorAll(".elyra-history > ol > li")].map((li) => li.textContent.replace(/\s+/g, " ").trim());

describe("History", () => {
  it("says who changed what, field by field, and a batch's others", async () => {
    const of = vi.fn(async () => [
      line(3, { changes: { status: ["open", "paid"], due: [null, "2026-12-05"], note: ["Call", null] }, batch: "b", batch_size: 340 }),
      line(1, { user: null, action: "created", changes: { number: [null, "2041"] } }),
    ]);
    render(History, { of, fields: { status: "Status", due: "Due" } });
    await settle();
    expect(of).toHaveBeenCalledWith(null);
    const [first, second] = items();
    expect(first).toContain("Ada changed it");
    expect(first).toContain("with 339 others");
    expect(first).toContain("Status from open to paid");
    expect(first).toContain("Due set to 2026-12-05");
    expect(first).toContain("Note emptied");
    expect(second).toContain("The app created it");
    expect(document.querySelector("time").getAttribute("datetime")).toBeTruthy();
  });

  it("names a related record's keys through its ref", async () => {
    const ref = { search: async () => [], find: vi.fn(async (id) => ({ id, name: id === 1 ? "Acme" : "Globex" })) };
    render(History, { of: async () => [line(2, { changes: { customer_id: [1, 2] } })], fields: { customer_id: "Customer" }, refs: { customer_id: ref } });
    await settle();
    expect(items()[0]).toContain("Customer from Acme to Globex");
  });

  it("a full page offers more, fetched before its last line", async () => {
    const of = vi.fn(async (before) => (before === null ? [line(5), line(4)] : [line(3)]));
    render(History, { of, pageSize: 2 });
    await settle();
    await userEvent.click(screen.getByRole("button", { name: "Show more" }));
    await settle();
    expect(of).toHaveBeenLastCalledWith(4);
    expect(items()).toHaveLength(3);
    expect(screen.queryByRole("button", { name: "Show more" })).toBeNull();
  });

  it("reads the newest again when what it watches changes", async () => {
    let newest = [line(5)];
    const of = vi.fn(async () => newest);
    const { rerender } = render(History, { of, watch: { status: "open" } });
    await settle();
    expect(of).toHaveBeenCalledTimes(1);
    newest = [line(6, { changes: { status: ["open", "paid"] } }), line(5)];
    await rerender({ watch: { status: "paid" } });
    await settle();
    expect(of).toHaveBeenCalledTimes(2);
    expect(of).toHaveBeenLastCalledWith(null);
    expect(items()).toHaveLength(2);
  });

  it("says when there's nothing, and when it fails", async () => {
    const { unmount } = render(History, { of: async () => [] });
    await settle();
    expect(screen.getByText("No changes yet")).toBeTruthy();
    unmount();
    render(History, { of: async () => Promise.reject(new Error("offline")) });
    await settle();
    expect(screen.getByRole("alert").textContent).toBe("offline");
  });
});
