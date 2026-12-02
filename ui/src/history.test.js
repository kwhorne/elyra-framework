/** History (RFC 0089): a record's lines, who changed what, and when. */
import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import History from "./History.svelte";
import { confirm } from "./test/runtime.js";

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

  it("puts a change back, asked first, and says what was skipped", async () => {
    let newest = [line(3, { changes: { status: ["open", "paid"], due: ["2026-12-01", "2026-12-05"] } })];
    const of = vi.fn(async () => newest);
    const onputback = vi.fn(async () => ({ put_back: ["status"], skipped: { due: { by: { id: "9", name: "Grace" }, at: now - 60 } } }));
    render(History, { of, onputback, fields: { status: "Status", due: "Due" } });
    await settle();

    // One field: its own button.
    confirm.mockResolvedValueOnce(false);
    await userEvent.click(screen.getByRole("button", { name: "Put Status back to open" }));
    await settle();
    expect(confirm).toHaveBeenLastCalledWith("Put Status back to open?", expect.objectContaining({ confirmLabel: "Put back" }));
    expect(onputback).not.toHaveBeenCalled();

    // All of a line's: asked, put back, what was skipped said, read again.
    newest = [line(4, { put_back: 3, changes: { status: ["paid", "open"] } }), ...newest];
    await userEvent.click(screen.getByRole("button", { name: "Put back all" }));
    await settle();
    expect(confirm).toHaveBeenLastCalledWith("Put these 2 fields back to what they were?", expect.anything());
    expect(onputback).toHaveBeenCalledWith(expect.objectContaining({ id: 3 }), ["status", "due"]);
    expect(screen.getByRole("status").textContent).toContain("Due wasn't put back: Grace changed it since");
    expect(items()[0]).toMatch(/^Ada put it back/);
    expect(of).toHaveBeenCalledTimes(2);
  });

  it("puts a batch back on all its rows, and says which weren't", async () => {
    const onputbackbatch = vi.fn(async () => ({ put_back: 338, failed: { 812: "Grace changed it since.", 813: "Not found." } }));
    const onputback = vi.fn();
    render(History, { of: async () => [line(5, { changes: { status: ["open", "paid"] }, batch: "b", batch_size: 340 })], onputback, onputbackbatch });
    await settle();
    // A batch's line is put back as a batch, not one row.
    expect(screen.queryByRole("button", { name: /^Put Status back/ })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Put back on all 340" }));
    await settle();
    expect(confirm).toHaveBeenLastCalledWith("Put 340 rows back? Each goes back to what it was before this change.", expect.anything());
    expect(onputbackbatch).toHaveBeenCalledWith(expect.objectContaining({ batch: "b" }));
    const said = screen.getByRole("status").textContent;
    expect(said).toContain("Put back on 338 rows.");
    expect(said).toContain("2 weren't put back:");
    expect(said).toContain("#812: Grace changed it since.");
  });

  it("puts the record's comments among its changes, by time", async () => {
    const comments = [
      { id: 1, at: now - 30, author: { id: "9", name: "Grace" }, body: "@[Ada](7) why?", mentions: [], edited_at: null },
      { id: 2, at: now - 7200, author: null, body: "imported", mentions: [], edited_at: null },
    ];
    render(History, { of: async () => [line(2, { at: now - 60, changes: { status: ["open", "paid"] } }), line(1, { at: now - 3600, action: "created" })], comments });
    await settle();
    const all = items();
    expect(all[0]).toMatch(/^Grace commented .*@Ada why\?$/);
    expect(all[1]).toMatch(/^Ada changed it/);
    expect(all[2]).toMatch(/^Ada created it/);
    expect(all[3]).toMatch(/^The app commented .*imported$/);
  });

  it("is read-only without onputback", async () => {
    render(History, { of: async () => [line(3, { changes: { status: ["open", "paid"] } })] });
    await settle();
    expect(screen.queryByRole("button", { name: /Put/ })).toBeNull();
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

describe("History: escalated (RFC 0109)", () => {
  it("says who it was escalated to and why, by the app", async () => {
    const of = vi.fn(async () => [
      line(2, { user: null, action: "escalated", changes: { why: [null, "approval"], to: [null, ["9"]] }, names: { 9: "Cy" } }),
      line(1, { user: null, action: "escalated", changes: { why: [null, "due"], to: [null, ["7", "8"]] }, names: { 7: "Ada", 8: "Lena" } }),
    ]);
    render(History, { of });
    await settle();
    const [approval, due] = items();
    expect(approval).toContain("Escalated to Cy: the approval waited");
    expect(due).toContain("Escalated to Ada, Lena: overdue");
    // Not field by field.
    expect(due).not.toContain("set to");
  });

  it("says a stuck one's stage (RFC 0111)", async () => {
    const of = vi.fn(async () => [line(3, { user: null, action: "escalated", changes: { why: [null, "stale"], to: [null, ["7"]], stage: [null, "Waiting"] }, names: { 7: "Ada" } })]);
    render(History, { of });
    await settle();
    const [stuck] = items();
    expect(stuck).toContain("Escalated to Ada: in Waiting too long");
    expect(stuck).not.toContain("Stage set to");
  });
});
