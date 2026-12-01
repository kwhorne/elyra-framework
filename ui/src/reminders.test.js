/** Remind and Reminders (RFC 0095): a reminder on a record, and the user's. */
import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import Remind from "./Remind.svelte";
import Reminders from "./Reminders.svelte";
import { fromLocalInput, groupOf, inAWeek, laterToday, nextMonday, tomorrowMorning, toLocalInput } from "./internal/reminders.js";

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  await tick();
};
const local = (y, m, d, h = 0, min = 0) => new Date(y, m - 1, d, h, min);
const at = (date) => Math.floor(date.getTime() / 1000);

describe("a reminder's quick times", () => {
  it("are the user's own clock's", () => {
    // Wednesday 3 December 2026, 14:20.
    const now = local(2026, 12, 2, 14, 20);
    expect(laterToday(now)).toBe(at(local(2026, 12, 2, 18, 0)));
    expect(tomorrowMorning(now)).toBe(at(local(2026, 12, 3, 9)));
    expect(nextMonday(now)).toBe(at(local(2026, 12, 7, 9)));
    expect(inAWeek(now)).toBe(at(local(2026, 12, 9, 9)));
    // On a Monday, next Monday is a week on.
    expect(nextMonday(local(2026, 12, 7, 8))).toBe(at(local(2026, 12, 14, 9)));
    expect(fromLocalInput(toLocalInput(at(local(2026, 12, 24, 10, 30))))).toBe(at(local(2026, 12, 24, 10, 30)));
    expect(fromLocalInput("")).toBeNull();
  });

  it("fall in overdue, today, upcoming or done", () => {
    const now = local(2026, 12, 2, 14);
    expect(groupOf({ at: at(local(2026, 12, 2, 9)) }, now)).toBe("overdue");
    expect(groupOf({ at: at(local(2026, 12, 2, 23)) }, now)).toBe("today");
    expect(groupOf({ at: at(local(2026, 12, 3, 1)) }, now)).toBe("upcoming");
    expect(groupOf({ at: 1, done_at: 2 }, now)).toBe("done");
  });
});

describe("Remind", () => {
  it("sets one at a quick time with a note, and shows the record's", async () => {
    const soon = { id: 1, model: "invoices", record: "12", title: "2041", at: Math.floor(Date.now() / 1000) + 3600, note: "Call", done_at: null, told_at: null };
    const of = vi.fn(async () => [soon]);
    const onremind = vi.fn(async (when, note) => ({ ...soon, id: 2, at: when, note }));
    const ondone = vi.fn(async () => {});
    render(Remind, { of, onremind, ondone, ondelete: vi.fn() });
    await settle();
    await userEvent.click(screen.getByRole("button", { name: /Remind me/ }));
    await settle();
    expect(screen.getByText("Call")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Set reminder" }).disabled).toBe(true);
    await userEvent.click(screen.getByRole("button", { name: "Tomorrow morning" }));
    expect(screen.getByRole("button", { name: "Tomorrow morning" }).getAttribute("aria-pressed")).toBe("true");
    await userEvent.type(screen.getByRole("textbox", { name: "Note" }), "  Check the payment ");
    await userEvent.click(screen.getByRole("button", { name: "Set reminder" }));
    await settle();
    expect(onremind).toHaveBeenCalledWith(tomorrowMorning(new Date()), "Check the payment");
    expect(screen.getByText("Check the payment")).toBeTruthy();
    // Done: off the list.
    await userEvent.click(screen.getAllByRole("button", { name: "Done" })[0]);
    await settle();
    expect(ondone).toHaveBeenCalledWith(soon);
    expect(screen.queryByText("Call")).toBeNull();
  });
});

describe("Reminders", () => {
  it("groups the user's, links each to its record, and snoozes, marks done or deletes", async () => {
    const now = Math.floor(Date.now() / 1000);
    const rows = [
      { id: 1, model: "invoices", record: "12", title: "2041", at: now - 3600, note: "Call if not paid", done_at: null, told_at: now },
      { id: 2, model: "customers", record: "4", title: null, at: now + 30 * 86400, note: "", done_at: null, told_at: null },
    ];
    const of = vi.fn(async (done) => (done ? [...rows, { ...rows[0], id: 3, done_at: now }] : rows));
    const onsnooze = vi.fn(async (r, when) => ({ ...r, at: when, told_at: null }));
    const ondone = vi.fn(async () => {});
    render(Reminders, { of, ondone, onsnooze, ondelete: vi.fn(), href: (m, id) => `#/${m}/${id}`, models: { invoices: { one: "invoice" } } });
    await settle();
    expect(of).toHaveBeenCalledWith(false);
    const headings = [...document.querySelectorAll(".elyra-reminders h3")].map((h) => h.textContent);
    expect(headings).toEqual(["Overdue", "Upcoming"]);
    expect(screen.getByRole("link", { name: "2041" }).getAttribute("href")).toBe("#/invoices/12");
    expect(screen.getByText("invoice")).toBeTruthy();
    expect(screen.getByRole("link", { name: "#4" })).toBeTruthy();

    await userEvent.click(screen.getAllByRole("button", { name: "Snooze" })[0]);
    await userEvent.click(screen.getByRole("menuitem", { name: "Tomorrow morning" }));
    await settle();
    expect(onsnooze).toHaveBeenCalledWith(rows[0], tomorrowMorning(new Date()));
    expect([...document.querySelectorAll(".elyra-reminders h3")].map((h) => h.textContent)).toEqual(["Upcoming"]);

    await userEvent.click(screen.getAllByRole("button", { name: "Done" })[0]);
    await settle();
    expect(ondone).toHaveBeenCalled();
    expect(of).toHaveBeenCalledTimes(2);

    // The done ones too.
    await userEvent.click(screen.getByRole("button", { name: "Show done", pressed: false }));
    await settle();
    expect(of).toHaveBeenLastCalledWith(true);
  });
});
