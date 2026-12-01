/** Inbox (RFC 0099): the user's open work, three sections, a reminder done or snoozed. */
import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Inbox from "./Inbox.svelte";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const now = Math.floor(Date.now() / 1000);
const item = (model, record, title, extra = {}) => ({ model, record, kind: model.replace(/s$/, ""), title, url: `/${model}/${record}`, since: now - 60, ...extra });
const inbox = () => ({
  waiting: [item("invoices", "2041", "2041")],
  assigned: [item("cases", "88", "Broken delivery"), item("cases", "91", "Refund")],
  reminders: [item("customers", "7", "Grace", { reminder: { id: 3, at: now - 60, note: "Call her" } })],
  counts: { waiting: 1, assigned: 60, reminders: 1 },
});

describe("Inbox", () => {
  it("is three sections with their counts, each item a link to its record", async () => {
    render(Inbox, { of: async () => inbox() });
    await settle();
    const root = document.querySelector(".elyra-inbox");
    expect(root.getAttribute("aria-label")).toBe("For me");
    const headings = [...root.querySelectorAll("h3")].map((h) => h.textContent.replace(/\s+/g, " ").trim());
    expect(headings).toEqual(["Waiting for my approval 1", "Assigned to me 60", "Reminders due 1"]);
    const link = screen.getByText("Broken delivery");
    expect(link.getAttribute("href")).toContain("/cases/88");
    expect(root.textContent).toContain("Case");
    expect(root.textContent).toContain("Call her");
    // More than the first ones: how many more.
    expect(root.textContent).toContain("58 more");
  });

  it("says when a section, or all of it, is empty", async () => {
    render(Inbox, { of: async () => ({ ...inbox(), waiting: [], counts: { waiting: 0, assigned: 2, reminders: 1 } }) });
    await settle();
    expect(screen.getByText("Nothing waits for your approval")).toBeTruthy();
    document.body.innerHTML = "";
    render(Inbox, { of: async () => ({ waiting: [], assigned: [], reminders: [], counts: { waiting: 0, assigned: 0, reminders: 0 } }) });
    await settle();
    expect(screen.getByText("Nothing waits for you")).toBeTruthy();
  });

  it("a reminder done or snoozed: written, read again, and onchange", async () => {
    const user = userEvent.setup();
    const of = vi.fn(async () => inbox());
    const ondone = vi.fn(async () => {});
    const onsnooze = vi.fn(async () => {});
    const onchange = vi.fn();
    render(Inbox, { of, ondone, onsnooze, onchange });
    await settle();
    // Only a reminder has the buttons.
    expect(screen.getAllByText("Done")).toHaveLength(1);
    await user.click(screen.getByText("Done"));
    await settle();
    expect(ondone).toHaveBeenCalledWith(expect.objectContaining({ reminder: expect.objectContaining({ id: 3 }) }));
    expect(of).toHaveBeenCalledTimes(2);
    expect(onchange).toHaveBeenCalledTimes(1);
    await user.click(screen.getByText("Snooze"));
    await user.click(await screen.findByText("Tomorrow morning"));
    await settle();
    const [, at] = onsnooze.mock.calls[0];
    expect(at).toBeGreaterThan(now);
    expect(onchange).toHaveBeenCalledTimes(2);
  });

  it("its words translated, and a model's own name", async () => {
    render(Inbox, { of: async () => inbox(), models: { cases: { one: "sak" } }, labels: { assigned: "Tildelt meg" } });
    await settle();
    expect(document.querySelector(".elyra-inbox").textContent).toContain("Tildelt meg");
    expect(document.querySelector(".elyra-inbox").textContent).toContain("Sak");
  });
});

describe("Inbox: approving from it (RFC 0100)", () => {
  it("a waiting item approved, or declined with a reason: read again, onchange", async () => {
    const user = userEvent.setup();
    const of = vi.fn(async () => inbox());
    const onapprove = vi.fn(async () => {});
    const ondecline = vi.fn(async () => {});
    const onchange = vi.fn();
    render(Inbox, { of, onapprove, ondecline, onchange });
    await settle();
    // Only a waiting item has them.
    expect(screen.getAllByText("Approve")).toHaveLength(1);
    await user.click(screen.getByText("Approve"));
    await settle();
    expect(onapprove).toHaveBeenCalledWith(expect.objectContaining({ model: "invoices", record: "2041" }));
    expect(of).toHaveBeenCalledTimes(2);
    expect(onchange).toHaveBeenCalledTimes(1);
    await user.click(screen.getByText("Decline…"));
    await user.type(screen.getByLabelText("Why"), "Not ours");
    await user.click(screen.getByText("Decline"));
    await settle();
    expect(ondecline).toHaveBeenCalledWith(expect.objectContaining({ record: "2041" }), "Not ours");
    expect(onchange).toHaveBeenCalledTimes(2);
  });
});
