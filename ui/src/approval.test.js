/** Approval (RFC 0097): a record's approval, its buttons the server's. */
import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Approval from "./Approval.svelte";
import History from "./History.svelte";
import ApprovalBadge from "./ApprovalBadge.svelte";
import ApproveMany from "./ApproveMany.svelte";
import { confirm, toast } from "./test/runtime.js";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const now = Math.floor(Date.now() / 1000);
const ada = { id: "7", name: "Ada" };
const grace = { id: "9", name: "Grace" };
const waiting = { id: 1, state: "waiting", asked_by: ada, asked_of: grace, note: "The discount", reason: null, at: now - 60, decided_at: null };

describe("Approval", () => {
  it("is the server's buttons: the person asked approves or declines with a reason", async () => {
    const of = vi.fn(async () => ({ approval: waiting, can: { ask: false, approve: true, decline: true, withdraw: false } }));
    const ondecline = vi.fn(async (reason) => ({ approval: { ...waiting, state: "declined", reason, decided_at: now }, can: { ask: false, approve: false, decline: false, withdraw: false } }));
    render(Approval, { of, onapprove: vi.fn(), ondecline, onwithdraw: vi.fn() });
    await settle();
    expect(screen.getByText(/Waiting for Grace/)).toBeTruthy();
    expect(screen.getByText(/Asked by Ada/).textContent).toContain("The discount");
    expect(screen.getByRole("button", { name: "Approve" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Withdraw" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Decline…" }));
    expect(screen.getByRole("button", { name: "Decline" }).disabled).toBe(true);
    await userEvent.type(screen.getByRole("textbox", { name: "Why" }), " Too high ");
    await userEvent.click(screen.getByRole("button", { name: "Decline" }));
    await settle();
    expect(ondecline).toHaveBeenCalledWith("Too high");
    expect(screen.getByText(/Declined by Grace/)).toBeTruthy();
    expect(screen.getByText("Too high")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Approve" })).toBeNull();
  });

  it("the one who asked withdraws; not asked, one may ask", async () => {
    const onwithdraw = vi.fn(async () => ({ approval: { ...waiting, state: "withdrawn" }, can: { ask: true, approve: false, decline: false, withdraw: false } }));
    render(Approval, { of: async () => ({ approval: waiting, can: { ask: true, approve: false, decline: false, withdraw: true } }), onwithdraw, onask: vi.fn(), people: async () => [grace] });
    await settle();
    expect(screen.queryByRole("button", { name: "Ask for approval…" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Withdraw" }));
    await settle();
    expect(screen.getByText("Not sent for approval")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Ask for approval…" }));
    expect(screen.getByRole("button", { name: "Ask" }).disabled).toBe(true);
  });

  it("the history says each step", async () => {
    const lines = [
      { id: 3, model: "invoices", record: "1", title: "2041", at: now - 10, user: grace, action: "approved", changes: {}, names: null, batch: null, batch_size: null },
      { id: 2, model: "invoices", record: "1", title: "2041", at: now - 60, user: ada, action: "asked", changes: { approver: [null, "9"] }, names: { 9: "Grace" }, batch: null, batch_size: null },
    ];
    render(History, { of: async () => lines });
    await settle();
    const text = document.querySelector(".elyra-history").textContent;
    expect(text).toContain("Grace approved it");
    expect(text).toContain("Ada asked for approval");
    expect(text).toContain("Approver set to Grace");
  });
});

describe("ApprovalBadge (RFC 0098)", () => {
  it("is a row's state: waiting for whom, approved, declined; nothing when never asked", () => {
    const { container } = render(ApprovalBadge, { approval: { state: "waiting", asked_of: "9", asked_of_name: "Grace" } });
    const badge = container.querySelector(".elyra-approval-badge");
    expect(badge.textContent.trim()).toBe("Waiting for Grace");
    expect(badge.classList.contains("warning")).toBe(true);
    const approved = render(ApprovalBadge, { approval: { state: "approved", asked_of: "9" } }).container.querySelector(".elyra-approval-badge");
    expect(approved.textContent.trim()).toBe("Approved");
    expect(approved.classList.contains("success")).toBe(true);
    const declined = render(ApprovalBadge, { approval: { state: "declined", asked_of: "9" } }).container.querySelector(".elyra-approval-badge");
    expect(declined.textContent.trim()).toBe("Declined");
    expect(declined.classList.contains("danger")).toBe(true);
    for (const approval of [null, { state: "withdrawn", asked_of: "9" }]) {
      expect(render(ApprovalBadge, { approval }).container.querySelector(".elyra-approval-badge")).toBeNull();
    }
  });

  it("takes <Approval>'s shape too, and its words translated", () => {
    const { container } = render(ApprovalBadge, { approval: waiting, labels: { waitingFor: (name) => `Venter på ${name}` } });
    expect(container.textContent.trim()).toBe("Venter på Grace");
    const nameless = render(ApprovalBadge, { approval: { state: "waiting", asked_of: "9" } }).container;
    expect(nameless.textContent.trim()).toBe("Waiting");
  });
});

describe("ApproveMany (RFC 0100)", () => {
  it("approves the selected, asking first for more than one, and says what was skipped", async () => {
    const user = userEvent.setup();
    const onapprove = vi.fn(async (ids) => ({ decided: ids.slice(0, 2), skipped: [{ id: ids[2], why: "not-waiting" }] }));
    const clear = vi.fn();
    const ondone = vi.fn();
    render(ApproveMany, { ids: [1, 2, 3], onapprove, ondecline: vi.fn(), clear, ondone });
    await user.click(screen.getByText("Approve 3"));
    await settle();
    expect(confirm).toHaveBeenCalledWith("Approve 3 selected?", expect.objectContaining({ confirmLabel: "Approve" }));
    expect(onapprove).toHaveBeenCalledWith([1, 2, 3]);
    expect(toast).toHaveBeenLastCalledWith("2 decided · 1 skipped: no longer waiting", { variant: "warning" });
    expect(ondone).toHaveBeenCalledWith({ decided: [1, 2], skipped: [{ id: 3, why: "not-waiting" }] });
    expect(clear).toHaveBeenCalled();
  });

  it("one isn't asked; many go in calls of 500", async () => {
    const user = userEvent.setup();
    const onapprove = vi.fn(async (ids) => ({ decided: ids, skipped: [] }));
    render(ApproveMany, { ids: [7], onapprove });
    await user.click(screen.getByText("Approve 1"));
    await settle();
    expect(confirm).not.toHaveBeenCalled();
    expect(toast).toHaveBeenLastCalledWith("1 decided", { variant: "success" });
    document.body.innerHTML = "";
    const ids = Array.from({ length: 1201 }, (_, i) => i + 1);
    render(ApproveMany, { ids, onapprove });
    await user.click(screen.getByText("Approve 1201"));
    await settle();
    expect(onapprove.mock.calls.slice(1).map(([chunk]) => chunk.length)).toEqual([500, 500, 201]);
    expect(toast).toHaveBeenLastCalledWith("1201 decided", { variant: "success" });
  });

  it("declines with one reason for all", async () => {
    const user = userEvent.setup();
    const ondecline = vi.fn(async (ids) => ({ decided: ids, skipped: [] }));
    render(ApproveMany, { ids: [1, 2], onapprove: vi.fn(), ondecline });
    await user.click(screen.getByText("Decline 2…"));
    const decline = screen.getByText("Decline");
    expect(decline.closest("button").disabled).toBe(true);
    await user.type(screen.getByLabelText("Why"), "Duplicates");
    await user.click(screen.getByText("Decline"));
    await settle();
    expect(ondecline).toHaveBeenCalledWith([1, 2], "Duplicates");
  });
});

describe("Approval in steps (RFC 0101)", () => {
  const linus = { id: "11", name: "Linus" };
  it("shows the steps approved before and the one that waits", async () => {
    const approval = { ...waiting, asked_of: linus, step: 2, steps: 2, people: [grace, linus], done: [{ id: "9", name: "Grace", at: now - 30 }] };
    render(Approval, { of: async () => ({ approval, can: {} }) });
    await settle();
    const text = document.querySelector(".elyra-approval").textContent;
    expect(text).toContain("Waiting for Linus");
    expect(text).toContain("Approved by Grace");
    expect(text).toContain("Step 2 of 2");
  });

  it("asks several, in order: one, then the next", async () => {
    const user = userEvent.setup();
    const onask = vi.fn(async () => ({ approval: null, can: { ask: true } }));
    const people = async (search) => [grace, linus].filter((p) => p.name.toLowerCase().includes(search.toLowerCase()));
    render(Approval, { of: async () => ({ approval: null, can: { ask: true } }), onask, people });
    await settle();
    await user.click(screen.getByRole("button", { name: "Ask for approval…" }));
    const box = () => screen.getByRole("combobox", { name: "Who approves" });
    await user.type(box(), "gr");
    await user.click(await screen.findByRole("option", { name: "Grace" }));
    await user.click(screen.getByRole("button", { name: "Then…" }));
    expect(screen.getByRole("button", { name: "Remove Grace" })).toBeTruthy();
    await user.type(box(), "li");
    await user.click(await screen.findByRole("option", { name: "Linus" }));
    await user.click(screen.getByRole("button", { name: "Ask" }));
    await settle();
    expect(onask).toHaveBeenCalledWith("9", "", ["11"]);
  });

  it("the badge says the step", () => {
    const { container } = render(ApprovalBadge, { approval: { state: "waiting", asked_of: "11", asked_of_name: "Linus", step: 2, steps: 2 } });
    expect(container.textContent.trim()).toBe("Waiting for Linus (2/2)");
  });
});
