/** Away (RFC 0105): the user's period and stand-in; who's away on a person, an approval and the inbox. */
import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Away from "./Away.svelte";
import Person from "./Person.svelte";
import Approval from "./Approval.svelte";
import Inbox from "./Inbox.svelte";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const now = Math.floor(Date.now() / 1000);
/** Midnight after the local day `days` from today, in Unix seconds: a period's `until`. */
const backOn = (days) => {
  const d = new Date();
  return Math.floor(new Date(d.getFullYear(), d.getMonth(), d.getDate() + days + 1).getTime() / 1000);
};
const bob = { id: "2", name: "Bob" };

describe("Away", () => {
  it("says the user isn't away, and sets a period with a stand-in", async () => {
    const user = userEvent.setup();
    const of = vi.fn(async () => ({ away: null, standing_in_for: [] }));
    const onset = vi.fn(async (input) => ({ away: { from: now, until: input.ends_at, stand_in: bob, note: input.note, now: true }, standing_in_for: [] }));
    render(Away, { of, onset, people: [bob] });
    await settle();
    expect(screen.getByText("You're not away.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "I'm away…" }));
    expect(screen.getByRole("button", { name: "Save" }).disabled).toBe(true);
    await user.click(screen.getByRole("combobox", { name: "Who decides for me" }));
    await user.click(await screen.findByRole("option", { name: "Bob" }));
    await user.type(screen.getByRole("textbox", { name: "Note" }), "Skiing");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await settle();
    const input = onset.mock.calls[0][0];
    expect(input.stand_in).toBe("2");
    expect(input.ends_at).toBeNull();
    expect(input.note).toBe("Skiing");
    // From today: it starts now.
    expect(Math.abs(input.starts_at - Math.floor(Date.now() / 1000))).toBeLessThan(5);
    expect(document.querySelector(".elyra-away .state").textContent).toBe("You're away; Bob decides for you.");
  });

  it("says until when, and the user comes back", async () => {
    const user = userEvent.setup();
    const until = backOn(3);
    const of = vi.fn(async () => ({ away: { from: now - 60, until, stand_in: bob, note: null, now: true }, standing_in_for: [] }));
    const onback = vi.fn(async () => ({ away: null, standing_in_for: [] }));
    render(Away, { of, onback, onset: vi.fn() });
    await settle();
    const last = new Date((until - 1) * 1000).toLocaleDateString("en", { dateStyle: "medium" });
    expect(document.querySelector(".elyra-away .state").textContent).toBe(`You're away until ${last}; Bob decides for you.`);
    await user.click(screen.getByRole("button", { name: "I'm back" }));
    await settle();
    expect(onback).toHaveBeenCalled();
    expect(screen.getByText("You're not away.")).toBeTruthy();
  });

  it("says who the user decides for", async () => {
    render(Away, { of: async () => ({ away: null, standing_in_for: [{ id: "3", name: "Cy", until: null }, { id: "4", name: "Dee", until: null }] }) });
    await settle();
    expect(document.querySelector(".elyra-away .standing").textContent).toBe("You decide for Cy and Dee while they're away.");
  });

  it("as a banner, is there only while it matters", async () => {
    const { container } = render(Away, { banner: true, of: async () => ({ away: null, standing_in_for: [] }) });
    await settle();
    expect(container.querySelector(".elyra-away")).toBeNull();
    document.body.innerHTML = "";
    const onback = vi.fn(async () => ({ away: null, standing_in_for: [] }));
    render(Away, { banner: true, onback, of: async () => ({ away: { from: now - 60, until: null, stand_in: bob, note: null, now: true }, standing_in_for: [] }) });
    await settle();
    expect(screen.getByRole("status").textContent).toContain("You're away; Bob decides for you.");
    await userEvent.setup().click(screen.getByRole("button", { name: "I'm back" }));
    await settle();
    expect(document.querySelector(".elyra-away")).toBeNull();
  });

  it("says why it couldn't", async () => {
    const user = userEvent.setup();
    const onset = vi.fn(async () => Promise.reject(new Error("Someone else stands in for you.")));
    render(Away, { of: async () => ({ away: { from: now + 86400, until: null, stand_in: bob, note: null, now: false }, standing_in_for: [] }), onset, people: [bob] });
    await settle();
    expect(document.querySelector(".elyra-away .state").textContent).toContain("You'll be away from");
    await user.click(screen.getByRole("button", { name: "I'm away…" }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    await settle();
    expect(screen.getByRole("alert").textContent).toBe("Someone else stands in for you.");
  });
});

describe("Person: away", () => {
  it("says so, until when in its title", () => {
    const until = backOn(1);
    render(Person, { person: { id: "3", name: "Cy", away: { until, stand_in: bob } } });
    const away = screen.getByText("away");
    const last = new Date((until - 1) * 1000).toLocaleDateString("en", { dateStyle: "medium" });
    expect(away.getAttribute("title")).toBe(`Away until ${last}`);
    document.body.innerHTML = "";
    render(Person, { person: { id: "3", name: "Cy" } });
    expect(screen.queryByText("away")).toBeNull();
  });
});

describe("Approval: away", () => {
  const asked = { id: "3", name: "Cy" };
  const base = { id: 1, asked_by: { id: "1", name: "Ada" }, note: null, reason: null, at: now - 60, decided_at: null, steps: 1, step: 1 };

  it("says who decides for the person away", async () => {
    render(Approval, { of: async () => ({ approval: { ...base, state: "waiting", asked_of: { ...asked, away: { until: null, stand_in: bob } } }, can: {} }) });
    await settle();
    expect(document.querySelector(".elyra-approval .state").textContent).toContain("Waiting for Cy (away; Bob decides)");
  });

  it("says who decided, for whom", async () => {
    render(Approval, {
      of: async () => ({ approval: { ...base, state: "approved", decided_at: now, asked_of: asked, decided_by: bob, decided_for: asked }, can: {} }),
    });
    await settle();
    expect(document.querySelector(".elyra-approval .state").textContent).toContain("Approved by Bob for Cy");
  });
});

describe("Inbox: for whom", () => {
  it("marks what's asked of someone away the user decides for", async () => {
    const item = { model: "invoices", record: "7", kind: "invoice", title: "INV-7", url: "/invoices/7", since: now - 60, for: { id: "3", name: "Cy" } };
    render(Inbox, { of: async () => ({ waiting: [item], assigned: [], reminders: [], counts: { waiting: 1, assigned: 0, reminders: 0 } }) });
    await settle();
    expect(document.querySelector(".elyra-inbox").textContent).toContain("for Cy");
  });
});
